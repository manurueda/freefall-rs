//! An app that came up with a line ends again. One that asks something first hears a
//! no, and stays.

use std::slice;

use dardo_undo::Stays;

use super::cancels::{button, once_told};
use super::tab::window;
use super::*;
use crate::runner::undo::OnMac;

const SOON: Duration = Duration::from_millis(80);
/// Less than anybody waits for an app to end.
const NOT_LONG: Duration = Duration::from_secs(2);

/// Chat came up with a line, and is in front.
fn came_up() -> (World, Process) {
    let world = world();
    world.show_chat();
    let chat = world.desk.process(CHAT).unwrap();
    (world, chat)
}

/// A moment after an app was asked to end, this happens.
fn once_asked(world: &World, happens: impl FnOnce(&FakeDesk) + Send + 'static) {
    let desk = world.desk.clone();
    let mut happens = Some(happens);
    world.mac.quits(move |_| {
        let (desk, happens) = (desk.clone(), happens.take().expect("once"));
        thread::spawn(move || {
            thread::sleep(SOON);
            happens(&desk);
        });
    });
}

/// Whether to save, and the button that says no to it.
fn question() -> (Arc<FakeElement>, Arc<FakeElement>) {
    let no = button("Cancel");
    let question = FakeElement::new("AXSheet").around(&[button("Delete"), no.clone()]);
    (question, no)
}

/// The window of that app has this on it.
fn shows(desk: &FakeDesk, pid: i32, question: &Arc<FakeElement>) {
    let front = window("Plan", slice::from_ref(question));
    let app = FakeElement::new("AXApplication")
        .of(pid)
        .around(slice::from_ref(&front));
    desk.describe(pid, app.with("AXFocusedWindow", Attribute::Element(front)));
}

fn quits_until(world: &mut World, app: Process, ticket: &Ticket) -> Result<(), Stays> {
    let mut on_mac = OnMac {
        runner: &mut world.runner,
        ticket,
        mode: Mode::Drive,
        only_looks: false,
    };
    on_mac.quits(app)
}

fn quits(world: &mut World, app: Process) -> Result<(), Stays> {
    let ticket = world.brake.ticket();
    quits_until(world, app, &ticket)
}

#[test]
fn an_app_that_came_up_ends_again() {
    let (mut world, chat) = came_up();
    once_asked(&world, |desk| desk.quit(CHAT));
    assert_eq!(quits(&mut world, chat), Ok(()));
    assert!(world.desk.process(CHAT).is_none(), "it was waited for");
    assert_eq!(world.mac.asked_to_end(), [CHAT], "once");
    assert!(world.sent.sent().is_empty(), "no mouse and no keys");
}

#[test]
fn one_that_has_ended_already_is_asked_nothing() {
    let (mut world, chat) = came_up();
    world.desk.quit(CHAT);
    // Another program has its number by now.
    world.desk.open_app(CHAT, "Trains", "org.example.trains");
    assert_eq!(quits(&mut world, chat), Ok(()));
    assert!(world.mac.asked_to_end().is_empty() && world.desk.process(CHAT).is_some());
}

#[test]
fn one_that_asks_whether_to_save_hears_a_no_and_stays() {
    let (mut world, chat) = came_up();
    let (question, no) = question();
    let asked = question.clone();
    once_asked(&world, move |desk| shows(desk, CHAT, &asked));
    once_told(&no, move || question.forget());
    let goes_on = world.runner.app();
    assert_eq!(quits(&mut world, chat), Err(Stays::AppAsks));
    assert_eq!(no.done(), ["AXPress"]);
    assert_eq!(world.desk.process(CHAT), Some(chat));
    assert_eq!(
        world.runner.app(),
        goes_on,
        "the next line is for the same app as without it"
    );
    assert!(world.sent.sent().is_empty(), "no mouse and no keys");
}

/// Many ask which file to open as they come up, and end all the same.
#[test]
fn what_it_asked_before_is_no_question_about_its_end() {
    let (mut world, chat) = came_up();
    let (question, no) = question();
    shows(&world.desk, CHAT, &question);
    once_asked(&world, |desk| desk.quit(CHAT));
    assert_eq!(quits(&mut world, chat), Ok(()));
    assert!(no.done().is_empty());
}

/// They are in another one by now, which asks them something, too.
#[test]
fn the_no_is_for_that_app_alone() {
    let (mut world, chat) = came_up();
    world.desk.bring_forward(NOTES);
    let (theirs, their_no) = question();
    shows(&world.desk, NOTES, &theirs);
    let (question, no) = question();
    once_asked(&world, move |desk| shows(desk, CHAT, &question));
    assert_eq!(quits(&mut world, chat), Err(Stays::AppAsks));
    assert_eq!(no.done(), ["AXPress"], "from behind, too");
    assert!(their_no.done().is_empty() && world.sent.sent().is_empty());
}

#[test]
fn one_that_does_not_listen_stays() {
    let (mut world, chat) = came_up();
    let began = Instant::now();
    assert_eq!(quits(&mut world, chat), Err(Stays::DidNotWork), "nobody can ask it");
    assert!(began.elapsed() < NOT_LONG, "that is known at once");
    once_asked(&world, |_| {});
    assert_eq!(quits(&mut world, chat), Err(Stays::DidNotWork));
    assert_eq!(world.desk.process(CHAT), Some(chat));
}

#[test]
fn a_stop_ends_the_wait_and_after_it_nobody_is_asked() {
    let (mut world, chat) = came_up();
    let (ticket, brake) = (world.brake.ticket(), world.brake.clone());
    once_asked(&world, move |_| brake.pull());
    let began = Instant::now();
    assert_eq!(quits_until(&mut world, chat, &ticket), Err(Stays::Stopped));
    assert!(began.elapsed() < NOT_LONG);
    assert_eq!(world.mac.asked_to_end(), [CHAT]);
    assert_eq!(quits_until(&mut world, chat, &ticket), Err(Stays::Stopped));
    assert!(world.mac.asked_to_end().is_empty());
}

#[test]
fn a_stop_while_it_hears_the_no_is_a_stop() {
    let (mut world, chat) = came_up();
    let (question, no) = question();
    once_asked(&world, move |desk| shows(desk, CHAT, &question));
    let brake = world.brake.clone();
    once_told(&no, move || brake.pull());
    assert_eq!(quits(&mut world, chat), Err(Stays::Stopped));
}

#[test]
fn dardo_itself_is_asked_nothing() {
    let mut world = world();
    let itself = FakeElement::new("AXApplication").of(own());
    world.desk.open_app(own(), "Dardo", "org.example.dardo");
    world.desk.describe(own(), itself.clone());
    let dardo = world.desk.process(own()).unwrap();
    assert_eq!(quits(&mut world, dardo), Err(Stays::DidNotWork));
    assert!(world.mac.asked_to_end().is_empty());
    assert_eq!(itself.reads(), 0);
}
