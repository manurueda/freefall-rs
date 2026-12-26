//! Lines are kept, and what they did goes back when somebody asks for that. How each
//! kind of thing does is in the tests beside these.

use std::slice::from_ref;
use std::sync::atomic::AtomicBool;

use dardo_undo::{Became, Stays, Taken, Thing};

use super::again::{BROWSER, INBOX, NEWS, PLAN, browsing, drive};
use super::cancels::{button as button_for, once_told};
use super::tab::{bar, has, window};
use super::*;
use crate::runner::undo::{OnMac, One};
use crate::tabs::tabs_in;

const TERMINAL: i32 = 700;
/// Pages of one site.
const BILLS: &str = "https://mail.google.com/mail/u/0/#search/bill";
const TRIPS: &str = "https://mail.google.com/mail/u/0/#search/trip";
/// Two keys go down and up again.
const EVENTS: usize = 4;
/// Less than anybody waits for what may still come up.
const NOT_LONG: Duration = Duration::from_secs(2);

/// A line of that name. What can go back of it is kept.
fn kept(world: &mut World, line: &str, order: Order, scope: &Scope) -> Result<Done, Refusal> {
    let line = line.into();
    world.runner.keeps(Keeping { line, all: false });
    world.run(order, scope)
}

/// It types this where the keys of Notes are, and nothing comes to the front for it.
fn writes(world: &mut World, line: &str, words: &str) {
    kept(world, line, Order::Act(text(words)), &everywhere(Mode::Background)).unwrap();
}

fn named(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

fn take_back(world: &mut World, lines: &[&str], mode: Mode) -> Vec<Taken<String>> {
    let ticket = world.brake.ticket();
    world.runner.take_back(&named(lines), mode, &ticket)
}

/// These are among the things, and each of all is as it was.
fn all_back(taken: &[Taken<String>], things: &[Thing]) {
    assert!(taken.iter().all(|taken| taken.became == Became::Back), "{taken:?}");
    for thing in things {
        assert!(taken.iter().any(|taken| taken.what == *thing), "{thing:?} in {taken:?}");
    }
}

fn value(field: &Arc<FakeElement>) -> String {
    (field.clone() as Handle).value().unwrap()
}

/// Notes shows this field, which has the keys.
fn with_field(field: Arc<FakeElement>) -> (World, Arc<FakeElement>) {
    let world = world();
    world.show(from_ref(&field));
    (world, field)
}

/// That app has this window and no other.
fn describes(desk: &FakeDesk, pid: i32, window: &Arc<FakeElement>) {
    let app = FakeElement::new("AXApplication").of(pid).around(from_ref(window));
    desk.describe(pid, app.with("AXMainWindow", Attribute::Element(window.clone())));
}

/// Of Notes and that app, the one that is not in front comes there when one is opened.
fn change_places(world: &World, other: i32) {
    let desk = world.desk.clone();
    world.mac.then(move || {
        let is_notes = desk.active().is_some_and(|app| app.pid == NOTES);
        desk.bring_forward(if is_notes { other } else { NOTES });
    });
}

/// A window of Chat that nobody sees yet, and the button that closes it.
fn window_of_chat(world: &World) -> [Arc<FakeElement>; 2] {
    let close = button_for("");
    let shown = window("Chat", &[]).placed(WINDOW);
    let shown = shown.with("AXCloseButton", Attribute::Element(close.clone()));
    let (desk, closes) = (world.desk.clone(), shown.clone());
    once_told(&close, move || {
        desk.describe(CHAT, FakeElement::new("AXApplication").of(CHAT));
        closes.forget();
        desk.close_window(CHATS);
    });
    [shown, close]
}

fn comes_up(desk: &FakeDesk, window: &Arc<FakeElement>) {
    desk.open_window(CHATS, CHAT, WINDOW);
    describes(desk, CHAT, window);
    desk.bring_forward(CHAT);
}

fn has_windows(world: &World, pid: i32) -> bool {
    world.desk.windows().iter().any(|window| window.pid == pid)
}

#[test]
fn a_line_that_is_not_kept_asks_an_app_nothing_more() {
    let orders: [fn() -> Action; 4] = [
        || text(" and bread"),
        || click(INSIDE),
        || Action::Press(vec!["tab"]),
        || Action::Move(INSIDE),
    ];
    for (nth, order) in orders.into_iter().enumerate() {
        let [alone, among] = [false, true].map(|is_among| {
            let (mut world, field) = with_field(field());
            let behind = everywhere(Mode::Background);
            match is_among {
                true => writes(&mut world, "1", "Milk"),
                false => drop(world.act(text("Milk"), &behind).unwrap()),
            }
            let (reads, looks) = (field.reads(), world.desk.looks());
            world.act(order(), &behind).unwrap();
            let asked = (field.reads() - reads, world.desk.looks() - looks);
            (asked, field.done(), world.sent.sent())
        });
        assert_eq!(alone, among, "order {nth}");
    }
}

#[test]
fn nobody_is_asked_anything_while_no_line_is_kept() {
    let (mut world, field) = with_field(field());
    world.act(text("Milk"), &everywhere(Mode::Background)).unwrap();
    let asked = (field.reads(), world.desk.looks());
    assert!(!world.runner.settles());
    assert!(take_back(&mut world, &["1"], Mode::Drive).is_empty(), "nobody knows it");
    assert_eq!((field.reads(), world.desk.looks()), asked);
    writes(&mut world, "1", " and bread");
    assert!(world.runner.settles(), "something may be on its way");
    world.runner.keeps_nothing();
    assert!(!world.runner.settles());
}

#[test]
fn a_window_that_came_up_closes_and_the_app_from_before_is_in_front() {
    let mut world = world();
    let [shown, close] = window_of_chat(&world);
    world.chat_opens();
    let (desk, mut shown) = (world.desk.clone(), Some(shown));
    world.mac.then(move || match shown.take() {
        Some(window) => comes_up(&desk, &window),
        None => desk.bring_forward(NOTES),
    });
    kept(&mut world, "1", Order::Open("Chat".into()), &drive()).unwrap();
    assert_eq!(world.front(), Some(CHAT));
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!((world.front(), close.done()), (Some(NOTES), vec!["AXPress".into()]));
    assert!(!has_windows(&world, CHAT) && has_windows(&world, NOTES));
    all_back(&taken, &[Thing::Opened, Thing::Front]);
}

#[test]
fn an_app_that_did_not_run_ends_again() {
    let mut world = world();
    world.desk.quit(CHAT);
    world.chat_opens();
    let desk = world.desk.clone();
    world.mac.quits(move |app| {
        desk.quit(app);
        // macOS calls the next one forward.
        desk.bring_forward(NOTES);
    });
    let desk = world.desk.clone();
    world.mac.then(move || {
        desk.open_app(CHAT, "Chat", "org.example.chat");
        desk.open_window(CHATS, CHAT, WINDOW);
    });
    kept(&mut world, "1", Order::Open("Chat".into()), &drive()).unwrap();
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert!(world.desk.process(CHAT).is_none());
    assert_eq!(world.front(), Some(NOTES));
    all_back(&taken, &[Thing::Opened, Thing::Front]);
}

#[test]
fn an_app_that_was_open_stays_with_its_tab_and_nobody_waits_for_it() {
    let mut world = world();
    let (bar, tabs) = bar(&["Invoices", "Audio"], 1);
    let shown = window("Chat", &[bar]).placed(WINDOW);
    world.show_chat();
    world.desk.bring_forward(NOTES);
    describes(&world.desk, CHAT, &shown);
    world.chat_opens();
    change_places(&world, CHAT);
    kept(&mut world, "1", Order::Open("Chat".into()), &drive()).unwrap();
    assert_eq!(world.front(), Some(CHAT));
    let start = Instant::now();
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert!(start.elapsed() < NOT_LONG, "nothing comes up there any more");
    assert_eq!(world.front(), Some(NOTES));
    assert!(has_windows(&world, CHAT) && shown.done().is_empty());
    assert!(tabs.iter().all(|tab| tab.done().is_empty()));
    all_back(&taken, &[Thing::Front]);
}

#[test]
fn a_tab_by_its_name_goes_back_to_the_one_that_was_on() {
    let mut world = world();
    let (bar, tabs) = bar(&["Invoices", "Audio"], 0);
    has(&world, NOTES, &[window("Groceries", &[])]);
    has(&world, CHAT, &[window("Chat", &[bar]).placed(WINDOW)]);
    world.show_chat();
    world.desk.bring_forward(NOTES);
    change_places(&world, CHAT);
    let audio = Order::Tab(Tab::Named("audio".into()));
    kept(&mut world, "1", audio, &drive()).unwrap();
    assert_eq!((world.front(), tabs[1].done().len()), (Some(CHAT), 1));
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!((world.front(), tabs[0].done()), (Some(NOTES), vec!["AXPress".into()]));
    all_back(&taken, &[Thing::Front]);
}

/// A browser behind Notes with a mail in its only tab. A link comes up in a second one.
struct Browser {
    shown: Arc<FakeElement>,
    tabs: [Arc<FakeElement>; 2],
}

/// The last of them is on.
fn has_tabs(window: &Arc<FakeElement>, tabs: &[Arc<FakeElement>]) {
    for (nth, tab) in tabs.iter().enumerate() {
        let _ = tab.clone().with("AXValue", Attribute::Flag(nth + 1 == tabs.len()));
    }
    let _ = window.clone().around(&[FakeElement::new("AXTabGroup").around(tabs)]);
}

impl Browser {
    /// It takes the browser so long to show that tab.
    fn behind_notes(world: &World, comes_after: Duration) -> Browser {
        let tabs = ["Inbox", "News"].map(|name| {
            let tab = FakeElement::new("AXRadioButton").of(BROWSER).titled(name);
            tab.doing(&["AXPress"])
        });
        let shown = window("Inbox", &[]).of(BROWSER).placed(WINDOW);
        has_tabs(&shown, &tabs[..1]);
        world.desk.open_app(BROWSER, "Browser", "org.example.browser");
        world.desk.open_window(5, BROWSER, WINDOW);
        world.desk.bring_forward(NOTES);
        describes(&world.desk, BROWSER, &shown);
        world.mac.browses_with("/Applications/Browser.app");
        world.mac.opens_in(BROWSER, "Browser");
        change_places(world, BROWSER);
        let (its, both) = (shown.clone(), tabs.clone());
        world.mac.loads(move |_| {
            let (its, both) = (its.clone(), both.clone());
            thread::spawn(move || {
                thread::sleep(comes_after);
                has_tabs(&its, &both);
            });
        });
        Browser { shown, tabs }
    }

    /// The next keys close the second tab.
    fn hears_cmd_w(&self, world: &World) {
        let (shown, tabs) = (self.shown.clone(), self.tabs.clone());
        world.sent.after(EVENTS, move || {
            has_tabs(&shown, &tabs[..1]);
            tabs[1].forget();
        });
    }

    fn all(&self) -> usize {
        let shown: Handle = self.shown.clone();
        tabs_in(&shown, Instant::now() + Duration::from_secs(60)).len()
    }
}

#[test]
fn the_tab_of_a_link_closes_also_when_it_comes_up_after_the_no() {
    for comes_after in [Duration::ZERO, Duration::from_secs(1)] {
        let mut world = world();
        let browser = Browser::behind_notes(&world, comes_after);
        kept(&mut world, "1", Order::Open(NEWS.into()), &drive()).unwrap();
        thread::sleep(comes_after / 2);
        browser.hears_cmd_w(&world);
        let unkept = world.runner.unkept;
        let taken = take_back(&mut world, &["1"], Mode::Drive);
        assert_eq!(
            (browser.all(), world.front()),
            (1, Some(NOTES)),
            "it comes after {comes_after:?}"
        );
        all_back(&taken, &[Thing::Opened]);
        // Else the rest would stay, as if the user were at it.
        assert_eq!(world.runner.unkept, unkept, "the keys that close it are no line");
    }
}

/// It can be one that they have opened themselves.
#[test]
fn a_tab_that_comes_up_once_they_have_pressed_something_stays() {
    let mut world = world();
    let comes_after = Duration::from_millis(500);
    let browser = Browser::behind_notes(&world, comes_after);
    kept(&mut world, "1", Order::Open(NEWS.into()), &drive()).unwrap();
    world.desk.touch();
    thread::sleep(2 * comes_after);
    let start = Instant::now();
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert!(start.elapsed() < NOT_LONG, "nobody looks for it any more");
    assert_eq!((browser.all(), world.keys()), (2, vec![]));
    assert!(taken.iter().all(|taken| taken.what != Thing::Opened), "{taken:?}");
}

#[test]
fn a_link_that_went_into_the_same_tab_makes_room_for_the_page_from_before() {
    let (mut world, web) = browsing();
    web.goes_to(0, NEWS);
    world.opens_anew(BILLS);
    world.hears_return(&web);
    change_places(&world, BROWSER);
    kept(&mut world, "1", Order::Open(TRIPS.into()), &drive()).unwrap();
    assert_eq!((&*web.shows(), world.links()), (TRIPS, vec![BILLS.to_owned()]));
    let goes_back = web.clone();
    world.sent.after(EVENTS, move || goes_back.goes_to(2, BILLS));
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!((&*web.shows(), web.pressed().len()), (BILLS, 3));
    all_back(&taken, &[Thing::Front]);
}

/// Its tab is pressed to see whether the page is in there.
#[test]
fn after_a_page_that_was_open_already_the_tab_from_before_is_on_again() {
    let (mut world, web) = browsing();
    change_places(&world, BROWSER);
    let done = kept(&mut world, "1", Order::Open(PLAN.into()), &drive()).unwrap();
    assert!(done.was_open);
    assert_eq!((&*web.shows(), world.front()), (PLAN, Some(BROWSER)));
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!((&*web.shows(), world.front()), (INBOX, Some(NOTES)));
    assert!(world.links().is_empty());
    all_back(&taken, &[Thing::Front]);
}

/// The Mac has not even said yet that it opens.
#[test]
fn what_opens_for_a_line_that_was_stopped_goes_back_all_the_same() {
    let mut world = world();
    let [shown, close] = window_of_chat(&world);
    world.chat_opens();
    world.mac.say_nothing();
    let (desk, brake, mut shown) = (world.desk.clone(), world.brake.clone(), Some(shown));
    world.mac.then(move || match shown.take() {
        Some(window) => {
            brake.pull();
            let desk = desk.clone();
            thread::spawn(move || {
                thread::sleep(10 * LOOK);
                comes_up(&desk, &window);
            });
        }
        None => desk.bring_forward(NOTES),
    });
    let stopped = kept(&mut world, "1", Order::Open("Chat".into()), &drive());
    assert_eq!(code(stopped), Err("interrupted"));
    let taken = take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!((world.front(), close.done()), (Some(NOTES), vec!["AXPress".into()]));
    assert!(!has_windows(&world, CHAT));
    all_back(&taken, &[Thing::Opened, Thing::Front]);
}

#[test]
fn texts_go_back_all_of_them_or_only_the_last() {
    for (lines, left) in [(&["1", "2"][..], ""), (&["2"], "Milk")] {
        let (mut world, field) = with_field(field());
        writes(&mut world, "1", "Milk");
        writes(&mut world, "2", " and bread");
        assert_eq!(value(&field), "Milk and bread");
        let taken = take_back(&mut world, lines, Mode::Background);
        assert_eq!(value(&field), left);
        assert_eq!(taken.len(), 1, "it is one field: {taken:?}");
        all_back(&taken, &[Thing::Field]);
    }
}

#[test]
fn a_list_that_stays_in_its_editor_goes_back_like_any_text() {
    let (mut world, field) = with_field(long_field());
    writes(&mut world, "1", "Milk\nBread\nEggs\n");
    assert_eq!(value(&field), "Milk\nBread\nEggs\n");
    let start = Instant::now();
    let taken = take_back(&mut world, &["1"], Mode::Background);
    assert!(start.elapsed() < NOT_LONG, "nothing comes up for a new line");
    assert_eq!(value(&field).trim(), "");
    all_back(&taken, &[Thing::Field]);
}

#[test]
fn a_message_that_has_gone_out_is_told_once_and_its_field_stays() {
    let (mut world, field) = with_field(long_field().holding("See you at six"));
    let line = "1".into();
    world.runner.keeps(Keeping { line, all: false });
    sends(&mut world, RETURN(), &drive(), says(&field, "")).unwrap();
    // They have begun another one.
    world.desk.touch();
    let _ = field.clone().holding("And bring");
    let done = field.done();
    let gone = Taken {
        lines: named(&["1"]),
        what: Thing::Other,
        became: Became::Stuck(Stays::WentOut),
    };
    assert_eq!(take_back(&mut world, &["1"], Mode::Drive), [gone]);
    assert_eq!(take_back(&mut world, &["1"], Mode::Drive), []);
    assert_eq!((&*value(&field), field.done()), ("And bring", done));
}

#[test]
fn what_nobody_can_put_back_is_told_once_for_all_such_lines() {
    let mut world = world();
    let button = button();
    world.show(from_ref(&button));
    for line in ["1", "2"] {
        let press = using(use_of(&button, Deed::Press));
        kept(&mut world, line, press, &only_notes(Mode::Background)).unwrap();
    }
    // The button is off by now, so the third line does nothing.
    let _ = button.clone().with("AXEnabled", Attribute::Flag(false));
    let press = using(use_of(&button, Deed::Press));
    let refused = kept(&mut world, "3", press, &only_notes(Mode::Background));
    assert_eq!(code(refused), Err("element_disabled"));
    let other = |taken: Vec<Taken<String>>| -> Vec<Taken<String>> {
        let others = taken.into_iter().filter(|taken| taken.what == Thing::Other);
        others.collect()
    };
    let unseen = Taken {
        lines: named(&["1", "2"]),
        what: Thing::Other,
        became: Became::Stuck(Stays::Unseen),
    };
    // Nothing comes up any more once they have pressed something.
    world.desk.touch();
    let all = ["1", "2", "3"];
    assert_eq!(other(take_back(&mut world, &all, Mode::Background)), [unseen]);
    assert_eq!(other(take_back(&mut world, &all, Mode::Background)), []);
}

/// Lines of which not all can go back, each with a world for it and the element it is about.
fn unsure() -> Vec<(&'static str, World, Arc<FakeElement>, Order, Scope)> {
    let with = |element: &Arc<FakeElement>| {
        let world = world();
        world.show(from_ref(element));
        world
    };
    let press = |keys: &[Key]| Order::Act(Action::Press(keys.to_vec()));
    let notes = || only_notes(Mode::Background);
    let button = button();
    // It does not take the keys by itself, and the hands would click on it.
    let focus = using(use_of(&button, Deed::Focus));
    let pressed = using(use_of(&button, Deed::Press));
    let terminal = world();
    terminal.desk.open_app(TERMINAL, "Terminal", "com.apple.Terminal");
    let screen = FakeElement::new("AXTextArea").of(TERMINAL).holding("$ ").writing();
    let app = FakeElement::new("AXApplication").of(TERMINAL);
    let caret = Attribute::Element(screen.clone());
    terminal.desk.describe(TERMINAL, app.with("AXFocusedUIElement", caret));
    let password = field().with("AXSubrole", Attribute::Text("AXSecureTextField".into()));
    let silent = world();
    silent.chat_opens();
    silent.show_chat();
    silent.desk.bring_forward(NOTES);
    let names = ["AXRole", "AXFocusedWindow", "AXMainWindow", "AXWindows", "AXChildren"];
    let says_nothing = names
        .iter()
        .fold(FakeElement::new("AXApplication").of(CHAT), |app, name| {
            app.silent_on(name, Unanswered::NoReply)
        });
    silent.desk.describe(CHAT, says_nothing.clone());
    vec![
        ("a button", with(&button), button.clone(), pressed, notes()),
        ("the keys for a button", with(&button), button.clone(), focus, notes()),
        (
            "a menu",
            world(),
            button.clone(),
            Order::Choose("File > Save".into()),
            drive(),
        ),
        ("a terminal", terminal, screen, Order::Act(text("ls")), drive()),
        ("a password", with(&password), password, Order::Act(text("hi")), notes()),
        ("keys", world(), button.clone(), press(&["cmd", "s"]), drive()),
        ("a Return", with(&button), button.clone(), press(&["return"]), drive()),
        ("a double click", with(&button), button, double(INSIDE), drive()),
        ("silence", silent, says_nothing, Order::Open("Chat".into()), drive()),
    ]
}

fn double(at: Point) -> Order {
    let (button, count) = (Button::Left, 2);
    Order::Act(Action::Click { at, button, count })
}

#[test]
fn where_all_has_to_go_back_nothing_is_done_that_nobody_knows() {
    for (what, mut world, element, order, scope) in unsure() {
        // Their hands are quiet.
        let _listening = world.runner.touched.listening();
        let line = "1".into();
        world.runner.keeps(Keeping { line, all: true });
        let refused = world.run(order, &scope).unwrap_err();
        assert_eq!(
            (&*refused.error, refused.at),
            ("only_after_the_end: unknown", None),
            "{what}"
        );
        assert!(world.sent.sent().is_empty() && world.mac.opened().is_empty(), "{what}");
        assert_eq!(
            (world.front(), element.done()),
            (Some(front_of(what)), vec![]),
            "{what}"
        );
        assert!(!world.runner.settles(), "{what}: the line is forgotten");
    }
}

fn front_of(what: &str) -> i32 {
    if what == "a terminal" { TERMINAL } else { NOTES }
}

#[test]
fn where_it_is_enough_to_keep_what_can_be_each_line_runs_as_always() {
    type Line = (&'static str, World, Arc<FakeElement>, Order, Scope);
    let does = |(_, mut world, _, order, scope): Line, is_kept: bool| {
        let done = match is_kept {
            true => kept(&mut world, "1", order, &scope),
            false => world.run(order, &scope),
        };
        let done = code(done).map(|done| done.opened);
        (done, world.sent.sent(), world.mac.opened())
    };
    for (line, same) in unsure().into_iter().zip(unsure()) {
        let what = line.0;
        assert_eq!(does(line, true), does(same, false), "{what}");
    }
}

#[test]
fn what_they_have_changed_since_stays_and_it_is_known_that_they_pressed_something() {
    let (mut world, field) = with_field(field());
    writes(&mut world, "1", "Milk");
    let since = |world: &World, line: &str| world.runner.was_touched_since(&named(&[line]));
    assert!(!since(&world, "1"));
    world.desk.touch();
    let _ = field.clone().holding("Milk for Ana");
    assert!(since(&world, "1") && !since(&world, "2"), "nobody knows the other one");
    let taken = take_back(&mut world, &["1"], Mode::Background);
    assert_eq!(value(&field), "Milk for Ana");
    let yours = Taken {
        lines: named(&["1"]),
        what: Thing::Field,
        became: Became::Yours,
    };
    assert_eq!(taken, [yours]);
}

/// It asked for nothing, and is not named either.
#[test]
fn what_a_line_that_is_not_kept_has_written_stays() {
    let (mut world, field) = with_field(field());
    writes(&mut world, "1", "Milk");
    world.act(text(" and bread"), &everywhere(Mode::Background)).unwrap();
    world.runner.settles();
    take_back(&mut world, &["1"], Mode::Background);
    assert_eq!(value(&field), "Milk and bread");
    assert!(!world.runner.was_touched_since(&named(&["1"])), "it was not the user");
}

#[test]
fn after_a_stop_the_rest_goes_back_when_it_is_asked_for_again() {
    let mut world = world();
    let [milk, trains] = [field(), long_field()];
    world.show(&[milk.clone(), trains.clone()]);
    for (line, field, words) in [("1", &milk, "Milk"), ("2", &trains, "At nine")] {
        let order = using(use_of(field, Deed::Type(words.into())));
        kept(&mut world, line, order, &only_notes(Mode::Background)).unwrap();
    }
    let (brake, me) = (world.brake.clone(), Arc::downgrade(&trains));
    let was_pulled = AtomicBool::new(false);
    let _ = trains.clone().meanwhile(move || {
        let done = me.upgrade().map(|field| field.done()).unwrap_or_default();
        let is_back = done.last().is_some_and(|last| last == "AXSelectedText = \"\"");
        if is_back && !was_pulled.swap(true, Ordering::Relaxed) {
            brake.pull();
        }
    });
    let taken = take_back(&mut world, &["1", "2"], Mode::Background);
    assert_eq!(
        [&milk, &trains].map(value),
        ["Milk", ""],
        "the last line goes back first"
    );
    let is_stopped = |taken: &Taken<String>| taken.became == Became::Stuck(Stays::Stopped);
    assert!(taken.iter().any(is_stopped), "{taken:?}");
    let taken = take_back(&mut world, &["1", "2"], Mode::Background);
    assert_eq!([&milk, &trains].map(value), ["", ""]);
    all_back(&taken, &[Thing::Field]);
}

#[test]
fn nobody_knows_a_line_after_ten_minutes_or_in_another_session() {
    type Forget = fn(&mut World);
    let ten_minutes: Forget = |world| {
        let later = Instant::now() + Duration::from_secs(601);
        world.runner.keeper.as_mut().unwrap().forgets(later);
    };
    let another_session: Forget = |world| world.runner.keeps_nothing();
    for forget in [ten_minutes, another_session] {
        let (mut world, field) = with_field(field());
        writes(&mut world, "1", "Milk");
        forget(&mut world);
        world.desk.touch();
        assert!(!world.runner.was_touched_since(&named(&["1"])));
        assert_eq!(take_back(&mut world, &["1"], Mode::Background), []);
        assert_eq!(value(&field), "Milk");
    }
}

#[test]
fn the_next_line_goes_on_in_the_app_that_it_would_have_gone_to() {
    let (mut world, field) = with_field(field());
    world.show_chat();
    let behind = everywhere(Mode::Background);
    let milk = Order::Act(text("Milk"));
    kept(&mut world, "1", milk, &only_notes(Mode::Background)).unwrap();
    world.act(Action::Move(OUTSIDE), &behind).unwrap();
    take_back(&mut world, &["1"], Mode::Background);
    assert_eq!(value(&field), "");
    world.sent.sent();
    world.act(Action::Press(vec!["tab"]), &behind).unwrap();
    assert_eq!(world.keys(), [("tab", To::Process(CHAT))]);
}

#[test]
fn a_dry_run_and_guide_keep_nothing_and_put_nothing_back() {
    for mode in [Mode::DryRun, Mode::Guide] {
        let (mut world, field) = with_field(field());
        let _ = kept(&mut world, "1", Order::Act(text("Milk")), &everywhere(mode));
        assert!(!world.runner.settles(), "{mode:?}");
        writes(&mut world, "2", "Bread");
        assert_eq!(take_back(&mut world, &["2"], mode), [], "{mode:?}");
        assert_eq!(value(&field), "Bread", "{mode:?}");
    }
}

/// With shift, the keys for one tab close its whole window.
#[test]
fn what_is_held_goes_up_before_anything_goes_back() {
    let mut world = world();
    world.act(Action::Hold("shift"), &drive()).unwrap();
    world.sent.sent();
    take_back(&mut world, &["1"], Mode::Drive);
    assert_eq!(world.sent.sent(), [(Input::KeyUp("shift"), To::System)]);
    assert!(world.runner.held().is_empty());
}

/// What is kept before an order, in words.
fn before(world: &mut World, order: &Order, scope: &Scope) -> String {
    let ticket = world.brake.ticket();
    let mac = OnMac {
        runner: &mut world.runner,
        ticket: &ticket,
        mode: scope.mode,
        only_looks: true,
    };
    let Some(before) = mac.before(order, scope, false) else {
        return "nothing".into();
    };
    let name = |one: &One| match one {
        One::Front => "front",
        One::Shown(app) if app.pid == NOTES => "shown",
        One::Shown(_) => "shown in another",
        One::Keys(_) => "keys",
        One::Page { .. } => "page",
        One::Text { .. } => "text",
        One::Place { .. } => "place",
        One::App(_) | One::Window { .. } | One::Tab { .. } => "what came up",
    };
    let mut told: Vec<&str> = before.things.iter().map(name).collect();
    // The app of the order can be the one in front.
    told.dedup();
    told.extend(before.comes_up_in.map(|_| "comes up"));
    told.extend(before.is_more.then_some("and more"));
    told.join(", ")
}

const UNKNOWN: &str = "front, shown, comes up, and more";

#[test]
fn each_order_has_its_things() {
    let act = |action: Action| (Order::Act(action), drive());
    let mut world = world();
    world.show(&[field()]);
    for ((order, scope), things) in [
        (act(Action::Move(INSIDE)), "nothing"),
        ((Order::Read(NEWS.into()), drive()), "nothing"),
        ((Order::HasRead, drive()), "nothing"),
        ((Order::Open("Chat".into()), drive()), "front"),
        ((Order::Tab(Tab::Named("audio".into())), drive()), "front"),
        (act(text("Milk")), "text"),
        (act(text("Milk\nBread")), "front, shown, text, and more"),
        (act(text("Milk\tBread")), "front, shown, text, comes up, and more"),
        (act(Action::Press(vec!["return"])), "front, shown, text, and more"),
        (act(Action::Press(vec!["cmd", "enter"])), "front, shown, text, and more"),
        // There they move the caret.
        (act(Action::Press(vec!["pagedown"])), UNKNOWN),
        (act(Action::Press(vec!["cmd", "n"])), "shown, keys, comes up"),
        (act(Action::Press(vec!["cmd", "s"])), UNKNOWN),
        (act(Action::Hold("shift")), UNKNOWN),
        ((Order::Copy(PNG.into()), drive()), UNKNOWN),
        ((Order::Cancel { any: false }, drive()), UNKNOWN),
    ] {
        assert_eq!(before(&mut world, &order, &scope), things);
    }
    // Who may use one app asks no other.
    world.desk.bring_forward(CHAT);
    let save = Order::Act(Action::Press(vec!["cmd", "s"]));
    assert_eq!(before(&mut world, &save, &only_notes(Mode::Background)), UNKNOWN);
    world.act(Action::Hold("cmd"), &only_notes(Mode::Background)).unwrap();
    let hi = Order::Act(text("hi"));
    let held = before(&mut world, &hi, &only_notes(Mode::Background));
    assert_eq!(held, "front, shown, text, comes up, and more", "with cmd it is no text");
}

#[test]
fn an_element_says_what_a_press_on_it_changes() {
    const GOES_THERE: &str = "front, shown, keys";
    let area = Rect::new(140.0, 140.0, 100.0, 20.0);
    let placed = |role: &str| FakeElement::new(role).of(NOTES).placed(area);
    let subrole = |name: &str| Attribute::Text(name.into());
    let password = field().with("AXSubrole", subrole("AXSecureTextField"));
    let named = placed("AXRadioButton").with("AXSubrole", subrole("AXTabButton"));
    let tab = placed("AXRadioButton");
    let its_bar = FakeElement::new("AXTabGroup").of(NOTES).around(from_ref(&tab));
    let words = placed("AXStaticText");
    let link = placed("AXLink").with("AXWindow", Attribute::Element(window("News", &[])));
    let link = link.around(from_ref(&words));
    // Inside of another element, or by itself.
    for (what, element, around, is_browser, things) in [
        ("a field", field(), None, false, GOES_THERE),
        ("a password", password, None, false, UNKNOWN),
        ("a tab", tab, Some(its_bar), false, "front, shown"),
        ("a tab that says so", named, None, false, "front, shown"),
        ("a choice", placed("AXRadioButton"), None, false, UNKNOWN),
        ("a link", link.clone(), None, true, "front, shown, page, comes up"),
        (
            "the words of a link",
            words,
            Some(link.clone()),
            true,
            "front, shown, page, comes up",
        ),
        ("a link of another app", link, None, false, UNKNOWN),
        ("a button", button(), None, false, UNKNOWN),
    ] {
        let mut world = world();
        world.show(from_ref(around.as_ref().unwrap_or(&element)));
        if is_browser {
            world.mac.browses_with("/Applications/Notes.app");
        }
        let press = using(use_of(&element, Deed::Press));
        assert_eq!(before(&mut world, &press, &only_notes(Mode::Drive)), things, "{what}");
        let click = Order::Act(click(INSIDE));
        assert_eq!(before(&mut world, &click, &drive()), things, "a click on {what}");
    }
    let (mut world, field) = with_field(field());
    for (deed, things) in [
        (Deed::Focus, GOES_THERE),
        (Deed::Type("Milk".into()), "front, shown, keys, text"),
        (Deed::Type("Milk\n".into()), "front, shown, text, and more"),
    ] {
        let order = using(use_of(&field, deed));
        assert_eq!(before(&mut world, &order, &only_notes(Mode::Drive)), things);
    }
}

#[test]
fn keys_that_lead_somewhere_do_so_only_in_some_apps() {
    for (is_browser, keys, things) in [
        (true, &["cmd", "2"][..], "shown"),
        (true, &["control", "tab"], "shown"),
        (true, &["cmd", "l"], "keys"),
        (true, &["cmd", "t"], "shown, keys, comes up"),
        (false, &["cmd", "2"], UNKNOWN),
        (false, &["cmd", "l"], UNKNOWN),
        (false, &["cmd", "t"], "shown, keys, comes up"),
    ] {
        let mut world = world();
        if is_browser {
            world.mac.browses_with("/Applications/Notes.app");
        }
        let order = Order::Act(Action::Press(keys.to_vec()));
        assert_eq!(before(&mut world, &order, &drive()), things, "{is_browser} {keys:?}");
    }
    let mut world = world();
    world.desk.open_app(TERMINAL, "Terminal", "com.apple.Terminal");
    for (keys, things) in [
        (["cmd", "2"], "shown in another"),
        // It clears what is there.
        (["cmd", "l"], "front, shown in another, comes up, and more"),
    ] {
        let order = Order::Act(Action::Press(keys.to_vec()));
        assert_eq!(before(&mut world, &order, &drive()), things, "{keys:?}");
    }
}

#[test]
fn a_place_is_kept_where_something_scrolls() {
    let by = |at| Action::Scroll {
        at,
        by: (0.0, 120.0),
        reach: None,
    };
    let area = Rect::new(110.0, 140.0, 380.0, 200.0);
    let page = FakeElement::new("AXScrollArea").of(NOTES).placed(area);
    let middle_of_the_screen = Point::new(720.0, 450.0);
    for (action, things) in [
        (by(INSIDE), "place"),
        // It means the app in front, which is beside that.
        (by(middle_of_the_screen), "place"),
        (Action::Press(vec!["pagedown"]), "place"),
        (Action::Press(vec!["home"]), "place"),
        (Action::Press(vec!["shift", "pagedown"]), UNKNOWN),
    ] {
        let mut world = world();
        world.show(from_ref(&page));
        let order = Order::Act(action);
        assert_eq!(before(&mut world, &order, &drive()), things);
        world.show(&[button()]);
        assert_eq!(before(&mut world, &order, &drive()), UNKNOWN, "nothing scrolls there");
    }
}
