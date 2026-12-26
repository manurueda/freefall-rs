use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use dardo_gate::early::{Early, Seen, of_line};
use dardo_gate::keys::Held;
use dardo_gate::{Action, AskedFor, Asks};
use dardo_kernel::job::unless;
use dardo_lines::{Element, itself};
use dardo_protocol::brain::{AxElement, AxElements, Unread};
use dardo_protocol::{Mode, NotDone};
use futures_util::future::join;
use tokio::task::LocalSet;
use tokio::time::{Instant, sleep};

use super::*;
use crate::obstacles::Came;
use crate::repeats::Repeat;
use crate::story::How;
use crate::testing::{LINE_TAKES, World, element, frame_at, line, line_on, screen, settings};
use crate::unread::why_unread;

async fn on(world: &World, lines: &[&str]) -> Vec<String> {
    LocalSet::new().run_until(world.act(lines)).await
}

fn in_mode(mode: Mode) -> World {
    World::new(Settings { mode, ..settings() })
}

/// A field, and a button that sends.
fn form(world: &World) {
    let row = |n, role: &str, title: &str, y, w| AxElement {
        n: Some(n),
        role: role.into(),
        title: Some(title.into()),
        y,
        w,
        h: 20,
        ..AxElement::default()
    };
    let table = AxElements {
        table: "t".into(),
        frame_seq: 1,
        frame: [1000, 800],
        elements: Some(vec![
            row(1, "AXTextField", "Subject", 0, 200),
            row(2, "AXButton", "Send", 50, 40),
        ]),
        truncated: None,
        unchanged: None,
    };
    world.elements.receive(table).unwrap();
}

#[tokio::test(start_paused = true)]
async fn runs_lines_in_order_and_says_how_they_ended() {
    let world = World::new(settings());
    let log = on(&world, &["click 10 10", "type \"hello\"", "say \"done\""]).await;
    assert_eq!(log, ["click 10 10 (ok)", "type \"hello\" (ok)", "say \"done\" (ok)"]);
    assert_eq!(world.hands.ran(), ["click 10 10", "type \"hello\"", "say \"done\""]);
}

/// It opened the same app twice, and then reached for the app switcher.
#[tokio::test(start_paused = true)]
async fn a_line_says_that_what_it_opened_stays_behind() {
    let world = in_mode(Mode::Background);
    world.hands.stays_behind.set(true);
    let runner = world.runner();
    let lines = ["open \"Notes\"".to_owned(), "press return".into()];
    let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    assert!(log.iter().all(Ended::ran));
    let told = log[0].to_string();
    assert!(told.starts_with("open \"Notes\" (ok, but it stays behind"), "{told}");
    let menu = "turns \"Work behind my windows\" off in the menu";
    assert!(told.contains(menu) && told.contains("tell them that once"), "{told}");
    assert_eq!(log[1].to_string(), "press return (ok)");
}

/// Else it would wait for the page to load, or open it once more.
#[tokio::test(start_paused = true)]
async fn a_line_says_that_what_it_opens_was_open_already() {
    let world = World::new(settings());
    world.hands.is_open.set(true);
    let log = on(&world, &["open \"https://example.com/plan\"", "open \"Notes\""]).await;
    assert_eq!(
        log,
        [
            "open \"https://example.com/plan\" (ok, it was open already and is in front)",
            "open \"Notes\" (ok)"
        ]
    );
}

/// The box looked empty, and it picked again.
#[tokio::test(start_paused = true)]
async fn a_line_says_what_the_list_says_after_it() {
    let world = World::new(settings());
    world.hands.chosen.set(Some("Send \"news\""));
    let log = on(&world, &["click 40 60", "click 40 60"]).await;
    assert_eq!(
        log,
        [
            "click 40 60 (ok, and the list says \"Send \\\"news\\\"\" now, whatever the picture shows)",
            "click 40 60 (ok)"
        ]
    );
}

/// It looked for the card in its next picture, and showed it once more.
#[tokio::test(start_paused = true)]
async fn a_line_says_that_no_picture_has_what_it_shows() {
    let world = World::new(settings());
    let lines = ["open \"Dardo news\"", "open \"Dardo list\"", "open \"Dardo history\""];
    let log = on(&world, &lines).await;
    assert_eq!(
        log,
        [
            "open \"Dardo news\" (ok, they have it before them, and the pictures you get leave it out)",
            "open \"Dardo list\" (ok, they have it before them, and the pictures you get leave it out)",
            "open \"Dardo history\" (ok)"
        ]
    );
}

/// The app that lists its elements does it after it sent the picture.
#[tokio::test(start_paused = true)]
async fn only_a_line_with_a_place_waits_for_the_elements() {
    for (lines, ms) in [
        (
            &["press return", "type \"hello\"", "open \"Notes\"", "say \"done\""][..],
            0,
        ),
        (&["press #1"], 300),
        (&["click 10 10"], 300),
        (&["move 10 10", "hold mouse"], 600),
    ] {
        let world = World::new(settings());
        form(&world);
        world.ring.push(frame_at(2, 0.0));
        let start = Instant::now();
        let ended = on(&world, lines).await;
        let waited = start.elapsed() - LINE_TAKES * ended.len() as u32;
        assert_eq!(waited.as_millis(), ms, "{ended:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn lines_that_make_no_sense_never_start() {
    let world = World::new(settings());
    for (lines, why) in [
        (
            &["click 10 10", "click 5000 10"][..],
            "bad line \"click 5000 10\": point 5000,10 outside screenshot",
        ),
        (
            &["press return\nclick 1 1"],
            "more than one line: \"press return\\nclick 1 1\"",
        ),
        (&["hello there"], "not a command: \"hello there\""),
        (&[], "need at least one command"),
    ] {
        let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let refused = LocalSet::new().run_until(world.runner().act(&lines)).await;
        assert_eq!(refused.unwrap_err(), why);
    }
    assert!(world.hands.calls.borrow().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_no_from_the_user_stops_everything_after_it() {
    let world = World::new(settings());
    form(&world);
    world.decider.score.set(4.0);
    world.user.says_no.set(true);
    let log = on(&world, &["click 10 55", "press return"]).await;
    assert!(log[0].starts_with("click 10 55 (denied: "), "{log:?}");
    assert_eq!(*world.user.asked.borrow(), ["Send it?"]);
    assert_eq!(*world.hands.calls.borrow(), ["withdraw click 10 55"]);
}

#[tokio::test(start_paused = true)]
async fn a_click_is_judged_by_what_the_client_finds_there() {
    let there = |title: &str| element("AXButton", title);
    for (there, log, asked) in [
        (None, "click 10 55 (ok)", &[][..]),
        (Some(there("Save")), "click 10 55 on \"Save\" (ok)", &[]),
        (
            Some(there("Delete account")),
            "click 10 55 on \"Delete account\" (ok)",
            &["Press “Delete account”?"],
        ),
    ] {
        let world = World::new(settings());
        world.hands.there.replace(there.map(Into::into));
        assert_eq!(on(&world, &["click 10 55"]).await, [log]);
        assert_eq!(*world.user.asked.borrow(), asked);
    }
}

#[tokio::test(start_paused = true)]
async fn a_field_is_written_into_after_a_click_and_only_return_asks() {
    let world = World::new(settings());
    let field = element("AXTextArea", "Write a reply");
    world.hands.there.replace(Some(field.into()));
    on(&world, &["click 10 55", "type \"Yes, on Friday\""]).await;
    assert!(world.user.asked.borrow().is_empty());
    on(&world, &["click 10 55", "press return"]).await;
    assert_eq!(*world.user.asked.borrow(), ["Send the message?"]);
}

#[tokio::test(start_paused = true)]
async fn a_key_is_judged_by_what_has_the_keys_in_its_turn() {
    let asks = ["Send the message?"];
    for (lines, asked) in [
        (&["press return"][..], &asks[..]),
        // It was written before the Tab moved them.
        (&["press tab", "press return"], &asks),
        (&["press tab", "type \"I am late\""], &[]),
    ] {
        let world = World::new(settings());
        let message = element("AXTextArea", "Message");
        world.hands.keys.replace(Some(message.into()));
        on(&world, lines).await;
        assert_eq!(*world.user.asked.borrow(), asked, "{lines:?}");
    }
}

/// What has the keys, as its app tells it.
fn keys(role: &str, takes_text: Option<bool>) -> Option<Arc<Element>> {
    let element = element(role, "Sign in");
    Some(Arc::new(Element { takes_text, ..element }))
}

const NO_FIELD: &str = "(refused: no field has the keys: click the field first (for a game without fields: press a))";

/// On a page the letters are shortcuts: in a mail program they throw mails
/// away.
#[tokio::test(start_paused = true)]
async fn nothing_is_typed_where_no_text_takes_it() {
    let (page, button) = (keys("AXWebArea", Some(false)), keys("AXButton", Some(false)));
    let (ana, both) = ("type \"Ana\"", "type \"Ana and Luis\"");
    for (lines, keys, runs) in [
        (&[ana][..], &page, false),
        (&[both], &page, false),
        (&[both], &button, false),
        (&["press tab", ana], &page, false),
        // The body of a mail.
        (&[ana], &keys("AXWebArea", Some(true)), true),
        // Its app does not answer.
        (&[ana], &None, true),
        (&["press a"], &page, true),
    ] {
        let world = World::new(settings());
        world.hands.keys.replace(keys.clone());
        let lines = [lines, &["press return"]].concat();
        let log = on(&world, &lines).await;
        let typed = lines.len() - 2;
        let (ran, how) = if runs { (lines.len(), "(ok)") } else { (typed, NO_FIELD) };
        assert!(
            log[typed].starts_with(lines[typed]) && log[typed].ends_with(how),
            "{log:?}"
        );
        // Not the Return after it, either.
        assert_eq!(world.hands.ran(), lines[..ran], "{keys:?}");
        assert!(runs || world.user.asked.borrow().is_empty(), "nobody is asked about it");
    }
}

/// A list has the keys. Each letter looked for a line there, so nobody may send
/// the text, or say that it is written, before a model has looked.
#[tokio::test(start_paused = true)]
async fn a_text_for_what_may_take_none_needs_a_look() {
    let (drive, list) = (in_mode(Mode::Drive), keys("AXTable", None));
    let by_themselves = World::new(Settings {
        blind: true,
        ..in_mode(Mode::Drive).settings
    });
    for (world, keys, runs) in [
        (&drive, &list, false),
        // A game.
        (&drive, &keys("AXGroup", None), false),
        // It takes a text, or its app says nothing.
        (&drive, &keys("AXTextArea", Some(true)), true),
        (&drive, &keys("AXTextArea", None), true),
        (&drive, &None, true),
        // Its window may be behind another.
        (&in_mode(Mode::Background), &list, true),
        // The user typed it, and sees where it goes.
        (&by_themselves, &list, true),
    ] {
        world.hands.keys.replace(keys.clone());
        let runner = world.runner();
        let lines = ["type \"Hi Ana\"", "say \"Sent.\""].map(str::to_owned);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert_eq!(log.len(), if runs { 2 } else { 1 }, "{keys:?} {log:?}");
        let told = log[0].to_string();
        assert_eq!(told.contains("(error: not_seen: "), !runs, "{told}");
        let news = runner.story.take_news();
        assert_eq!(
            news.iter().any(|news| news.contains("do not say that it is written")),
            !runs
        );
        assert_eq!(runner.halt.stopped(), None);
    }
}

/// A drawing program in a browser opens the field for a width with the click on it, and says so when the text is in it.
#[tokio::test(start_paused = true)]
async fn a_field_that_a_click_opened_may_say_so_late() {
    let (page, table) = (keys("AXGroup", None), keys("AXTable", None));
    let field = |value: &str| {
        let element = element("AXTextField", "W");
        let value = value.into();
        Some(Arc::new(Element { value, ..element }))
    };
    for (before, after, comes_ms, runs, within_ms) in [
        (&page, field("390"), 100, true, 100..200),
        // Whatever else stands in it.
        (&page, field("390 px"), 220, true, 220..320),
        // It has the keys, and the text went somewhere else.
        (&page, field("100"), 100, false, 300..400),
        (&page, field("390"), 900, false, 300..400),
        // In a list nothing opens.
        (&table, field("390"), 100, false, 0..60),
    ] {
        let world = in_mode(Mode::Drive);
        world.hands.keys.replace(before.clone());
        let (hands, told) = (world.hands.clone(), format!("{after:?}"));
        let start = Instant::now();
        let runner = world.runner();
        let lines = ["type \"390\"", "press tab"].map(str::to_owned);
        let act = async {
            tokio::task::spawn_local(async move {
                sleep(Duration::from_millis(comes_ms)).await;
                hands.keys.replace(after);
            });
            let log = runner.act(&lines).await.unwrap();
            (log, start.elapsed().as_millis() as u64)
        };
        let (log, waited) = LocalSet::new().run_until(act).await;
        assert_eq!(log.len(), if runs { 2 } else { 1 }, "{told} {log:?}");
        assert_eq!(log[0].to_string().contains("(error: not_seen: "), !runs, "{log:?}");
        assert!(within_ms.contains(&waited), "{waited} ms for {told}");
    }
}

/// A click for a menu went to another chat.
#[tokio::test(start_paused = true)]
async fn a_message_is_not_for_a_stranger() {
    for (line, name, runs) in [
        ("type \"At seven.\"", "Type a message to Bob", false),
        ("press return", "Type a message to Bob", false),
        // It sends nothing.
        ("press cmd+a", "Type a message to Bob", true),
        ("type \"At seven.\"", "Type to search", true),
        ("type \"At seven.\"", "Type a message to Ana", true),
    ] {
        let world = World::new(settings());
        world.hands.stranger.replace(Some("Bob"));
        world.hands.keys.replace(Some(element("AXTextArea", name).into()));
        let runner = world.runner();
        let lines = ["press tab", line, "say \"Sent.\""].map(str::to_owned);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert_eq!(log[1].ran(), runs, "{log:?}");
        assert_eq!(world.hands.ran().len(), if runs { 3 } else { 1 }, "{line} in {name}");
        let news = runner.story.take_news().concat();
        assert_eq!(news.contains("a message to \"Bob\""), !runs, "{news}");
        assert_eq!(runner.halt.stopped(), None, "it may go on from there");
        assert!(runs || world.user.asked.borrow().is_empty(), "nobody is asked about it");
    }
}

/// The model has clicked and not looked, and Ana's message is next.
#[tokio::test(start_paused = true)]
async fn what_does_not_say_who_gets_it_waits_until_the_model_has_looked() {
    for (line, name, waits) in [
        ("type \"At seven.\"", "Write a message", true),
        ("press return", "Write a message", true),
        ("press return", "", true),
        ("type \"At seven.\"", "Type a message to Ana", false),
        ("press return", "Type a message to Ana", false),
        ("type \"Ana\"", "Type to search", false),
        ("press cmd+a", "Write a message", false),
    ] {
        let world = World::new(settings());
        world.user.asked_for.replace(AskedFor::in_words("send it"));
        world.hands.unseen.replace(Some("Ana"));
        world.hands.keys.replace(Some(element("AXTextArea", name).into()));
        let runner = world.runner();
        let lines = [line, "say \"Sent.\""].map(str::to_owned);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert_eq!(log[0].ran(), !waits, "{line} in {name}: {log:?}");
        assert_eq!(world.hands.ran().len(), if waits { 0 } else { 2 }, "{line} in {name}");
        let news = runner.story.take_news().concat();
        assert_eq!(news.contains("this is for \"Ana\""), waits, "{news}");
        assert_eq!(runner.halt.stopped(), None, "it may go on from there");
        assert!(world.user.asked.borrow().is_empty(), "nobody is asked about it");
    }
}

/// It went out, and the list does not say so yet.
#[tokio::test(start_paused = true)]
async fn the_model_looks_once_before_anybody_gets_a_message_twice() {
    for (line, name, is_for_somebody) in [
        ("type \"At seven.\"", "Type a message to Ana", true),
        ("press return", "Type a message to Ana", true),
        ("type \"At seven.\"", "Message", true),
        ("press return", "Message", true),
        // Nobody gets it.
        ("type \"Ana\"", "Type to search", false),
        ("press return", "Type to search", false),
    ] {
        let world = World::new(settings());
        world.user.asked_for.replace(AskedFor::in_words("send it"));
        world.hands.has_theirs.replace(Some("Ana"));
        world.hands.keys.replace(Some(element("AXTextArea", name).into()));
        let runner = world.runner();
        let act = |lines: &[&str]| {
            let lines: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            let runner = runner.clone();
            async move { runner.act(&lines).await.unwrap() }
        };
        LocalSet::new()
            .run_until(async {
                let log = act(&[line, "say \"Sent.\""]).await;
                assert_eq!(log[0].ran(), !is_for_somebody, "{log:?}");
                let ran = if is_for_somebody { 0 } else { 2 };
                assert_eq!(world.hands.ran().len(), ran, "{line} in {name}");
                let news = runner.story.take_news().concat();
                assert_eq!(
                    news.contains("the message to \"Ana\" may be there already"),
                    is_for_somebody,
                    "{news}"
                );
                assert_eq!(runner.halt.stopped(), None, "it may go on from there");
                let log = act(&[line]).await;
                assert!(log.last().unwrap().ran(), "it was told once: {log:?}");
            })
            .await;
        assert!(world.user.asked.borrow().is_empty(), "nobody is asked about it");
    }
}

/// It was pressed, and the page takes its time.
#[tokio::test(start_paused = true)]
async fn the_model_looks_once_before_anybody_pays_twice() {
    let world = World::new(settings());
    world.hands.there.replace(Some(element("AXButton", "Pay").into()));
    world.hands.may_be_paid.set(true);
    let runner = world.runner();
    let act = |lines: &[&str]| {
        let lines: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        let runner = runner.clone();
        async move { runner.act(&lines).await.unwrap() }
    };
    LocalSet::new()
        .run_until(async {
            let log = act(&["click 10 10", "say \"Paid.\""]).await;
            assert!(log.iter().all(|line| !line.ran()), "{log:?}");
            let news = runner.story.take_news().concat();
            assert!(news.contains("click 10 10 refused, and nothing was pressed"), "{news}");
            assert!(world.user.asked.borrow().is_empty(), "nobody is asked about it");
            assert_eq!(runner.halt.stopped(), None, "it may go on from there");
            let log = act(&["click 10 10"]).await;
            assert!(log.last().unwrap().ran(), "it was told once: {log:?}");
        })
        .await;
    assert_eq!(world.hands.paid.borrow()[..], ["click 10 10"]);
}

#[tokio::test(start_paused = true)]
async fn the_model_hears_how_to_type_after_all_and_may_write_it_again() {
    let world = World::new(settings());
    world.hands.keys.replace(keys("AXWebArea", Some(false)));
    let runner = world.runner();
    let lines = ["type \"Ana\"".to_owned()];
    LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    assert!(runner.story.take_news()[0].contains("Click the field first"));
    assert_eq!(runner.halt.stopped(), None);
    let turn = runner.repeats.borrow_mut().end_turn(false);
    assert_eq!(turn, Repeat::No, "what did not run is no repeat");
}

/// They said "write", and the model would send it, too.
#[tokio::test(start_paused = true)]
async fn what_they_only_dictated_is_not_sent_and_the_model_goes_on_from_there() {
    let world = World {
        asks: Asks::Announces,
        ..World::new(settings())
    };
    world.user.asked_for.replace(AskedFor::in_words("escribe hola"));
    world.hands.there.replace(Some(element("AXTextArea", "Message").into()));
    let runner = world.runner();
    let lines = ["click 10 55", "type \"hola\"", "press return", "say \"Sent.\""].map(str::to_owned);
    let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    let refused = log[2].to_string();
    assert!(refused.contains("(refused: they asked you to write it"), "{refused}");
    assert_eq!(world.hands.ran(), lines[..2], "and it does not say that it is sent");
    assert!(runner.story.take_news()[0].contains("not to send it"));
    assert_eq!(runner.halt.stopped(), None);
    assert!(world.user.asked.borrow().is_empty());
}

/// In a dry run no click gives a field the keys.
#[tokio::test(start_paused = true)]
async fn a_dry_run_types_whatever_has_the_keys() {
    let world = in_mode(Mode::DryRun);
    world.hands.keys.replace(keys("AXWebArea", Some(false)));
    let log = on(&world, &["press tab", "type \"Ana\""]).await;
    assert!(log[1].contains("(ok"), "{log:?}");
}

/// A search that opens takes the keys a moment after its shortcut.
#[tokio::test(start_paused = true)]
async fn a_field_may_take_the_keys_a_little_later() {
    for (comes_ms, is_new, runs, within_ms) in [
        (700, false, true, 700..760),
        (1400, false, false, 1000..1060),
        // Nothing has moved them for a while, and nothing will.
        (200, true, false, 0..10),
    ] {
        let world = World::new(settings());
        world.hands.keys.replace(keys("AXWebArea", Some(false)));
        world.hands.report.borrow_mut().is_new = is_new;
        let hands = world.hands.clone();
        let start = Instant::now();
        let log = LocalSet::new()
            .run_until(async {
                tokio::task::spawn_local(async move {
                    sleep(Duration::from_millis(comes_ms)).await;
                    hands.keys.replace(keys("AXTextField", Some(true)));
                });
                world.act(&["type \"Ana\""]).await
            })
            .await;
        assert_eq!(log[0].ends_with("(ok)"), runs, "{log:?}");
        let waited = start.elapsed().as_millis() as u64;
        assert!(within_ms.contains(&waited), "{waited} ms for {comes_ms} ms");
    }
}

#[tokio::test(start_paused = true)]
async fn who_is_never_asked_waits_only_for_the_field_of_a_text() {
    for (line, asks, needs) in [
        ("press return", Asks::First, true),
        ("press return", Asks::Announces, true),
        ("press return", Asks::Never, false),
        ("type \"Ana\"", Asks::Never, true),
    ] {
        let world = World {
            asks,
            ..World::new(settings())
        };
        world.hands.keys.replace(keys("AXTextField", Some(true)));
        on(&world, &["press tab", line]).await;
        assert_eq!(world.hands.asked_keys.get() > 0, needs, "{line} {asks:?}");
    }
}

/// Each question to the app takes a moment, and who has finished waits for none that is not needed.
#[tokio::test(start_paused = true)]
async fn the_app_is_asked_only_what_a_line_needs() {
    for (lines, keys, there) in [
        (&["click 300 300"][..], 0, 1),
        (&["drag 300 300 500 500"], 0, 2),
        (&["move 300 300", "hold mouse"], 0, 1),
        (&["scroll 300 300 down"], 0, 0),
        // What has the keys, and then whether the text went into something.
        (&["type \"hello\""], 2, 0),
        (&["press return"], 1, 0),
        (&["press cmd+w"], 0, 0),
        (&["press #1"], 0, 0),
        (&["type #1 \"hello\""], 0, 0),
        (
            &["open \"Notes\"", "tab \"Timetable\"", "say \"Open.\"", "wait 100"],
            0,
            0,
        ),
    ] {
        let world = World::new(settings());
        form(&world);
        let log = on(&world, lines).await;
        assert!(log.iter().all(|line| line.contains("(ok")), "{log:?}");
        let asked = (world.hands.asked_keys.get(), world.hands.asked_there.get());
        assert_eq!(asked, (keys, there), "{lines:?}");
    }
}

/// Then it also says what is there in the turn of a line: once, and never for one that lands on
/// nothing.
#[tokio::test(start_paused = true)]
async fn while_they_talk_the_app_is_asked_what_a_line_lands_on_now() {
    for (line, keys, there) in [
        ("click 300 300", 0, 2),
        ("drag 300 300 500 500", 0, 4),
        ("scroll 300 300 down", 0, 1),
        ("move 300 300", 0, 1),
        ("press #1", 0, 1),
        ("type #1 \"hello\"", 0, 1),
        ("type \"hello\"", 2, 0),
        ("press return", 2, 0),
        ("press cmd+w", 1, 0),
        ("open \"Notes\"", 0, 0),
        ("tab \"Timetable\"", 0, 0),
        ("choose \"File > Save\"", 0, 0),
        ("say \"Open.\"", 0, 0),
        ("wait 100", 0, 0),
    ] {
        let world = World::new(settings());
        form(&world);
        world.user.still_talks.set(true);
        on(&world, &[line]).await;
        let asked = (world.hands.asked_keys.get(), world.hands.asked_there.get());
        assert_eq!(asked, (keys, there), "{line}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_mode_refuses_lines_before_the_client_hears_of_them() {
    let world = in_mode(Mode::Background);
    let log = on(
        &world,
        &["hold shift", "press cmd+space", "type \"notes\"", "release shift"],
    )
    .await;
    assert_eq!(world.hands.ran(), ["hold shift"]);
    assert_eq!(log[1], "press cmd+space (refused: background mode)");
    let guide = in_mode(Mode::Guide);
    on(&guide, &["click 1 1", "say \"click there\""]).await;
    assert_eq!(guide.hands.ran(), ["say \"click there\""]);
}

#[tokio::test(start_paused = true)]
async fn a_failed_line_ends_the_turn_and_tells_what_to_do_instead() {
    let world = in_mode(Mode::Background);
    world.hands.fails.borrow_mut().push_back(Some("no_target_app: none"));
    let runner = world.runner();
    let lines = ["type \"x\"".to_owned(), "press return".into()];
    let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    assert_eq!(
        (log.len(), log[0].to_string().as_str()),
        (1, "type \"x\" (error: no_target_app: none)")
    );
    assert_eq!(runner.halt.stopped(), None);
    assert!(
        runner
            .story
            .take_news()
            .last()
            .unwrap()
            .contains("Write open \"App name\"")
    );

    // One that may have done something, or that nothing helps against, stops
    // the run.
    for why in ["target_changed: it left the front while typing", "no_target_app"] {
        let world = World::new(settings());
        world.hands.fails.borrow_mut().push_back(Some(why));
        let runner = world.runner();
        LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert!(runner.halt.stopped().is_some(), "{why}");
    }
}

/// A menu that closed, a list that moved: nothing was pressed, and the model
/// sees what there is now.
#[tokio::test(start_paused = true)]
async fn an_element_that_is_gone_ends_the_turn_and_not_the_task() {
    for mode in [Mode::Drive, Mode::Background] {
        let world = in_mode(mode);
        form(&world);
        world.hands.fails.borrow_mut().push_back(Some("stale_target"));
        let runner = world.runner();
        // The turn before did the same.
        let same = Command {
            written: "press #2".into(),
            ..line("press return")
        };
        runner.repeats.borrow_mut().refuse(&same);
        runner.repeats.borrow_mut().end_turn(true);
        let lines = ["press #2".to_owned(), "press return".into()];
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert_eq!(log.len(), 1, "the rest was written for another screen");
        assert_eq!(runner.halt.stopped(), None);
        let turn = runner.repeats.borrow_mut().end_turn(false);
        assert_eq!(turn, Repeat::No, "what did not run is no repeat");
    }
}

/// Return began a new line there. The model must not say that it is sent, and
/// may press what sends it.
#[tokio::test(start_paused = true)]
async fn a_text_that_stays_in_its_field_was_not_sent() {
    let world = World::new(settings());
    world.user.asked_for.replace(AskedFor::in_words("tell Ana I'm late"));
    world.hands.there.replace(Some(element("AXTextArea", "Message").into()));
    let ends = [None, None, Some("still_there")];
    world.hands.fails.borrow_mut().extend(ends);
    let runner = world.runner();
    let act = |lines: &[&str]| {
        let lines: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        let runner = runner.clone();
        async move { runner.act(&lines).await.unwrap() }
    };
    LocalSet::new()
        .run_until(async {
            let log = act(&["click 10 55", "type \"I'm late\"", "press return", "say \"Sent.\""]).await;
            assert_eq!(world.hands.ran().last().unwrap(), "press return", "and it says nothing");
            assert!(
                log[2]
                    .to_string()
                    .contains("(error: still_there: the text is still in its field")
            );
            assert!(runner.story.take_news()[0].contains("do not say that it was sent"));
            assert_eq!(runner.halt.stopped(), None);
            world.hands.there.replace(Some(element("AXButton", "Send").into()));
            assert!(runner.halt.new_turn(), "it was written as if it had gone");
            act(&["click 90 55", "say \"Sent.\""]).await;
        })
        .await;
    assert_eq!(*world.hands.sent.borrow(), ["press return", "click 90 55"]);
    assert_eq!(world.hands.ran().last().unwrap(), "say \"Sent.\"");
    assert!(world.user.asked.borrow().is_empty());
}

/// Its app lets no other line into its windows.
#[tokio::test(start_paused = true)]
async fn a_line_in_a_window_of_dardo_says_that_it_was_checked_for_it() {
    let own = |role, name| Element {
        app: itself::BUNDLE.into(),
        ..element(role, name)
    };
    for (there, is_own, asks) in [
        (element("AXTextField", "Search"), false, false),
        (own("AXTextField", "Search"), true, false),
        (own("AXCheckBox", "Live"), true, true),
    ] {
        let world = World::new(settings());
        world.hands.there.replace(Some(there.into()));
        let runner = world.runner();
        let click = ["click 10 55".to_owned()];
        LocalSet::new().run_until(runner.act(&click)).await.unwrap();
        assert_eq!(world.hands.ran(), click);
        assert_eq!(!world.hands.own.borrow().is_empty(), is_own);
        assert_eq!(!world.user.asked.borrow().is_empty(), asks);
    }
}

/// A line is checked while the ones before it still run. A page could have the agent
/// scroll a check of Dardo under the click.
#[tokio::test(start_paused = true)]
async fn in_a_window_of_dardo_counts_what_is_there_in_its_turn() {
    let own = |role, name| {
        Arc::new(Element {
            app: itself::BUNDLE.into(),
            ..element(role, name)
        })
    };
    let (field, check) = (own("AXTextField", "Search"), own("AXCheckBox", "Ask me first"));
    for text in ["click 10 55", "press space", "drag 10 55 20 55"] {
        for (before, after, asks) in [(&field, &check, true), (&check, &field, false)] {
            let world = World::new(settings());
            let shows = |what: &Arc<Element>| {
                world.hands.there.replace(Some(what.clone()));
                world.hands.keys.replace(Some(what.clone()));
            };
            let (runner, frame) = (world.runner(), world.ring.newest().unwrap());
            let lines = ["scroll 10 55 0 100", text];
            let work = async {
                shows(before);
                let steps = lines.map(|text| runner.plan(line(text), &frame, Marks::at(0.0, 0.0)));
                shows(after);
                for step in steps {
                    runner.run(step, &frame).await;
                }
            };
            LocalSet::new().run_until(work).await;
            assert_eq!(world.hands.ran(), lines);
            assert_eq!(!world.user.asked.borrow().is_empty(), asks, "{text}");
            assert_eq!(*world.hands.own.borrow(), [text]);
        }
    }
}

/// The app closed nothing, or asks something before it does; or another tab has
/// moved. The model must not say that it is done, and what was to follow does not
/// run.
#[tokio::test(start_paused = true)]
async fn what_the_app_did_not_do_is_not_done() {
    for (line, code, told) in [
        ("press cmd+w", "not_closed", "do not say that it is closed"),
        ("press cmd+w", "asks_first", "the app asks something first"),
        ("drag 100 10 700 10", "not_moved", "do not say that it was moved"),
    ] {
        let world = World::new(settings());
        world.hands.fails.borrow_mut().push_back(Some(code));
        let runner = world.runner();
        let lines = [line, "press cmd+w", "say \"Done.\""].map(String::from);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        assert_eq!(world.hands.ran(), [line]);
        assert!(log[0].to_string().contains(&format!("(error: {code}: ")), "{}", log[0]);
        assert!(runner.story.take_news()[0].contains(told));
        assert_eq!(runner.halt.stopped(), None, "it looks again");
    }
}

/// A download that waits for a box to be ticked. The model must not say that it
/// has it, and nothing that was to follow runs.
#[tokio::test(start_paused = true)]
async fn a_click_on_what_is_greyed_out_did_nothing() {
    let button = |is_disabled| {
        let button = element("AXButton", "Download");
        Some(Arc::new(Element { is_disabled, ..button }))
    };
    // The box was ticked by the line before: a page takes a moment to show that.
    for (enabled_after, works) in [(None, false), (Some(100), true)] {
        let world = World::new(settings());
        world.hands.there.replace(button(true));
        let page = async {
            if let Some(ms) = enabled_after {
                sleep(LINE_TAKES + Duration::from_millis(ms)).await;
                world.hands.there.replace(button(false));
            }
        };
        let lines = ["click 10 55", "say \"Downloaded.\""];
        let (log, ()) = tokio::join!(on(&world, &lines), page);
        assert_eq!(world.hands.ran(), lines[..if works { 2 } else { 1 }]);
        assert_eq!(log[0] == "click 10 55 on \"Download\" (ok)", works, "{log:?}");
        let grey = "click 10 55 (error: element_disabled: \"Download\" is greyed out, so do not say that it worked.";
        assert_eq!(log[0].starts_with(grey), !works, "{log:?}");
    }
}

/// The user says "send it" of a text that waits in Claude Code, or it has not
/// reacted to the answer before. The model must not say that it did.
#[tokio::test(start_paused = true)]
async fn what_no_key_can_hurry_was_not_sent() {
    for (code, unread) in [("compacting", Unread::Compacting), ("asking", Unread::Asking)] {
        let world = World::new(settings());
        world.hands.fails.borrow_mut().push_back(Some(code));
        let runner = world.runner();
        let lines = ["press ctrl+x", "press ctrl+s", "done \"Sent.\""].map(str::to_owned);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        let [first] = &log[..] else { panic!("{log:?}") };
        let told = first.to_string();
        assert!(told.contains(&format!("(error: {code}: Claude Code ")), "{told}");
        assert!(runner.story.take_news()[0].contains(why_unread(unread)));
        assert_eq!((runner.halt.stopped(), runner.story.said().len()), (None, 0));
    }
}

#[tokio::test(start_paused = true)]
async fn a_drawing_that_fails_does_not_end_anything() {
    let world = World::new(Settings {
        draw: true,
        ..settings()
    });
    world.hands.fails.borrow_mut().push_back(Some("drawing paused"));
    let log = on(&world, &["circle 10 10 5", "click 1 1"]).await;
    assert_eq!(log, ["circle 10 10 5 (error: drawing paused)", "click 1 1 (ok)"]);
}

#[tokio::test(start_paused = true)]
async fn a_field_that_refuses_focus_is_judged_again() {
    let world = World::new(settings());
    form(&world);
    world.hands.fails.borrow_mut().push_back(Some("ax_focus_failed"));
    let log = on(&world, &["type #1 \"hello\""]).await;
    assert_eq!(
        *world.hands.calls.borrow(),
        ["try type #1 \"hello\"", "run type #1 \"hello\""]
    );
    assert_eq!(log, ["type #1 \"hello\" on \"Subject\" (ok)"]);
}

/// By the end of the count its place may look different: next to a video, or under
/// the pointer. That it did for the line before is no reason to press another thing.
#[tokio::test(start_paused = true)]
async fn what_they_let_go_runs_where_the_same_thing_is_there_still() {
    let cases = [
        ("click 420 320", Some("Send"), r#"on "Send" (ok)"#),
        ("click 420 320", Some("Delete"), "(error: stale_target)"),
        ("click 420 320", None, "(error: stale_target)"),
        // Of its two ends one may be another by now.
        ("drag 420 320 600 500", Some("Send"), "(error: stale_target)"),
    ];
    for ((line, then, ended), is_second) in cases.into_iter().flat_map(|case| [(case, false), (case, true)]) {
        let world = World {
            asks: Asks::Announces,
            ..World::new(settings())
        };
        world.hands.reacts.set(false);
        world.hands.there.replace(Some(element("AXButton", "Send").into()));
        world.user.thinks.set(Duration::from_secs(3));
        world.ring.push(screen(2, 0.0, None));
        let changes = async {
            sleep(Duration::from_secs(1)).await;
            world
                .ring
                .push(screen(3, 1.0, Area::within(400, 300, 40, 40, 1000, 800)));
            world
                .hands
                .there
                .replace(then.map(|name| element("AXButton", name).into()));
        };
        let runner = world.runner();
        runner.looked_different.set(is_second);
        let lines = [line.to_owned()];
        let (log, ()) = LocalSet::new()
            .run_until(futures_util::future::join(runner.act(&lines), changes))
            .await;
        assert_eq!(log.unwrap()[0].to_string(), format!("{line} {ended}"));
        assert_eq!(world.user.asked.borrow().len(), 1);
    }
}

/// They think for an hour, and something else may be there by then.
#[tokio::test(start_paused = true)]
async fn what_they_pay_with_is_looked_at_again_before_it_is_pressed() {
    let (first, second) = ("Pay 41,20 €? Say “yes, pay”", "Pay 43,20 €? Say “yes, pay”");
    for line in ["click 10 10", "press return"] {
        for (by_then, ends, asked) in [
            ("Pagar 41,20 €", "(ok)", &[first][..]),
            ("Pagar 41,20 € (0:12)", "(ok)", &[first]),
            ("Pagar 43,20 €", "(ok)", &[first, second]),
            ("Cancelar", "(error: stale_target)", &[first]),
            // Nothing is there any more.
            ("", "(error: stale_target)", &[first]),
        ] {
            let world = World::new(settings());
            let shows = |title: &str| {
                let there = (!title.is_empty()).then(|| Arc::new(element("AXButton", title)));
                world.hands.there.replace(there.clone());
                world.hands.keys.replace(there);
            };
            shows("Pagar 41,20 €");
            world.user.thinks.set(Duration::from_secs(3600));
            let changes = async {
                sleep(Duration::from_secs(1800)).await;
                shows(by_then);
            };
            let (log, ()) = join(on(&world, &[line]), changes).await;
            assert!(log[0].ends_with(ends), "{by_then}: {log:?}");
            assert_eq!(*world.user.asked.borrow(), asked, "{line}: {by_then}");
            assert_eq!(world.hands.ran().len(), usize::from(ends == "(ok)"), "{by_then}");
        }
    }
}

/// "Confirm" has a number in a list, and its app knows it by its name and its place. How
/// much it sends stands in the dialog around it.
#[tokio::test(start_paused = true)]
async fn the_dialog_around_a_number_is_looked_at_again_before_it_pays() {
    let asks = |dialog: &str| {
        let button = element("AXButton", "Confirm");
        Arc::new(Element {
            dialog: dialog.into(),
            ..button
        })
    };
    let to_ana = "Send $20 to Ana?";
    let (first, second) = ("Pay $20 to “Ana”? Say “yes, pay”", "Pay $30 to “Ana”? Say “yes, pay”");
    for (by_then, ends, asked) in [
        (Some(to_ana), "(ok)", &[first][..]),
        (Some("Send $30 to Ana?"), "(ok)", &[first, second]),
        (Some("Send $20 to Bob?"), "(error: stale_target)", &[first]),
        (None, "(error: stale_target)", &[first]),
    ] {
        let world = World::new(settings());
        let confirm = AxElement {
            n: Some(5),
            role: "AXButton".into(),
            title: Some("Confirm".into()),
            dialog: Some(to_ana.into()),
            w: 80,
            h: 20,
            ..AxElement::default()
        };
        let table = AxElements {
            table: "t".into(),
            frame_seq: 1,
            frame: [1000, 800],
            elements: Some(vec![confirm]),
            truncated: None,
            unchanged: None,
        };
        world.elements.receive(table).unwrap();
        world.hands.there.replace(Some(asks(to_ana)));
        world.user.thinks.set(Duration::from_secs(3600));
        let changes = async {
            sleep(Duration::from_secs(1800)).await;
            world.hands.there.replace(by_then.map(asks));
        };
        let (log, ()) = join(on(&world, &["press #5"]), changes).await;
        assert!(log[0].ends_with(ends), "{by_then:?}: {log:?}");
        assert_eq!(*world.user.asked.borrow(), asked, "{by_then:?}");
        assert_eq!(world.hands.ran().len(), usize::from(ends == "(ok)"), "{by_then:?}");
    }
}

/// On a PC the question takes the keys away, and not every app gives them back to the
/// field that had them. The text would go nowhere, or into another one.
#[tokio::test(start_paused = true)]
async fn what_they_let_go_is_typed_only_where_the_keys_were() {
    let (windows, linux, mac) = (Platform::Windows, Platform::Linux, Platform::Macos);
    let at = |role: &str, name: &str, y, h| {
        let area = dardo_lines::Area { x: 10, y, w: 300, h };
        Some(Arc::new(Element {
            area,
            ..element(role, name)
        }))
    };
    let (message, nowhere) = (at("field", "Message", 700, 40), at("field", "", 0, 0));
    for (platform, had, has, runs) in [
        (windows, &message, &message, true),
        // It is higher with a text in it, and no longer says what to write there.
        (windows, &message, &at("field", "", 660, 80), true),
        // Something came above it.
        (windows, &message, &at("field", "Message", 750, 40), true),
        // Its app says neither its name nor where it is.
        (linux, &nowhere, &nowhere, true),
        // It had not looked into its page yet.
        (windows, &at("document", "Chat", 0, 800), &message, true),
        // They clicked another one.
        (windows, &message, &at("field", "Search", 100, 40), false),
        // Its window keeps them for itself.
        (windows, &message, &at("window", "Chat", 0, 800), false),
        (linux, &message, &None, false),
        // There the question takes them from nobody.
        (mac, &message, &at("field", "Search", 100, 40), true),
    ] {
        let world = World {
            asks: Asks::Announces,
            ..World::new(Settings { platform, ..settings() })
        };
        world.hands.keys.replace(had.clone());
        world.user.thinks.set(Duration::from_secs(3));
        let moves = async {
            sleep(Duration::from_secs(1)).await;
            world.hands.keys.replace(has.clone());
        };
        let runner = world.runner();
        let lines = ["type \"One\\nTwo\"".to_owned()];
        let (log, ()) = LocalSet::new()
            .run_until(futures_util::future::join(runner.act(&lines), moves))
            .await;
        let told = log.unwrap()[0].to_string();
        assert_eq!(world.user.asked.borrow().len(), 1);
        assert_eq!(world.hands.ran().len(), usize::from(runs), "{had:?} {has:?}");
        assert_eq!(
            told.contains("(error: stale_target: what had the keys lost them"),
            !runs,
            "{told}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_line_for_a_screen_that_is_gone_does_not_run() {
    let world = World::new(settings());
    world.hands.reacts.set(false);
    // Nobody let it go for that place.
    world.hands.there.replace(Some(element("AXButton", "Open").into()));
    world.ring.push(screen(2, 0.0, None));
    let runner = world.runner();
    let lines = ["wait 5".to_owned(), "click 420 320".into(), "press return".into()];
    let changes = async {
        sleep(Duration::from_millis(2)).await;
        world
            .ring
            .push(screen(3, 1.0, Area::within(400, 300, 40, 40, 1000, 800)));
        tokio::time::advance(Duration::from_secs(2)).await;
    };
    let (log, ()) = LocalSet::new()
        .run_until(futures_util::future::join(runner.act(&lines), changes))
        .await;
    assert_eq!(log.unwrap()[1].to_string(), "click 420 320 (error: stale_target)");
    assert_eq!(
        (world.hands.ran(), runner.halt.stopped()),
        (vec!["wait 5".to_owned()], None)
    );
}

#[tokio::test(start_paused = true)]
async fn nothing_acts_on_a_screen_from_before_a_hold() {
    let mut world = World::new(Settings {
        draw: true,
        ..settings()
    });
    world.hold.report(Some("a password field".into()));
    let log = on(&world, &["click 10 10", "type \"x\""]).await;
    assert!(log.len() == 1 && log[0].contains("a password field"), "{log:?}");
    assert!(world.hands.ran().is_empty());
    // Escape and another app get them out of there, and an answer says why.
    let ways_out = [
        "press escape",
        "open \"Terminal\"",
        "tab \"notes\"",
        "answer \"Close it\"",
    ];
    let log = on(&world, &ways_out).await;
    assert_eq!(world.hands.ran(), ways_out, "{log:?}");
    // And so does what is about nothing on it.
    world.settings.blind = true;
    on(&world, &["type \"x\""]).await;
    assert_eq!(world.hands.ran()[ways_out.len()..], ["type \"x\""]);
}

/// macOS let the app see the screen, and no picture of it ever came. "Open Notes"
/// failed there like everything else.
#[tokio::test(start_paused = true)]
async fn what_is_about_nothing_on_the_screen_needs_no_frame_at_all() {
    let unseen = |blind| World {
        ring: Rc::new(FrameRing::new(8)),
        ..World::new(Settings { blind, ..settings() })
    };
    let (world, start) = (unseen(true), Instant::now());
    let log = on(&world, &["open \"Notes\"", "type \"hello\""]).await;
    assert_eq!(log, ["open \"Notes\" (ok)", "type \"hello\" (ok)"]);
    assert_eq!(start.elapsed(), LINE_TAKES * 2);
    // A place is one in a picture, and what a model wrote is for what it saw.
    for (blind, line, why) in [
        (
            true,
            "click 10 10",
            "bad line \"click 10 10\": point 10,10 outside screenshot",
        ),
        (false, "open \"Notes\"", "need a frame"),
    ] {
        let lines = [line.to_owned()];
        let refused = LocalSet::new().run_until(unseen(blind).runner().act(&lines)).await;
        assert_eq!(refused.unwrap_err(), why);
    }
}

#[tokio::test(start_paused = true)]
async fn the_mouse_is_let_go_where_it_went_down() {
    let world = World::new(settings());
    let path = ["move 10 10", "hold mouse", "move 500 500"];
    on(&world, &path).await;
    assert_eq!(
        world.hands.ran(),
        [
            "move 10 10",
            "hold mouse",
            "move 500 500",
            "move 10 10",
            "release mouse"
        ]
    );
    let world = World::new(settings());
    on(&world, &["move 10 10", "hold mouse", "move 500 500", "release mouse"]).await;
    assert_eq!(world.hands.ran().len(), 4);
    let world = World::new(settings());
    let both = ["move 1 1", "hold mouse right", "move 2 2", "hold mouse"];
    on(&world, &both).await;
    assert_eq!(
        world.hands.ran()[4..],
        ["move 2 2", "release mouse", "move 1 1", "release mouse right"]
    );
}

#[tokio::test(start_paused = true)]
async fn the_mouse_never_goes_down_at_an_unknown_place() {
    let world = World::new(settings());
    let log = on(&world, &["hold mouse", "move 5 5"]).await;
    assert_eq!(log, ["hold mouse (refused: hold mouse needs a move or click first)"]);
    assert!(world.hands.calls.borrow().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_long_reply_goes_on_the_card_too() {
    let world = World::new(Settings {
        draw: true,
        ..settings()
    });
    let long = |verb: &str| format!("{verb} \"{}\"", "word ".repeat(30));
    let runner = world.runner();
    let lines = [long("note"), long("say")];
    LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    let ran = world.hands.ran();
    let cards: Vec<_> = ran.iter().filter(|line| line.starts_with("answer")).collect();
    assert!(
        cards.len() == 1 && cards[0].starts_with("answer \"word word"),
        "{ran:?}"
    );
    assert_eq!(runner.story.said().len(), 1);
    assert!(runner.turned().asks(), "no model wrote the card");
}

/// Its card would end the run if it had to wait, and nobody wrote that.
#[tokio::test(start_paused = true)]
async fn what_comes_behind_a_long_reply_runs_while_they_talk_too() {
    let world = World::new(Settings {
        draw: true,
        ..settings()
    });
    world.user.still_talks.set(true);
    let long = format!("say \"{}\"", "word ".repeat(30));
    let log = on(&world, &[&*long, "open \"Notes\""]).await;
    assert!(log.iter().all(|line| line.contains("(ok")), "{log:?}");
    let ran = world.hands.ran();
    assert!(ran.iter().any(|line| line.starts_with("answer")), "{ran:?}");
    assert!(ran.iter().any(|line| line == "open \"Notes\""), "{ran:?}");
}

#[tokio::test(start_paused = true)]
async fn pointing_at_an_element_uses_its_place() {
    let world = World::new(settings());
    form(&world);
    let log = on(&world, &["point 10 55", "point 700 700"]).await;
    assert_eq!(world.hands.ran(), ["point #2", "point 700 700"]);
    assert_eq!(log[0], "point 10 55 (ok)");
}

#[tokio::test(start_paused = true)]
async fn lines_about_the_run_itself_take_effect() {
    let world = World::new(settings());
    world.tasks.add("open Notes", true);
    let runner = world.runner();
    let lines = [
        "note \"blue\"",
        "task add \"next\"",
        "task done 9",
        "open \"Notes\"",
        "inspect 10 10 100 100",
    ];
    let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    world.ring.push(screen(2, 0.0, None));
    LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    assert_eq!(world.tasks.notes(1), ["blue"]);
    assert_eq!(
        runner.story.take_news(),
        ["task #2 added (queued)", "task #9 not found"]
    );
    assert_eq!(
        (runner.opened().as_deref(), runner.zooms.borrow().len()),
        (Some("Notes"), 1)
    );
}

/// Only the app knows whose tab that is.
#[tokio::test(start_paused = true)]
async fn after_a_tab_nobody_looks_for_the_app_that_was_opened_before() {
    let runner = World::new(settings()).runner();
    let lines = ["open \"Notes\"", "tab \"Audio\""].map(String::from);
    LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    assert_eq!(runner.opened(), None);
}

#[tokio::test(start_paused = true)]
async fn a_stop_ends_the_question_the_user_was_asked() {
    let world = World::new(settings());
    let runner = world.runner();
    world.decider.delay.set(Duration::from_secs(3));
    let lines = ["click 10 10".to_owned()];
    let stop = async {
        sleep(Duration::from_millis(50)).await;
        runner.stop("you said stop");
        std::future::pending::<()>().await
    };
    let log = LocalSet::new()
        .run_until(unless(stop, runner.act(&lines)))
        .await
        .unwrap()
        .unwrap();
    assert!(log.is_empty());
    assert_eq!(*world.hands.calls.borrow(), ["withdraw click 10 10"]);
}

/// They still talk. Whoever wrote the line reads that it waits, and nothing else comes of it: no
/// question, no advice, nothing in the way, and it is no repeat when it is written again.
#[tokio::test(start_paused = true)]
async fn what_cannot_be_taken_back_waits_until_they_have_finished() {
    for line in ["press return", "press cmd+w", "click 40 40"] {
        let world = World::new(settings());
        world.user.still_talks.set(true);
        let runner = world.runner();
        let lines = ["open \"Notes\"", line, "say \"Done.\""].map(str::to_owned);
        let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
        let [opens, waits] = &log[..] else { panic!("{log:?}") };
        assert_eq!(opens.to_string(), "open \"Notes\" (ok)");
        assert_eq!(
            waits.to_string(),
            format!("{line} (not run: it waits until they have finished)")
        );
        let How::Denied(code) = &waits.how else {
            panic!("{waits:?}")
        };
        assert_eq!(NotDone::of(code), Some(NotDone::OnlyAfterTheEnd), "{code}");
        assert!(line != "press return" || code == "only_after_the_end: sends", "{code}");
        assert_eq!(
            *world.hands.calls.borrow(),
            ["run open \"Notes\"".to_owned(), format!("withdraw {line}")]
        );
        assert_eq!(*world.user.decided.borrow(), [Action::Allow], "nobody heard of {line}");
        assert!(world.user.asked.borrow().is_empty());
        assert!(runner.story.take_news().is_empty());
        assert_eq!(runner.turned().came(false), Some(Came::Through));
        assert_eq!(runner.repeats.borrow().did().as_deref(), Some("open \"Notes\""));
        assert!(runner.halt.stopped().is_some());

        world.user.still_talks.set(false);
        assert_eq!(on(&world, &[line]).await, [format!("{line} (ok)")]);
    }
}

#[tokio::test(start_paused = true)]
async fn where_the_app_puts_nothing_back_nothing_opens_before_their_end() {
    let world = World::new(settings());
    world.user.still_talks.set(true);
    world.user.takes_nothing_back.set(true);
    let log = on(&world, &["say \"One moment.\"", "open \"Notes\""]).await;
    assert_eq!(
        log,
        [
            "say \"One moment.\" (ok)",
            "open \"Notes\" (not run: it waits until they have finished)"
        ]
    );
}

/// The list knows an empty note. By the turn of the line something else may be in its place, or
/// words in it, or nobody can say.
#[tokio::test(start_paused = true)]
async fn while_they_talk_counts_what_is_there_in_the_turn_of_a_line() {
    let in_notes = |role: &str, title: &str, value: &str| {
        Arc::new(Element {
            app: "com.apple.Notes".into(),
            value: value.into(),
            ..element(role, title)
        })
    };
    let (empty, written) = (
        in_notes("AXTextArea", "Note", ""),
        in_notes("AXTextArea", "Note", "bread"),
    );
    let delete = in_notes("AXButton", "Delete", "");
    for (text, by_now, goes) in [
        ("type #1 \"milk\"", Some(&empty), true),
        ("type #1 \"milk\"", Some(&written), false),
        ("type #1 \"milk\"", Some(&delete), false),
        ("type #1 \"milk\"", None, false),
        ("type \"milk\"", Some(&empty), true),
        ("type \"milk\"", Some(&written), false),
        ("type \"milk\"", None, false),
        // Of a field that only gets the keys the list is enough, unless something else is there.
        ("press #1", Some(&empty), true),
        ("press #1", None, true),
        ("press #1", Some(&delete), false),
    ] {
        let world = World::new(settings());
        world.user.still_talks.set(true);
        let shows = |what: Option<&Arc<Element>>| {
            world.hands.there.replace(what.cloned());
            world.hands.keys.replace(what.cloned());
        };
        let (runner, frame) = (world.runner(), world.ring.newest().unwrap());
        let work = async {
            shows(Some(&empty));
            let step = runner.plan(line_on(text, &empty), &frame, Marks::at(0.0, 0.0));
            shows(by_now);
            runner.run(step, &frame).await;
        };
        LocalSet::new().run_until(work).await;
        assert_eq!(!world.hands.ran().is_empty(), goes, "{text}: {by_now:?}");
    }
}

/// The app reads what is there before it changes it, and this time it could not.
#[tokio::test(start_paused = true)]
async fn what_the_app_could_not_put_back_waits_too() {
    let world = World::new(settings());
    world.user.still_talks.set(true);
    let code = "only_after_the_end: unknown";
    world.hands.fails.borrow_mut().push_back(Some(code));
    let runner = world.runner();
    let lines = ["open \"Notes\"", "say \"Open.\""].map(str::to_owned);
    let log = LocalSet::new().run_until(runner.act(&lines)).await.unwrap();
    let [waits] = &log[..] else { panic!("{log:?}") };
    assert_eq!(waits.how, How::Denied(code.into()));
    assert!(runner.story.take_news().is_empty());
    assert_eq!(runner.repeats.borrow().did(), None);
    assert!(runner.halt.stopped().is_some());
    world.user.still_talks.set(false);
    assert_eq!(on(&world, &["open \"Notes\""]).await, ["open \"Notes\" (ok)"]);
}

/// They had finished when it went out without a judgment. The field took no keys, so the gate has to
/// judge it after all, and by then they talk again.
#[tokio::test(start_paused = true)]
async fn a_line_that_is_judged_again_waits_when_they_talk_again() {
    let world = World::new(settings());
    form(&world);
    world.hands.fails.borrow_mut().push_back(Some("ax_focus_failed"));
    let runner = world.runner();
    let lines = ["type #1 \"hello\"".to_owned()];
    let they_go_on = async {
        sleep(LINE_TAKES / 2).await;
        world.user.still_talks.set(true);
    };
    let (log, ()) = LocalSet::new().run_until(join(runner.act(&lines), they_go_on)).await;
    let waits = "type #1 \"hello\" (not run: it waits until they have finished)";
    assert_eq!(log.unwrap()[0].to_string(), waits);
    assert_eq!(*world.hands.calls.borrow(), ["try type #1 \"hello\""]);
    assert_eq!(runner.repeats.borrow().did(), None);
}

/// They said yes to the first price, and that one is gone.
#[tokio::test(start_paused = true)]
async fn nobody_is_asked_about_another_price_while_they_talk() {
    let world = World::new(settings());
    let costs = |sum: &str| {
        let button = element("AXButton", &format!("Pagar {sum} €"));
        world.hands.there.replace(Some(button.into()));
    };
    costs("41,20");
    world.user.thinks.set(Duration::from_secs(60));
    let they_go_on = async {
        sleep(Duration::from_secs(30)).await;
        costs("43,20");
        world.user.still_talks.set(true);
    };
    let (log, ()) = join(on(&world, &["click 10 10"]), they_go_on).await;
    assert_eq!(log, ["click 10 10 (not run: it waits until they have finished)"]);
    assert_eq!(*world.hands.calls.borrow(), ["withdraw click 10 10"]);
    assert_eq!(*world.user.asked.borrow(), ["Pay 41,20 €? Say “yes, pay”"]);
}

/// They had finished when it went down.
#[tokio::test(start_paused = true)]
async fn a_button_comes_up_where_it_went_down_when_they_talk_again() {
    let world = World::new(settings());
    let runner = world.runner();
    let lines = ["move 10 10", "hold mouse", "click 40 40", "say \"Done.\""].map(str::to_owned);
    let they_go_on = async {
        // While the button goes down.
        sleep(LINE_TAKES * 3 / 2).await;
        world.user.still_talks.set(true);
    };
    let (log, ()) = LocalSet::new().run_until(join(runner.act(&lines), they_go_on)).await;
    assert_eq!(
        world.hands.ran(),
        ["move 10 10", "hold mouse", "move 10 10", "release mouse"]
    );
    let waits = "click 40 40 (not run: it waits until they have finished)";
    assert_eq!(log.unwrap()[2].to_string(), waits);
    assert!(runner.halt.stopped().is_some());
}

/// Whether a line reached the app, and what the gate said of it before it asked.
async fn reaches_the_app(text: &str, listed: &Element, still_talks: bool) -> (bool, Vec<Action>) {
    let world = World::new(Settings {
        draw: true,
        ..settings()
    });
    world.user.still_talks.set(still_talks);
    let (runner, frame) = (world.runner(), world.ring.newest().unwrap());
    let work = async {
        let step = runner.plan(line_on(text, listed), &frame, Marks::at(0.0, 0.0));
        runner.run(step, &frame).await;
    };
    LocalSet::new().run_until(work).await;
    let calls = world.hands.calls.take();
    let reaches = calls.iter().any(|call| !call.starts_with("withdraw "));
    (reaches, world.user.decided.take())
}

/// Every kind of line, with ten kinds of things in the list, and nobody can say what is there now.
#[tokio::test(start_paused = true)]
async fn before_their_end_nothing_gets_past_the_gate_and_the_rule() {
    #[rustfmt::skip]
    const ROLES: &[&str] = &[
        "AXButton", "AXCheckBox", "AXLink", "AXMenuItem", "AXPopUpButton", "AXRow", "AXSecureTextField", "AXTextArea",
        "AXTextField", "AXWebArea",
    ];
    #[rustfmt::skip]
    const LINES: &[&str] = &[
        "move 40 40", "click 40 40", "rightclick 40 40", "click 40 40 x3", "double 40 40", "drag 40 40 90 90",
        "scroll 40 40 down", "type \"milk\"", "type \"milk\\n\"", "type \"sudo ls\"", "press return", "press space",
        "press tab", "press escape", "press delete", "press left", "press a", "press cmd+w", "press cmd+a",
        "press cmd+v", "press cmd+return", "press cmd+2", "press volumeup", "hold cmd", "hold mouse", "release cmd",
        "release mouse", "release all", "press #1", "focus #1", "type #1 \"milk\"", "type #1 \"milk\\n\"",
        "open \"Notes\"", "open \"https://example.org/order\"", "open \"https://example.org\" to read",
        "open \"~/notes/plan.pdf\"", "tab \"Timetable\"", "tab 3", "choose \"File > Save\"", "cancel", "cancel any",
        "copy 40 40 90 90", "wait 100", "inspect 40 40 90 90", "say \"One moment.\"", "note \"milk\"",
        "task add \"next\"", "point 40 40", "point #1", "circle 40 40 5", "erase @here", "clear", "report",
    ];
    let mut went = BTreeSet::new();
    for role in ROLES {
        let listed = Arc::new(Element {
            app: "com.apple.Notes".into(),
            ..element(role, "Note")
        });
        for &text in LINES {
            let cmd = line_on(text, &listed);
            // A text wants to know what is there now, and only the list says anything.
            let known = cmd.target().filter(|_| cmd.typed().is_none()).map(|_| listed.clone());
            let seen = Seen {
                on: known.as_slice(),
                app: None,
                held: &Held::default(),
                before: &[],
            };
            let may = matches!(of_line(&cmd, &seen), Early::Yes(_));
            let (_, as_ever) = reaches_the_app(text, &listed, false).await;
            let (reaches, _) = reaches_the_app(text, &listed, true).await;
            assert!(!reaches || may && as_ever == [Action::Allow], "{text} on {role}");
            went.extend(reaches.then_some(text));
        }
    }
    let harmless = [
        "open \"Notes\"",
        "press #1",
        "say \"One moment.\"",
        "tab \"Timetable\"",
        "wait 100",
    ];
    assert!(harmless.iter().all(|text| went.contains(text)), "{went:?}");
}
