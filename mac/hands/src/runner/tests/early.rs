//! What is asked before a line that begins while the user still talks.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};

use dardo_system::App;
use tempfile::TempDir;

use super::again::{BROWSER, NEWS, browsing, drive};
use super::tab::{comes_forward, has, tabbed, window};
use super::undo_place::{bar, list};
use super::*;
use crate::runner::early::{QUIET, is_chat};
use crate::touched::{Did, Listening, Touched};

impl World {
    /// Somebody hears the user, who did this so long ago and nothing since. The answer: when that was.
    fn heard(&self, did: Did, ago: Duration) -> (Listening, Instant) {
        let at = Instant::now().checked_sub(ago).unwrap();
        self.runner.touched.note(did, at);
        (self.runner.touched.listening(), at)
    }

    fn is_busy(&self) -> bool {
        self.runner.hands_are_busy(&self.brake.ticket())
    }

    /// The same question about a program.
    fn acts_by_itself(&self, app: &Path) -> bool {
        self.runner.acts_by_itself(&Opening::Place(Place::App(app.into())))
    }

    /// What comes of the line while they still talk. `None`: it waits. As whoever runs it has to, this puts back the
    /// app that the last line behind the others went to.
    fn run_early(&mut self, order: &Order, scope: &Scope) -> Option<Result<Done, Refusal>> {
        let (order, scope) = self.runner.without_the_pointer(order, scope)?;
        let goes_on = self.runner.app;
        let done = self.run(order, &scope);
        self.runner.app = goes_on;
        Some(done)
    }
}

#[test]
fn hands_that_are_quiet_are_not_busy_and_nobody_waits() {
    let (world, start) = (world(), Instant::now());
    let _listening = world.runner.touched.listening();
    assert!(!world.is_busy(), "they have pressed nothing at all");
    let _heard = world.heard(Did::Key, QUIET);
    assert!(!world.is_busy());
    assert!(start.elapsed() < QUIET);
}

#[test]
fn after_a_key_it_waits_until_they_are_quiet_and_no_longer() {
    let world = world();
    let (_listening, pressed) = world.heard(Did::Key, QUIET - 5 * LOOK);
    assert!(!world.is_busy());
    let quiet = pressed.elapsed();
    assert!(quiet >= QUIET && quiet < 2 * QUIET, "{quiet:?}");
}

/// The next key makes it sure: from then on it takes them longer to be quiet than anybody waits.
#[test]
fn whoever_types_on_and_on_is_busy_within_the_time_that_it_waits() {
    let world = world();
    let _heard = world.heard(Did::Key, Duration::ZERO);
    let (goes_on, stops) = channel::<()>();
    let touched = world.runner.touched.clone();
    let typing = thread::spawn(move || {
        while stops.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
            touched.note(Did::Key, Instant::now());
        }
    });
    let start = Instant::now();
    assert!(world.is_busy());
    assert!(start.elapsed() <= QUIET);
    drop(goes_on);
    typing.join().unwrap();
}

#[test]
fn whoever_holds_a_button_is_busy_for_as_long_as_it_is_down() {
    let (world, start) = (world(), Instant::now());
    let _pressed = world.heard(Did::Press(Button::Left), 2 * QUIET);
    assert!(world.is_busy());
    let _let_go = world.heard(Did::LetGo(Button::Left), QUIET);
    assert!(!world.is_busy());
    assert!(start.elapsed() < QUIET, "nobody waits for it to go up");
}

#[test]
fn when_nobody_can_hear_their_hands_they_may_be_busy() {
    let (world, start) = (world(), Instant::now());
    assert!(world.is_busy(), "no tap is open");
    let _heard = world.heard(Did::Key, QUIET);
    assert!(!world.is_busy());
    world.desk.type_in_secret(true);
    assert!(world.is_busy(), "no tap hears what goes into a password field");
    assert!(start.elapsed() < QUIET);
}

#[test]
fn a_stop_ends_the_wait_for_their_hands() {
    let world = world();
    let (ticket, start) = (world.brake.ticket(), Instant::now());
    let _heard = world.heard(Did::Key, Duration::ZERO);
    let brake = world.brake.clone();
    let stopping = thread::spawn(move || {
        thread::sleep(2 * LOOK);
        brake.pull();
    });
    assert!(world.runner.hands_are_busy(&ticket));
    stopping.join().unwrap();
    let _quiet = world.heard(Did::Key, QUIET);
    assert!(world.runner.hands_are_busy(&ticket), "that line is over");
    assert!(start.elapsed() < QUIET);
}

#[test]
fn the_caret_stays_for_half_a_minute_after_a_key_and_not_for_the_mouse() {
    let (world, start, left) = (world(), Instant::now(), Button::Left);
    for (did, ago, may_be_writing) in [
        (Did::Key, Duration::from_secs(31), false),
        (Did::Press(left), Duration::ZERO, false),
        (Did::Drag(left), Duration::ZERO, false),
        (Did::LetGo(left), Duration::ZERO, false),
        (Did::Key, LOOK, true),
    ] {
        let _heard = world.heard(did, ago);
        let says = world.runner.they_may_be_writing();
        assert_eq!(says, may_be_writing, "{did:?}, {ago:?} ago");
    }
    assert!(start.elapsed() < QUIET, "nobody waits for them to be quiet");
}

#[test]
fn the_caret_stays_when_nobody_can_hear_whether_they_write() {
    let world = world();
    assert!(world.runner.they_may_be_writing(), "no tap is open");
    let _listening = world.runner.touched.listening();
    assert!(!world.runner.they_may_be_writing(), "they have pressed nothing at all");
    world.desk.type_in_secret(true);
    assert!(
        world.runner.they_may_be_writing(),
        "no tap hears what goes into a password field"
    );
}

/// The played Mac, where the file about a program has its id in it and nothing else.
struct WithIds(FakeWorkspace);

const INFO: &str = "Contents/Info.plist";

impl Workspace for WithIds {
    fn find(&self, name: &str) -> Option<Place> {
        self.0.find(name)
    }

    fn like(&self, name: &str) -> Vec<String> {
        self.0.like(name)
    }

    fn bundle_id(&self, app: &Path) -> Option<String> {
        fs::read_to_string(app.join(INFO)).ok()
    }

    fn is_browser(&self, app: &Path) -> bool {
        self.0.is_browser(app)
    }

    fn open(&self, what: &Opening, front: bool) -> Result<Receiver<Option<Opened>>, Refusal> {
        self.0.open(what, front)
    }

    fn ends(&self, app: i32) -> bool {
        self.0.ends(app)
    }

    fn cancel_ours(&self) -> Receiver<bool> {
        self.0.cancel_ours()
    }

    fn copy(&self, png: &[u8]) -> bool {
        self.0.copy(png)
    }

    fn clipboard(&self) -> isize {
        self.0.clipboard()
    }
}

/// With nothing on it yet.
fn with_a_disk() -> (World, TempDir) {
    let mut world = world();
    world.runner.workspace = Box::new(WithIds(world.mac.clone()));
    (world, tempfile::tempdir().unwrap())
}

/// `id`: `None` when nobody can read it.
fn install(disk: &TempDir, name: &str, id: Option<&str>) -> PathBuf {
    let app = disk.path().join(name);
    fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    if let Some(id) = id {
        fs::write(app.join(INFO), id).unwrap();
    }
    app
}

fn install_a_script(disk: &TempDir, id: Option<&str>) -> PathBuf {
    let script = install(disk, "Tidy up.app", id);
    fs::write(script.join("Contents/MacOS/applet"), "").unwrap();
    script
}

#[test]
fn a_program_that_nobody_knows_comes_up_only_when_it_runs_already() {
    for id in [Some("org.example.trains"), None] {
        let (world, disk) = with_a_disk();
        let trains = install(&disk, "Trains.app", id);
        assert!(world.acts_by_itself(&trains), "it would start: {id:?}");
        world.desk.lies_at(NOTES, &trains);
        assert!(!world.acts_by_itself(&trains), "it runs: {id:?}");
    }
}

#[test]
fn one_of_the_list_may_start_by_its_id_in_any_letters_and_by_no_name() {
    let (world, disk) = with_a_disk();
    for (name, id, waits) in [
        ("Mail.app", "com.apple.mail", false),
        ("Notes.app", "com.apple.Notes", false),
        ("Karten.app", "COM.APPLE.MAPS", false),
        ("Music.app", "org.example.music", true),
    ] {
        let app = install(&disk, name, Some(id));
        assert_eq!(world.acts_by_itself(&app), waits, "{id}");
    }
}

#[test]
fn a_saved_script_waits_whatever_its_id_is_and_also_when_it_runs() {
    let (world, disk) = with_a_disk();
    let script = install_a_script(&disk, Some("com.apple.mail"));
    assert!(world.acts_by_itself(&script));
    world.desk.lies_at(NOTES, &script);
    assert!(world.acts_by_itself(&script), "it runs");
}

#[test]
fn a_chat_waits_also_when_it_runs_and_by_a_tab() {
    const MESSAGES: i32 = 700;
    let (world, disk) = with_a_disk();
    let messages = install(&disk, "Messages.app", Some("com.apple.MobileSMS"));
    assert!(world.acts_by_itself(&messages));
    world.desk.open_app(MESSAGES, "Messages", "com.apple.MobileSMS");
    world.desk.lies_at(MESSAGES, &messages);
    assert!(world.acts_by_itself(&messages), "it runs");
    let running = |pid| world.runner.desk.running(pid).unwrap();
    assert!(is_chat(&running(MESSAGES)) && !is_chat(&running(NOTES)));
    let without_an_id = App {
        bundle: None,
        ..running(MESSAGES)
    };
    assert!(!is_chat(&without_an_id));
    let in_the_dock = App {
        name: "WhatsApp".into(),
        ..running(NOTES)
    };
    assert!(is_chat(&in_the_dock), "a page of its own has only the name");
}

#[test]
fn a_second_copy_is_another_program_and_a_link_to_the_first_is_none() {
    let (world, disk) = with_a_disk();
    let [first, second] = ["Trains.app", "Trains 2.app"].map(|name| install(&disk, name, Some("org.example.trains")));
    let link = disk.path().join("To the trains.app");
    symlink(&first, &link).unwrap();
    world.desk.lies_at(NOTES, &first);
    assert!(!world.acts_by_itself(&first) && !world.acts_by_itself(&link));
    assert!(world.acts_by_itself(&second), "that one would start");
}

#[test]
fn a_link_asks_the_same_about_the_program_that_it_opens_in() {
    let (world, disk) = with_a_disk();
    let acts = |with: Option<&PathBuf>| {
        let (url, with) = ("https://example.com".into(), with.cloned());
        world.runner.acts_by_itself(&Opening::Link { url, with })
    };
    let known = install(&disk, "Browser.app", Some("org.mozilla.firefox"));
    let unknown = install(&disk, "Reader.app", Some("org.example.reader"));
    let script = install_a_script(&disk, None);
    assert!(!acts(Some(&known)) && acts(Some(&unknown)) && acts(Some(&script)));
    world.desk.lies_at(NOTES, &unknown);
    assert!(!acts(Some(&unknown)), "it runs");
    assert!(!acts(None), "it is a browser, whichever the Mac takes");
    let draft = Opening::Link {
        url: "mailto:ana@example.com".into(),
        with: None,
    };
    assert!(
        world.runner.acts_by_itself(&draft),
        "nobody knows which program that is"
    );
}

#[test]
fn what_is_no_program_does_nothing_by_itself() {
    let (world, disk) = with_a_disk();
    let script = install_a_script(&disk, None);
    for place in [
        // Whatever it looks like inside: these run nothing.
        Place::Folder(script.clone()),
        Place::Program(script),
        Place::Page(page("Sound", "Sound")),
        Place::Itself(Part::Settings),
    ] {
        let opening = Opening::Place(place);
        assert!(!world.runner.acts_by_itself(&opening), "{opening:?}");
    }
    let file = Opening::Place(Place::File("/trips/tickets.pdf".into()));
    assert!(
        world.runner.acts_by_itself(&file),
        "nobody knows which program opens it"
    );
}

const MIDDLE: Point = Point::new(720.0, 450.0);

/// Notes is in front, beside the middle of the screen. There is a window of Chat.
fn beside_the_middle() -> World {
    let world = world();
    let place = Rect::new(600.0, 100.0, 700.0, 700.0);
    world.desk.open_window(CHATS, CHAT, place);
    world
}

fn wheel(at: Point) -> Order {
    Order::Act(scroll(at, Reach::Pages(1.0)))
}

/// Whether the wheel turned there, and nothing went to anybody but that program.
fn turned_only_in(sent: &[(Input, To)], app: i32, at: Point) -> bool {
    let turns = |input: &Input| matches!(input, Input::Scroll { at: there, .. } if *there == at);
    sent.iter().any(|(input, _)| turns(input)) && sent.iter().all(|(_, to)| *to == To::Process(app))
}

#[test]
fn the_wheel_turns_in_the_window_right_there_and_the_pointer_stays() {
    let drive = everywhere(Mode::Drive);
    for (at, app) in [(INSIDE, NOTES), (MIDDLE, CHAT)] {
        let mut world = beside_the_middle();
        let early = world.run_early(&wheel(at), &drive).unwrap().unwrap();
        let sent = world.sent.sent();
        assert!(turned_only_in(&sent, app, at), "{sent:?}");
        let in_front = beside_the_middle().run(wheel(at), &drive).unwrap();
        assert_eq!(
            early,
            Done {
                at: early.at,
                ..in_front
            }
        );
    }
}

#[test]
fn a_line_after_such_a_wheel_finds_all_as_after_one_in_front() {
    let drive = everywhere(Mode::Drive);
    let after = |is_early: bool| {
        let mut world = world();
        let turned = match is_early {
            true => world.run_early(&wheel(INSIDE), &drive).unwrap(),
            false => world.run(wheel(INSIDE), &drive),
        };
        turned.unwrap();
        world.sent.sent();
        // The button goes down where the last line has left the pointer.
        for action in [
            Action::HoldMouse(Button::Left),
            Action::ReleaseMouse,
            text("hi"),
            Action::Press(vec!["pagedown"]),
        ] {
            world.act(action, &drive).unwrap();
        }
        let has_scrolled = world.runner.scrolled.is_some();
        (world.sent.sent(), world.runner.app(), has_scrolled)
    };
    assert_eq!(after(true), after(false));
}

#[test]
fn the_wheel_waits_where_no_window_of_a_program_is() {
    let (mut world, drive) = (world(), everywhere(Mode::Drive));
    assert!(world.run_early(&wheel(OUTSIDE), &drive).is_none());
    world.desk.show_menu_bar(8, Rect::new(0.0, 0.0, 1440.0, 24.0));
    let menu = FakeElement::new("AXMenuBarItem").placed(Rect::new(50.0, 0.0, 40.0, 24.0));
    let bar = FakeElement::new("AXMenuBar").around(&[menu]);
    let app = FakeElement::new("AXApplication").with("AXMenuBar", Attribute::Element(bar));
    world.desk.describe(NOTES, app.of(NOTES));
    let on_its_menu = wheel(Point::new(60.0, 12.0));
    assert!(
        world.run_early(&on_its_menu, &drive).is_none(),
        "that is no window of it"
    );
    world.show_answer();
    for scope in [drive, only_notes(Mode::Drive)] {
        assert!(world.run_early(&wheel(INSIDE), &scope).is_none(), "Dardo lies over it");
    }
    assert!(world.sent.sent().is_empty());
}

#[test]
fn a_wheel_for_one_program_only_waits_over_any_other() {
    let (mut world, notes) = (beside_the_middle(), only_notes(Mode::Drive));
    for elsewhere in [MIDDLE, OUTSIDE] {
        assert!(world.run_early(&wheel(elsewhere), &notes).is_none(), "{elsewhere:?}");
    }
    world.run_early(&wheel(INSIDE), &notes).unwrap().unwrap();
    let sent = world.sent.sent();
    assert!(turned_only_in(&sent, NOTES, INSIDE), "{sent:?}");
    world.desk.open_window(8, CHAT, WINDOW);
    assert!(
        world.run_early(&wheel(INSIDE), &notes).is_none(),
        "Chat lies over it now"
    );
}

/// It would be refused, and with that the key would go up.
#[test]
fn the_wheel_waits_while_a_line_holds_a_key() {
    let (mut world, drive) = (world(), everywhere(Mode::Drive));
    world.act(Action::Hold("shift"), &drive).unwrap();
    assert!(world.run_early(&wheel(INSIDE), &drive).is_none());
    assert_eq!(world.runner.held(), ["shift"]);
    world.act(Action::Release("shift"), &drive).unwrap();
    assert!(world.run_early(&wheel(INSIDE), &drive).unwrap().is_ok());
}

/// That one hears only the pointer.
#[test]
fn the_wheel_waits_over_a_window_to_pick_a_file_in() {
    let (mut world, drive) = (world(), everywhere(Mode::Drive));
    let panel = FakeElement::new("AXSheet").placed(Rect::new(120.0, 120.0, 300.0, 200.0));
    let panel = panel.with("AXIdentifier", Attribute::Text("open-panel".into()));
    let app = FakeElement::new("AXApplication").of(NOTES);
    let app = app.around(std::slice::from_ref(&panel));
    world
        .desk
        .describe(NOTES, app.with("AXFocusedWindow", Attribute::Element(panel)));
    assert!(world.run_early(&wheel(INSIDE), &drive).is_none());
    let beside = wheel(Point::new(110.0, 110.0));
    assert!(world.run_early(&beside, &drive).unwrap().is_ok());
}

#[test]
fn every_other_mode_and_every_other_line_comes_back_as_it_came() {
    let world = world();
    let comes_back = |action: Action, scope: Scope| {
        let now = world.runner.without_the_pointer(&Order::Act(action.clone()), &scope);
        let is_same = matches!(&now, Some((Order::Act(now), its)) if (now, its) == (&action, &scope));
        assert!(is_same, "{action:?} in {scope:?}");
    };
    for mode in [Mode::Background, Mode::Guide, Mode::DryRun] {
        for at in [INSIDE, OUTSIDE] {
            comes_back(scroll(at, Reach::Pages(1.0)), everywhere(mode));
            comes_back(scroll(at, Reach::Pages(1.0)), only_notes(mode));
        }
    }
    for action in [text("hi"), Action::Press(vec!["cmd", "1"])] {
        comes_back(action, everywhere(Mode::Drive));
    }
    for action in [click(INSIDE), Action::Move(OUTSIDE)] {
        comes_back(action.clone(), everywhere(Mode::Background));
        let now = world
            .runner
            .without_the_pointer(&Order::Act(action), &everywhere(Mode::Drive));
        assert!(now.is_none(), "their pointer would go there");
    }
}

#[test]
fn a_field_that_does_not_take_the_keys_gets_no_click_and_the_line_says_so() {
    for mode in [Mode::Drive, Mode::Background] {
        let (mut world, notes) = (world(), only_notes(mode));
        let deaf = FakeElement::new("AXTextField").of(NOTES).holding("");
        let deaf = deaf.placed(Rect::new(140.0, 140.0, 100.0, 20.0));
        let order = using(use_of(&deaf, Deed::Focus));
        let early = world.run_early(&order, &notes).unwrap();
        assert_eq!(code(early), Err("ax_focus_failed"), "{mode:?}");
        assert!(world.sent.sent().is_empty(), "{mode:?}");
        world.run(order, &notes).unwrap();
        assert!(!world.sent.sent().is_empty(), "{mode:?}: it gets one afterwards");

        let field = field();
        let order = using(use_of(&field, Deed::Focus));
        world.run_early(&order, &notes).unwrap().unwrap();
        assert!(!field.done().is_empty() && world.sent.sent().is_empty(), "{mode:?}");
    }
}

/// The line begins while they still talk, and somebody hears what their hands do. Whether it ran. If not, it waits.
fn runs_early(world: &mut World, order: Order, scope: &Scope) -> bool {
    let _listening = world.runner.touched.listening();
    let line = "1".into();
    world.runner.keeps(Keeping { line, all: true });
    match world.run(order, scope) {
        Ok(_) => true,
        Err(refused) => {
            assert_eq!(refused.error, "only_after_the_end: unknown");
            false
        }
    }
}

fn hold_a_button(touched: &Touched) {
    touched.note(Did::Press(Button::Left), Instant::now());
}

fn to_the_tab(name: &str) -> Order {
    Order::Tab(Tab::Named(name.into()))
}

#[test]
fn a_tab_comes_up_while_they_talk_and_not_under_a_hand_at_work() {
    for is_at_work in [false, true] {
        let (mut world, chats, tabs) = tabbed();
        if is_at_work {
            hold_a_button(&world.runner.touched);
        }
        assert_eq!(runs_early(&mut world, to_the_tab("audio"), &drive()), !is_at_work);
        assert_eq!(chats.done().is_empty() && tabs[0].done().is_empty(), is_at_work);
        assert_eq!(world.front(), Some(if is_at_work { NOTES } else { CHAT }));
    }
}

#[test]
fn nothing_comes_up_when_a_hand_goes_to_work_while_it_is_looked_for() {
    let (mut world, chats, tabs) = tabbed();
    let touched = world.runner.touched.clone();
    let chats = chats.meanwhile(move || hold_a_button(&touched));
    assert!(!runs_early(&mut world, to_the_tab("audio"), &drive()));
    assert!(chats.done().is_empty() && tabs[0].done().is_empty());
    assert_eq!((world.front(), world.mac.opened()), (Some(NOTES), vec![]));
}

#[test]
fn a_chat_stays_behind_while_they_talk_by_whatever_name_it_would_come() {
    for (app, id, shows, is_one) in [
        ("Messages", "com.apple.MobileSMS", "Ana", true),
        // A page that was put into the Dock.
        ("WhatsApp", "com.google.Chrome.app.example", "Ana", true),
        ("Browser", "org.example.browser", "(2) WhatsApp", true),
        ("Browser", "org.example.browser", "Trains", false),
    ] {
        for (order, how) in [(to_the_tab(shows), "its window"), (Order::Open(app.into()), "its name")] {
            let (mut world, disk) = (world(), tempfile::tempdir().unwrap());
            let path = install(&disk, &format!("{app}.app"), Some(id));
            world.desk.open_app(BROWSER, app, id);
            world.desk.lies_at(BROWSER, &path);
            world.desk.open_window(5, BROWSER, WINDOW);
            world.desk.bring_forward(NOTES);
            has(&world, BROWSER, &[window(shows, &[])]);
            comes_forward(&world, BROWSER);
            world.mac.knows(&app.to_lowercase(), Place::App(path));
            world.mac.opens_in(BROWSER, app);
            assert_eq!(
                runs_early(&mut world, order, &drive()),
                !is_one,
                "{app}, {shows}: {how}"
            );
            let front = if is_one { NOTES } else { BROWSER };
            assert_eq!(world.front(), Some(front), "{app}, {shows}: {how}");
        }
    }
}

#[test]
fn the_caret_leaves_no_text_that_they_may_go_on_writing() {
    for (ago, may_go) in [(5, false), (31, true)] {
        let (mut world, search) = (world(), field());
        world.show(&[search.clone(), field()]);
        let _heard = world.heard(Did::Key, Duration::from_secs(ago));
        let order = using(use_of(&search, Deed::Focus));
        assert_eq!(
            runs_early(&mut world, order, &only_notes(Mode::Drive)),
            may_go,
            "{ago} s ago"
        );
        assert_eq!(search.done().is_empty(), !may_go, "{ago} s ago");
    }
}

#[test]
fn a_field_that_would_need_a_click_waits_and_gets_none() {
    let mut world = world();
    let deaf = FakeElement::new("AXTextField").of(NOTES).holding("");
    let deaf = deaf.placed(Rect::new(140.0, 140.0, 100.0, 20.0));
    world.show(std::slice::from_ref(&deaf));
    let order = using(use_of(&deaf, Deed::Focus));
    assert!(!runs_early(&mut world, order, &only_notes(Mode::Drive)));
    assert!(world.sent.sent().is_empty());
}

#[test]
fn a_wheel_while_they_talk_leaves_the_pointer_and_the_next_keys_where_they_were() {
    let (mut world, at) = (world(), Point::new(300.0, 240.0));
    list(&world, bar().taking(&["AXValue"]));
    assert!(runs_early(&mut world, wheel(at), &drive()));
    let sent = world.sent.sent();
    assert!(turned_only_in(&sent, NOTES, at), "{sent:?}");
    assert_eq!(world.runner.app(), None);
}

#[test]
fn a_page_to_read_opens_while_they_talk_and_its_tab_closes_afterwards() {
    let (mut world, _) = browsing();
    assert!(runs_early(&mut world, Order::Read(NEWS.into()), &drive()));
    assert_eq!(world.links(), [NEWS]);
    assert!(!runs_early(&mut world, Order::HasRead, &drive()));
}

#[test]
fn what_opens_in_a_program_that_nobody_knows_yet_waits() {
    let mut world = world();
    world.mac.knows("tickets", Place::File("/trips/tickets.pdf".into()));
    world.mac.opens_in(CHAT, "Chat");
    for name in ["tickets", "mailto:ana@example.com"] {
        assert!(!runs_early(&mut world, Order::Open(name.into()), &drive()), "{name}");
        assert_eq!(world.mac.opened(), [], "{name}");
    }
}
