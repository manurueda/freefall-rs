//! What was written in a field is there again.

use std::slice;

use dardo_undo::{Computer, Look, Stays, edit};

use super::*;
use crate::runner::undo::{OnMac, One, Same, State};

pub(super) fn on_mac<'a>(runner: &'a mut Runner, ticket: &'a Ticket) -> OnMac<'a> {
    OnMac {
        runner,
        ticket,
        mode: Mode::Drive,
        only_looks: false,
    }
}

pub(super) fn look(world: &mut World, one: &One) -> Look<State> {
    let ticket = world.brake.ticket();
    on_mac(&mut world.runner, &ticket).look(one)
}

pub(super) fn put(world: &mut World, one: &One, before: &Look<State>) -> Result<(), Stays> {
    let ticket = world.brake.ticket();
    on_mac(&mut world.runner, &ticket).put(one, before)
}

pub(super) fn process(world: &World, pid: i32) -> Process {
    world.desk.process(pid).expect("it runs")
}

fn field_with_the_keys(world: &mut World, pid: i32) -> Option<One> {
    let (app, ticket) = (process(world, pid), world.brake.ticket());
    on_mac(&mut world.runner, &ticket).field_of_the_keys(app)
}

fn text_in(world: &World, field: &Arc<FakeElement>) -> One {
    One::Text {
        app: process(world, NOTES),
        field: Same(field.clone()),
        window: None,
    }
}

fn holds(field: &Arc<FakeElement>, text: &str) {
    let _ = field.clone().holding(text);
}

fn value(field: &Arc<FakeElement>) -> String {
    (field.clone() as Handle).value().unwrap()
}

/// A field, and how it was before a line that has left this text in it.
fn changed(world: &mut World, field: &Arc<FakeElement>, now: &str) -> (One, Look<State>) {
    let one = text_in(world, field);
    let before = look(world, &one);
    holds(field, now);
    assert!(look(world, &one) != before, "{now:?} is another text");
    (one, before)
}

/// The part that has to change, as it is selected.
fn selection(now: &str, before: &str) -> String {
    let part = edit(now, before).unwrap();
    format!("AXSelectedTextRange = {} from {}", part.length, part.start)
}

/// The keys that change that part, once it is selected.
fn keys_for(now: &str, before: &str) -> Vec<Input> {
    match edit(now, before).unwrap().words {
        "" => vec![Input::KeyDown("delete"), Input::KeyUp("delete")],
        words => vec![Input::Text(words.into())],
    }
}

/// An editor of a page: what is written in it are elements.
fn rich(holds: &str) -> Arc<FakeElement> {
    long_field().holding(holds).around(&[FakeElement::new("AXStaticText")])
}

/// Notes shows a page with this field in it, which has the keys. The answer is Notes.
fn show_in_a_page(world: &World, field: &Arc<FakeElement>) -> Arc<FakeElement> {
    let page = FakeElement::new("AXWebArea").around(slice::from_ref(field));
    let app = FakeElement::new("AXApplication").of(NOTES).around(&[page]);
    let app = app.with("AXFocusedUIElement", Attribute::Element(field.clone()));
    world.desk.describe(NOTES, app.clone());
    app
}

#[test]
fn only_the_part_that_a_line_changed_goes_back() {
    for (before, now) in [
        ("The train leaves at nine", "The train leaves at ten"),
        ("", "Milk and bread"),
        ("Milk", "Milk and bread 🍞"),
        ("Café 🍎 at the station", "Cafe 🍊 at the station"),
        ("👨\u{200d}👩\u{200d}👧 on Monday", "👨\u{200d}👩 on Monday"),
        ("One\nTwo\nThree", "One\nThree"),
    ] {
        for field in [field(), long_field()] {
            let mut world = world();
            holds(&field, before);
            world.show(slice::from_ref(&field));
            let (one, was) = changed(&mut world, &field, now);
            // They have something else selected by now, which stays.
            let _ = field.clone().with("AXSelectedTextRange", Attribute::Range(0, 2));
            assert_eq!(put(&mut world, &one, &was), Ok(()), "{now:?}");
            assert_eq!(value(&field), before);
            let words = format!("AXSelectedText = {:?}", edit(now, before).unwrap().words);
            assert_eq!(field.done(), [selection(now, before), words], "and nothing else");
            assert!(look(&mut world, &one) == was && world.sent.sent().is_empty());
        }
    }
}

#[test]
fn what_only_an_editor_can_tell_apart_is_the_same_text() {
    let mut world = world();
    let field = field();
    let one = text_in(&world, &field);
    for (text, other, is_same) in [
        ("one\r\ntwo", "one\ntwo", true),
        ("at\u{a0}nine", "at nine", true),
        ("\n", "", true),
        ("\r\n", "", true),
        ("one\n", "one", true),
        ("one\n\n", "one", false),
        ("one ", "One", false),
    ] {
        holds(&field, text);
        let before = look(&mut world, &one);
        holds(&field, other);
        assert_eq!(look(&mut world, &one) == before, is_same, "{text:?} and {other:?}");
    }
}

/// Some say what they are for while they are empty.
#[test]
fn what_an_empty_field_says_is_no_text_in_it() {
    let mut world = world();
    let field = field().with("AXPlaceholderValue", Attribute::Text("Write a note".into()));
    let one = text_in(&world, &field);
    let empty = look(&mut world, &one);
    holds(&field, "Write a note");
    assert!(look(&mut world, &one) == empty);
    let (one, was) = changed(&mut world, &field, "Milk");
    assert_eq!(put(&mut world, &one, &was), Ok(()));
    assert_eq!(value(&field), "", "and nobody writes that in it");
}

#[test]
fn a_text_without_an_end_is_kept_by_nobody() {
    let mut world = world();
    let field = long_field().holding(&"é".repeat(100_000));
    let one = text_in(&world, &field);
    assert!(matches!(look(&mut world, &one), Look::Is(State::Written(_))));
    holds(&field, &"é".repeat(100_001));
    assert!(look(&mut world, &one) == Look::Silent);
}

#[test]
fn the_field_with_the_keys_is_known_with_its_window() {
    let mut world = world();
    let window = FakeElement::new("AXWindow");
    let field = field().with("AXWindow", Attribute::Element(window.clone()));
    world.show(slice::from_ref(&field));
    let found = field_with_the_keys(&mut world, NOTES);
    assert!(found == Some(text_in(&world, &field)));
    let is_its = |around: &Same| around.0.is(&*window);
    assert!(matches!(&found, Some(One::Text { window: Some(around), .. }) if is_its(around)));
}

#[test]
fn a_password_a_card_and_a_code_are_never_read() {
    let mut world = world();
    let plain = text_in(&world, &field());
    let before = look(&mut world, &plain);
    let hidden = [
        field().with("AXSubrole", Attribute::Text("AXSecureTextField".into())),
        field().titled("Password"),
        field().titled("Card number"),
        field().titled("Enter the 6-digit code"),
    ];
    for field in &hidden {
        world.show(slice::from_ref(field));
        assert!(field_with_the_keys(&mut world, NOTES).is_none());
    }
    // Its app has not said yet whether it is one.
    let unsure = ["AXSubrole", "AXTitle", "AXHelp"].map(|name| field().silent_on(name, Unanswered::NoReply));
    for field in hidden.iter().chain(&unsure) {
        let one = text_in(&world, field);
        assert!(look(&mut world, &one) == Look::Silent);
        assert_eq!(put(&mut world, &one, &before), Err(Stays::DidNotWork));
        assert!(!field.was_asked("AXValue") && field.done().is_empty());
    }
}

/// What stands there is the screen of a program.
#[test]
fn a_terminal_has_no_field() {
    const TERMINAL: i32 = 700;
    let mut world = world();
    for (bundle, is_one) in [("com.apple.Terminal", false), ("org.example.editor", true)] {
        world.desk.quit(TERMINAL);
        world.desk.open_app(TERMINAL, "Terminal", bundle);
        let screen = FakeElement::new("AXTextArea").of(TERMINAL).holding("$ ls");
        let app = FakeElement::new("AXApplication").of(TERMINAL);
        let app = app.with("AXFocusedUIElement", Attribute::Element(screen.clone()));
        world.desk.describe(TERMINAL, app);
        assert_eq!(field_with_the_keys(&mut world, TERMINAL).is_some(), is_one, "{bundle}");
        assert!(!screen.was_asked("AXValue"));
    }
}

#[test]
fn a_field_that_is_gone_is_told_from_an_app_that_says_nothing() {
    let mut world = world();
    let milk = field().holding("Milk");
    let (one, was) = changed(&mut world, &milk, "Milk and bread");
    for (name, why) in [
        ("AXRole", Unanswered::NoReply),
        ("AXRole", Unanswered::NotAllowed),
        ("AXValue", Unanswered::NoReply),
    ] {
        let silent = text_in(&world, &field().holding("Milk").silent_on(name, why));
        assert!(look(&mut world, &silent) == Look::Silent, "{name}");
        assert_eq!(put(&mut world, &silent, &was), Err(Stays::DidNotWork), "{name}");
    }
    milk.forget();
    assert!(look(&mut world, &one) == Look::Gone);
    assert_eq!(put(&mut world, &one, &was), Err(Stays::IsGone));
    let silent = text_in(&world, &field().silent_on("AXRole", Unanswered::NoReply));
    world.desk.quit(NOTES);
    assert!(look(&mut world, &silent) == Look::Gone, "its app has ended");
}

/// Not once more by another way: it may show later, and would be there twice.
#[test]
fn what_does_not_show_is_not_written_twice() {
    let mut world = world();
    let deaf = field().holding("Milk").deaf_to(&["AXSelectedText"]);
    world.show(slice::from_ref(&deaf));
    let (one, was) = changed(&mut world, &deaf, "Milk and bread");
    assert_eq!(put(&mut world, &one, &was), Err(Stays::DidNotWork));
    assert_eq!(deaf.done().len(), 2, "the selection and one try");
    // Its app says nothing while it is busy with the text. Whoever asked for it looks.
    let busy = field().holding("Milk").busy_after_a_text();
    let (one, was) = changed(&mut world, &busy, "Milk and bread");
    assert_eq!(put(&mut world, &one, &was), Ok(()));
    assert_eq!(busy.done().len(), 2);
    assert!(look(&mut world, &one) == Look::Silent && world.sent.sent().is_empty());
}

/// In Chrome the words over a selection do nothing, though it says yes.
#[test]
fn a_field_of_one_line_that_takes_no_part_takes_all_of_it() {
    let (before, now) = ("Trains to Rome", "Trains to Rome on Sunday");
    let line = || FakeElement::new("AXTextField").of(NOTES).holding(before);
    let in_chrome = line().taking(&["AXSelectedTextRange", "AXValue"]);
    let in_chrome = in_chrome.deaf_to(&["AXSelectedText"]);
    for (field, is_in_page) in [(line().taking(&["AXValue"]), false), (in_chrome, true)] {
        let mut world = world();
        world.show(slice::from_ref(&field));
        if is_in_page {
            show_in_a_page(&world, &field);
        }
        let (one, was) = changed(&mut world, &field, now);
        assert_eq!(put(&mut world, &one, &was), Ok(()));
        assert_eq!(field.done(), [format!("AXValue = {before:?}")]);
        assert!(look(&mut world, &one) == was && world.sent.sent().is_empty());
    }
}

/// All that is no plain text in it would be lost.
#[test]
fn a_text_of_several_lines_never_goes_back_as_a_whole() {
    let text = || {
        let text = FakeElement::new("AXTextArea").of(NOTES).holding("Milk");
        text.taking(&["AXFocused", "AXSelectedTextRange", "AXValue"])
    };
    let mut world = world();
    let (field, now) = (text(), "Milk and bread");
    world.show(slice::from_ref(&field));
    let (one, was) = changed(&mut world, &field, now);
    let (keys, back) = (keys_for(now, "Milk"), field.clone());
    world.sent.after(keys.len(), move || holds(&back, "Milk"));
    assert_eq!(put(&mut world, &one, &was), Ok(()));
    assert_eq!(world.sent.sent().len(), keys.len());
    assert_eq!(field.done(), ["AXFocused = true".into(), selection(now, "Milk")]);
    // Behind the others such a field would get the words at its end.
    world.desk.bring_forward(CHAT);
    let field = text();
    world.show(slice::from_ref(&field));
    let (one, was) = changed(&mut world, &field, "Bread");
    assert_eq!(put(&mut world, &one, &was), Err(Stays::DidNotWork));
    assert!(field.done().is_empty() && world.sent.sent().is_empty());
}

#[test]
fn a_rich_box_of_a_page_goes_back_by_keys() {
    for (before, now) in [
        ("", "On my way"),
        ("\n", "On my way"),
        ("Hi Ana, thanks", "Hi Ana, no thanks"),
        ("See you at nine", "See you at ten"),
    ] {
        for in_front in [NOTES, CHAT] {
            let mut world = world();
            let field = rich(before);
            show_in_a_page(&world, &field);
            world.desk.bring_forward(in_front);
            let (one, was) = changed(&mut world, &field, now);
            // The last line had selected all of it, for the next one.
            world.runner.selection = Selection::all(field.clone(), &world.brake.ticket()).ok();
            let next = Some(process(&world, CHAT));
            world.runner.app = next;
            let before = before.trim_end_matches('\n');
            let (keys, back) = (keys_for(now, before), field.clone());
            world.sent.after(keys.len(), move || holds(&back, before));
            assert_eq!(put(&mut world, &one, &was), Ok(()), "{now:?}");
            assert!(look(&mut world, &one) == was);
            let sent: Vec<_> = keys.into_iter().map(|key| (key, To::Process(NOTES))).collect();
            assert_eq!(world.sent.sent(), sent, "{now:?}");
            assert_eq!(field.done()[1..], ["AXFocused = true".into(), selection(now, before)]);
            assert_eq!(world.front(), Some(in_front), "nothing comes to the front for it");
            assert_eq!(world.runner.app, next, "the next line goes on where it would have");
        }
    }
}

/// A Return can send what is written, and a tab takes the keys elsewhere.
#[test]
fn a_line_end_is_never_typed() {
    for (before, now) in [
        ("Hi Ana,\nthanks", "Hi Ana, thanks"),
        ("one\r\ntwo", "one two"),
        ("one\u{2028}two", "one two"),
        ("one\ttwo", "one two"),
    ] {
        let mut world = world();
        let field = rich(before);
        show_in_a_page(&world, &field);
        let (one, was) = changed(&mut world, &field, now);
        assert_eq!(put(&mut world, &one, &was), Err(Stays::DidNotWork), "{before:?}");
        assert!(field.done().is_empty() && world.sent.sent().is_empty(), "{before:?}");
    }
}

/// It was to be empty again, and no key has gone out. `done`: how much was done to it.
fn stays_as_it_is(world: &mut World, field: &Arc<FakeElement>, why: Stays, done: usize) {
    let (one, was) = changed(world, field, "On my way");
    assert_eq!(put(world, &one, &was), Err(why));
    assert_eq!((field.done().len(), value(field)), (done, "On my way".into()));
    assert!(world.sent.sent().is_empty());
}

#[test]
fn no_key_goes_out_unless_the_right_part_of_this_field_gets_it() {
    let mut world = world();
    let (gets_the_keys, and_is_selected) = (1, 2);
    // The caret stays in another field.
    let field = rich("");
    let app = show_in_a_page(&world, &field);
    let _ = app.with("AXFocusedUIElement", Attribute::Element(long_field()));
    stays_as_it_is(&mut world, &field, Stays::DidNotWork, gets_the_keys);
    // The user clicks into it at the last moment.
    let field = rich("");
    let clicked = field.clone();
    let _ = show_in_a_page(&world, &field).meanwhile(move || {
        if clicked.done().len() == and_is_selected {
            let _ = clicked.clone().with("AXSelectedTextRange", Attribute::Range(3, 0));
        }
    });
    stays_as_it_is(&mut world, &field, Stays::DidNotWork, and_is_selected);
    // An editor that counts in its own way has selected something else.
    let field = rich("").with("AXSelectedText", Attribute::Text("my way and".into()));
    show_in_a_page(&world, &field);
    stays_as_it_is(&mut world, &field, Stays::DidNotWork, and_is_selected);
}

#[test]
fn a_stop_ends_it_and_nothing_more_goes_out() {
    // A rich box gets the keys before a part of it is selected.
    for (field, is_in_page, until) in [(field(), false, 1), (rich(""), true, 2)] {
        let mut world = world();
        world.show(slice::from_ref(&field));
        if is_in_page {
            show_in_a_page(&world, &field);
        }
        let (brake, me) = (world.brake.clone(), Arc::downgrade(&field));
        let is_selected = move |field: Arc<FakeElement>| field.done().len() == until;
        let _ = field.clone().meanwhile(move || {
            if me.upgrade().is_some_and(is_selected) {
                brake.pull();
            }
        });
        stays_as_it_is(&mut world, &field, Stays::Stopped, until);
    }
}
