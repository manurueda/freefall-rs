//! What is on the list outlasts the microphone, and who talks may point at things.

use dardo_kernel::testing::{Reply, ScriptedModel};
use dardo_list::{Ended, Id, Work};
use tokio::sync::oneshot;

use super::super::testing::{list, they_say, while_they_talk};
use super::*;

const MAIL: &str = "Open the mail.";
const THEIR_HANDS: &str = "user-input";
const ESC: &str = "escape";

/// They have asked for the mail and are silent, and a hand is at it.
fn is_at_the_mail(list: &Keeper) -> Id {
    they_say(MAIL, list);
    list.goes_whole(MAIL.into()).id
}

/// The app broke off what ran, because of this.
async fn breaks_off(world: &World, scope: &str) {
    let nack = json!({"scope": scope, "cmd_ids": [], "released": []});
    world.say("computer.input.nack", nack).await;
}

fn moment() -> impl Future<Output = ()> {
    sleep(Duration::from_millis(1))
}

/// It works while they talk, and they may choose another model in the app.
fn any_model() -> Config {
    Config {
        works_while_talking: true,
        ..Config::default()
    }
}

/// It is switched off, the app is not of this program, or the model hears them by itself.
#[tokio::test(flavor = "local", start_paused = true)]
async fn without_a_list_nothing_is_another_one_than_ever() {
    let gemini = "gemini-live:x";
    let hears_them = Config {
        live_provider: gemini.into(),
        ..any_model()
    };
    for (world, provider, asked) in [
        (world(json!({}), config()).0, CLAUDE, &["local"][..]),
        (World::from_outside(json!({}), while_they_talk()), CLAUDE, &["local"]),
        // The first is for what it points at.
        (world(json!({}), hears_them).0, gemini, &["", "local"]),
    ] {
        let (live, call) = (&world.session.live, &world.services.call);
        call.at_work.set(true);
        live.start(None, false);
        sleep(Duration::from_secs(1)).await;
        assert!(matches!(world.services.lists.borrow()[..], [None]));
        assert_eq!(*world.services.asked.borrow(), asked);
        breaks_off(&world, THEIR_HANDS).await;
        assert_eq!((call.stops.get(), call.hands.get()), (1, 0), "everything stops");
        live.stop();
        assert_eq!((call.ended.get(), live.is_at_work()), (1, false));
        moment().await;
        let told = [json!({"on": true, "provider": provider}), json!({"on": false})];
        assert_eq!(world.app.events(), told.map(|state| ("live.state".to_owned(), state)));
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn a_session_has_one_list_however_often_they_turn_it_on() {
    let (world, live) = world(json!({}), while_they_talk());
    desk(&world, &live).await;
    let first = list(&world);
    live.stop();
    desk(&world, &live).await;
    assert!(Rc::ptr_eq(&first, &list(&world)));
    assert_eq!(world.services.lists.borrow().len(), 2, "it is another conversation");
}

/// By the word, or with the keys, and then the app turns it off.
#[tokio::test(flavor = "local", start_paused = true)]
async fn what_they_asked_for_goes_on_when_they_mute_it() {
    for by_word in [true, false] {
        let (world, live) = world(json!({}), while_they_talk());
        let desk = desk(&world, &live).await;
        let (list, call) = (list(&world), &world.services.call);
        let mail = is_at_the_mail(&list);
        let off = match by_word {
            true => {
                desk.tell(News::Muted);
                json!({"on": false, "muted": true})
            }
            false => {
                live.stop();
                json!({"on": false})
            }
        };
        assert!(!live.hear(&sound(1)));
        moment().await;
        let on = json!({"on": true, "provider": CLAUDE});
        assert_eq!(world.app.heard("live.state"), [on, off], "they see it at once");

        // The app turns it off, too, when it hears of the word.
        live.stop();
        sleep(Duration::from_mins(5)).await;
        assert_eq!((call.ended.get(), live.is_at_work()), (0, true), "it is at the mail");
        list.ends(mail, Ended::Done(String::new()));
        call.through.notify_waiters();
        moment().await;
        assert_eq!((call.ended.get(), live.is_at_work()), (1, false));
        assert_eq!(world.app.heard("live.state").len(), 2, "they know it already");
        assert!(call.heard.borrow().is_empty());
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn with_nothing_left_to_do_it_ends_as_soon_as_they_mute_it() {
    for by_word in [true, false] {
        for is_at_work in [false, true] {
            let (world, live) = world(json!({}), while_they_talk());
            let desk = desk(&world, &live).await;
            let call = &world.services.call;
            // At something that is not on the list, such as a question to them.
            call.at_work.set(is_at_work);
            match by_word {
                true => desk.tell(News::Muted),
                false => live.stop(),
            }
            assert_eq!(call.ended.get(), usize::from(!is_at_work));
        }
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn who_unmutes_it_meanwhile_is_heard_by_the_same_one() {
    let (world, live) = world(json!({}), while_they_talk());
    desk(&world, &live).await;
    is_at_the_mail(&list(&world));
    let call = &world.services.call;
    live.stop();
    moment().await;
    live.start(None, false);
    assert!(live.hear(&sound(2)));
    call.through.notify_waiters();
    sleep(Duration::from_secs(1)).await;
    assert_eq!((call.ended.get(), &*call.heard.borrow()), (0, &vec![2]));
    assert_eq!(world.services.lists.borrow().len(), 1, "no other one began");
    let on = json!({"on": true, "provider": CLAUDE});
    let told = [on.clone(), json!({"on": false}), on];
    assert_eq!(world.app.heard("live.state"), told);

    live.stop();
    moment().await;
    assert_eq!(call.ended.get(), 0, "it is still at the mail");
    call.through.notify_waiters();
    moment().await;
    assert_eq!(call.ended.get(), 1);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn another_model_is_another_conversation() {
    let (world, live) = world(json!({}), any_model());
    desk(&world, &live).await;
    is_at_the_mail(&list(&world));
    live.stop();
    let call = &world.services.call;
    assert_eq!(call.ended.get(), 0);
    live.start(Some(CLAUDE.into()), false);
    assert_eq!(call.ended.get(), 1, "two of them would do it twice");
    sleep(Duration::from_secs(1)).await;
    assert!(live.hear(&sound(1)));
    assert_eq!(world.services.lists.borrow().len(), 2);
    let told = world.app.heard("live.state").pop();
    assert_eq!(told, Some(json!({"on": true, "provider": CLAUDE})));
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn esc_stops_it_when_nobody_is_heard_any_more() {
    let (world, live) = world(json!({}), while_they_talk());
    desk(&world, &live).await;
    is_at_the_mail(&list(&world));
    live.stop();
    breaks_off(&world, ESC).await;
    let call = &world.services.call;
    assert_eq!((call.stops.get(), call.ended.get()), (1, 0));
    call.through.notify_waiters();
    moment().await;
    assert_eq!(call.ended.get(), 1);
}

/// Nobody is there yet who would say it to the list.
#[tokio::test(flavor = "local", start_paused = true)]
async fn esc_while_the_next_one_begins_is_for_what_is_left_too() {
    let (world, live) = world(json!({}), any_model());
    desk(&world, &live).await;
    let list = list(&world);
    is_at_the_mail(&list);
    live.stop();
    world.services.call.starts_in.set(Duration::from_secs(1));
    live.start(Some(CLAUDE.into()), false);
    assert!(list.is_open());
    breaks_off(&world, ESC).await;
    assert!(!list.is_open(), "the next one would do it");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn the_other_side_can_hang_up_when_nobody_is_heard_any_more() {
    let (world, live) = world(json!({}), while_they_talk());
    let (hang_up, why) = oneshot::channel();
    world.services.call.hangs_up.replace(Some(why));
    desk(&world, &live).await;
    is_at_the_mail(&list(&world));
    live.stop();
    hang_up.send("the quota is used up".into()).unwrap();
    moment().await;
    assert_eq!((world.services.call.ended.get(), live.is_at_work()), (1, false));
    let told = world.app.heard("live.state").pop().unwrap();
    assert_eq!(told["error"], "the quota is used up");
    live.start(None, false);
    sleep(Duration::from_secs(1)).await;
    assert!(live.hear(&sound(1)));
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn nothing_on_the_list_outlasts_the_session() {
    for is_muted in [true, false] {
        let (world, live) = world(json!({}), while_they_talk());
        desk(&world, &live).await;
        is_at_the_mail(&list(&world));
        if is_muted {
            live.stop();
        }
        world.session.hang_up();
        assert_eq!(world.services.call.ended.get(), 1);
        moment().await;
        assert_eq!(world.app.heard("live.state").len(), 2, "they hear once that it is off");
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn who_points_while_they_talk_stops_nothing() {
    let (world, live) = world(json!({"mode": "drive"}), while_they_talk());
    desk(&world, &live).await;
    let (list, call) = (list(&world), &world.services.call);
    let hears = || (call.hands.get(), call.stops.get());
    they_say(MAIL, &list);
    breaks_off(&world, THEIR_HANDS).await;
    assert_eq!(hears(), (1, 0));
    breaks_off(&world, ESC).await;
    assert_eq!(hears(), (1, 1));
    list.goes_whole(MAIL.into());
    breaks_off(&world, THEIR_HANDS).await;
    assert_eq!(hears(), (1, 2), "they have finished");
}

/// It has no list to go back to, and the app runs nothing more before it has let go.
#[tokio::test(flavor = "local", start_paused = true)]
async fn a_task_stops_when_they_point_and_they_are_still_heard() {
    let never = Reply {
        before_first: Duration::from_secs(9999),
        ..Reply::from("done\n")
    };
    let world = World::with(json!({}), ScriptedModel::new([never]), while_they_talk());
    desk(&world, &world.session.live).await;
    world.say("input.text.append", json!({"text": "tidy up"})).await;
    they_say(MAIL, &list(&world));
    assert!(world.place.floor.is_busy());
    breaks_off(&world, THEIR_HANDS).await;
    assert!(!world.place.floor.is_busy());
    let states = world.app.values("task.updated", "state");
    assert_eq!(states, ["active", "stopped"]);
    assert_eq!(world.app.labels().last().unwrap(), "Listening", "it takes lines again");
    let call = &world.services.call;
    assert_eq!((call.hands.get(), call.stops.get()), (1, 0));
}
