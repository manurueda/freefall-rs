//! A desk whose lines are for the entries of a list: which of them run while they still talk, whose words an order is
//! in, and what the list hears.

use std::rc::Rc;

use dardo_gate::early::Why;
use dardo_instant::Last;
use dardo_list::Did;
use dardo_live::Desk;
use futures_util::future::join;

use super::*;
use crate::session::asked::tests::{FakeWork, SAID, TYPED, with_a_list};
use crate::session::desk::LiveDesk;
use crate::session::spoken::Spoken;
use crate::session::trace::Trace;

/// They write a text and have it sent, all in one order.
const WRITES_AND_SENDS: &str = "Escribe llego tarde y envíalo.";

/// A conversation that works from a list. They have finished with what is [`TYPED`] on it, and still talk of what is
/// [`SAID`].
struct Talk {
    world: World,
    desk: LiveDesk,
    list: Rc<FakeWork>,
}

impl Talk {
    /// In an app that says what has the keys, which is a message. It `can` do this, too.
    fn with(can: &[&str]) -> Talk {
        let can = [&["ax.focus"][..], can].concat();
        let (world, live) = world(json!({"mode": "drive", "capabilities": can}), judged_by_words());
        world.app.focused.replace(Some(named("AXTextArea", "Message")));
        world.app.says_yes.set(true);
        let (asked, list, _) = with_a_list();
        let desk = LiveDesk {
            place: world.place.clone(),
            planning: world.session.planning.clone(),
            turn: None,
            asked: asked.into(),
            spoken: Spoken::new(world.place.clone(), Trace::default()).into(),
            live: Rc::downgrade(&live),
        };
        Talk { world, desk, list }
    }

    /// The same without a list.
    fn as_ever(self) -> Talk {
        let desk = LiveDesk {
            asked: Rc::default(),
            ..self.desk
        };
        Talk { desk, ..self }
    }

    async fn in_front(&self, app: &str) {
        let state = json!({
            "held": [], "pointer": {"x": 0, "y": 0}, "drive_consent": true, "frontmost_app": app,
        });
        self.world.say("client.state", state).await;
    }

    /// So often they were asked something.
    fn asks(&self) -> usize {
        self.world.app.heard("confirm.request").len()
    }
}

/// Its text would be typed now, and once more after their end.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_order_that_sends_runs_whole_once_they_have_finished_and_nothing_of_it_before() {
    for (words, lines) in [
        (WRITES_AND_SENDS, &["type \"llego tarde\"", "press return"][..]),
        ("Envíalo.", &["press return"]),
    ] {
        let talk = Talk::with(&["undo"]);
        let Talk { world, desk, list } = &talk;
        world.place.client.did(Last::wrote(world.place.clock.now()));
        desk.tell(heard(words, false));
        sleep(Duration::from_millis(1)).await;
        let until_now = world.app.events().len();
        desk.works_for(Some(SAID));
        let held = desk.order(words).unwrap().run.await;
        assert_eq!(held, Ordered::AfterTheEnd(Why::Sends), "{words}");
        sleep(Duration::from_millis(1)).await;
        assert_eq!(world.app.events().len(), until_now, "{words}: the app hears nothing");
        assert!(list.0.borrow().is_empty(), "{words}");

        desk.works_for(Some(TYPED));
        let sent = desk.order(words).unwrap().run.await;
        assert!(matches!(sent, Ordered::Done(_)), "{words}: {sent:?}");
        assert_eq!(world.app.lines(), lines);
        assert_eq!(talk.asks(), 0, "{words}: they said so themselves");
        let told: Vec<_> = list.0.borrow().iter().map(|(entry, did)| (*entry, did.line)).collect();
        let each: Vec<_> = (1..).take(lines.len()).map(|line| (TYPED, line)).collect();
        assert_eq!(told, each, "{words}");
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn nothing_is_typed_when_they_go_on_while_the_app_looks_for_the_field() {
    let Talk { world, desk, list } = Talk::with(&["undo"]);
    world.app.tells_in.set(Duration::from_millis(500));
    desk.tell(heard(WRITES_AND_SENDS, false));
    desk.works_for(Some(TYPED));
    let they_go_on = async {
        sleep(Duration::from_millis(200)).await;
        desk.works_for(Some(SAID));
    };
    let (came, ()) = join(desk.order(WRITES_AND_SENDS).unwrap().run, they_go_on).await;
    assert_eq!(came, Ordered::AfterTheEnd(Why::Sends));
    assert_eq!(world.app.heard("ax.query").len(), 1);
    assert!(world.app.lines().is_empty() && list.0.borrow().is_empty());
}

/// Why another one waits is for the list, and nobody shows it to them.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_order_runs_while_they_talk_when_it_can_be_taken_back() {
    let opens = "open \"Notes\"";
    for (can, refuses, lines, came) in [
        (
            &["undo"][..],
            None,
            &[opens][..],
            Ordered::Done(format!("{opens} (ok)")),
        ),
        // The app sees that it could not put this one back.
        (
            &["undo"],
            Some("only_after_the_end: overwrites"),
            &[opens],
            Ordered::AfterTheEnd(Why::Overwrites),
        ),
        // It never puts anything back.
        (&[], None, &[], Ordered::AfterTheEnd(Why::Unknown)),
    ] {
        let Talk { world, desk, list } = Talk::with(can);
        world.app.fails.borrow_mut().extend(refuses);
        desk.tell(heard("open Notes", false));
        desk.works_for(Some(SAID));
        assert_eq!(desk.order("open Notes").unwrap().run.await, came);
        sleep(Duration::from_millis(1)).await;
        assert_eq!(world.app.lines(), lines, "{came:?}");
        assert_eq!(list.0.borrow().len(), lines.len(), "{came:?}");
        for kind in ["say", "error", "confirm.request"] {
            assert!(world.app.heard(kind).is_empty(), "{came:?}: {kind}");
        }
    }
}

/// By the time the app has done one, the hand can be at the next entry, or gone.
#[tokio::test(flavor = "local", start_paused = true)]
async fn the_list_hears_of_each_line_for_the_entry_that_it_began_for() {
    let talk = Talk::with(&["undo", "cancel"]);
    talk.in_front("Mail").await;
    let Talk { world, desk, list } = &talk;
    world.app.takes.set(Duration::from_secs(1));
    desk.works_for(Some(SAID));
    let turn = desk.take_turn().unwrap();
    let the_hand_goes_on = async {
        sleep(Duration::from_millis(500)).await;
        desk.works_for(Some(TYPED));
    };
    let (opened, ()) = join(turn.act("open \"Notes\""), the_hand_goes_on).await;
    assert!(opened.unwrap().ran());
    let broken_off = timeout(Duration::from_millis(50), turn.act("press tab"));
    assert!(broken_off.await.is_err());
    drop(turn);
    sleep(Duration::from_secs(2)).await;
    // Their "cancel" is one, too.
    desk.cancel("cancel", false).unwrap().run.await;
    assert_eq!(world.app.lines(), ["open \"Notes\"", "press tab", "cancel any"]);
    let did = |line, on: Option<&str>| Did {
        line,
        on: on.map(Into::into),
    };
    let told = [
        (SAID, did(1, Some("Mail"))),
        (TYPED, did(2, None)),
        (TYPED, did(3, Some("Mail"))),
    ];
    assert_eq!(*list.0.borrow(), told);
}

/// A model wrote the step. It can have heard them wrong, or read that on a page.
#[tokio::test(flavor = "local", start_paused = true)]
async fn a_step_that_they_did_not_ask_for_themselves_is_asked_about() {
    for (said, made_for, asks) in [
        ("look for a train", Some(TYPED), 1),
        ("look for a train and close the tab", Some(TYPED), 0),
        // This order is in their own words. It stands on the list only by the time it runs.
        ("look for a train", None, 0),
    ] {
        let talk = Talk::with(&["undo"]);
        talk.in_front("Safari").await;
        let desk = &talk.desk;
        desk.tell(heard(said, false));
        desk.works_for(made_for);
        let closes = desk.order("close the tab").unwrap();
        desk.works_for(Some(TYPED));
        let came = closes.run.await;
        assert!(matches!(came, Ordered::Done(_)), "{said}, {made_for:?}: {came:?}");
        assert_eq!(talk.asks(), asks, "{said}, {made_for:?}");
        assert_eq!(talk.world.app.lines(), ["press cmd+w"]);
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn only_they_teach_it_a_shortcut() {
    let talk = Talk::with(&[]);
    for (entry, is_taught) in [(None, true), (Some(TYPED), false)] {
        talk.desk.works_for(entry);
        let order = talk.desk.order("Cuando diga correo, abre Gmail.");
        // Any other order does something on the computer.
        assert_eq!(order.is_some_and(|order| !order.acts), is_taught, "{entry:?}");
    }
}

/// With a list each sentence comes by itself. Without one the last four hundred letters count, as ever.
#[tokio::test(flavor = "local", start_paused = true)]
async fn the_first_sentence_of_a_long_order_counts_for_its_last_line() {
    for (talk, asks) in [(Talk::with(&[]), 0), (Talk::with(&[]).as_ever(), 1)] {
        // Nobody knows what it deletes there.
        talk.world.app.focused.take();
        talk.desk.tell(heard("delete the old drafts", false));
        for _ in 0..20 {
            let more = "and look for a train to the coast that leaves before nine";
            talk.desk.tell(heard(more, true));
        }
        let turn = talk.desk.take_turn().unwrap();
        let deletes = turn.act("press cmd+delete").await.unwrap();
        assert!(deletes.ran(), "{deletes}");
        assert_eq!(talk.asks(), asks);
    }
}

/// Also when it could put things back.
#[tokio::test(flavor = "local", start_paused = true)]
async fn without_a_list_the_app_hears_what_it_always_did() {
    let talk = Talk::with(&["undo", "ax.at"]).as_ever();
    let Talk { world, desk, .. } = &talk;
    world.app.there.replace(Some(named("AXLink", "Trains")));
    desk.works_for(Some(SAID));
    let song = desk.order("next song").unwrap().run.await;
    assert_eq!(song, Ordered::Done("press nexttrack (ok)".into()));
    // It shows the screen after that.
    sleep(Duration::from_millis(1)).await;
    assert!(desk.take_turn().unwrap().act("click 10 10").await.unwrap().ran());
    let line = |cmd_id: &str, line: &str, frame_seq: u32| {
        let cmd = json!({"cmd_id": cmd_id, "line": line, "frame_seq": frame_seq, "mode": "drive"});
        ("computer.commands".to_owned(), json!({ "cmds": [cmd] }))
    };
    let asks = json!({"query_id": "ax_1", "at": {"x": 10, "y": 10, "frame_seq": 2}});
    let as_ever = [
        line("c_000000000001", "press nexttrack", 1),
        ("ax.query".to_owned(), asks),
        line("c_000000000002", "click 10 10", 2),
    ];
    let events = world.app.events().into_iter();
    let told = events.filter(|(kind, _)| ["ax.query", "computer.commands"].contains(&&**kind));
    assert_eq!(told.collect::<Vec<_>>(), as_ever);
}
