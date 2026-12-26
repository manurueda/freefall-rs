//! What was in front of the user comes back: the app, its window, the tab, the page,
//! and what had the keys.

use std::slice::from_ref;
use std::sync::{Mutex, Weak};

use dardo_undo::{Computer, Look, Stays};

use super::again::{BROWSER, INBOX, NEWS, PLAN, Web, browsing};
use super::cancels::{button as answer, once_told};
use super::tab::{bar, has, window};
use super::*;
use crate::runner::undo::{OnMac, One, Same, State};
use crate::tabs::{shown_by, tabs_in};

/// Longer than an app has to say how something is.
const LATE: Duration = Duration::from_millis(200);
/// The keys that go down and up again for the way back.
const EVENTS: usize = 4;
/// Where the window of Notes is.
const HERE: Rect = Rect::new(100.0, 100.0, 400.0, 300.0);

fn on<T>(world: &mut World, mode: Mode, only_looks: bool, does: impl FnOnce(&mut OnMac) -> T) -> T {
    let (runner, ticket) = (&mut world.runner, &world.brake.ticket());
    does(&mut OnMac {
        runner,
        ticket,
        mode,
        only_looks,
    })
}

fn look(world: &mut World, one: &One) -> Look<State> {
    on(world, Mode::Drive, false, |mac| mac.look(one))
}

fn put(world: &mut World, one: &One, before: &Look<State>) -> Result<(), Stays> {
    on(world, Mode::Drive, false, |mac| mac.put(one, before))
}

fn app(world: &World, pid: i32) -> Process {
    world.desk.process(pid).unwrap()
}

#[test]
fn the_app_from_before_is_in_front_again() {
    let mut world = world();
    let before = look(&mut world, &One::Front);
    world.show_chat();
    assert!(look(&mut world, &One::Front) != before);
    let desk = world.desk.clone();
    world.mac.then(move || desk.bring_forward(NOTES));
    assert_eq!(put(&mut world, &One::Front, &before), Ok(()));
    assert!(look(&mut world, &One::Front) == before);
    let notes = Opening::Place(Place::App("/Applications/Notes.app".into()));
    assert_eq!(world.mac.opened(), [(notes, true)]);
    assert_eq!(put(&mut world, &One::Front, &before), Ok(()));
    assert_eq!(world.mac.opened(), [], "it is there already");
}

#[test]
fn an_app_without_a_window_comes_and_opens_none() {
    let mut world = world();
    world.desk.bring_forward(CHAT);
    let before = look(&mut world, &One::Front);
    world.desk.bring_forward(NOTES);
    let chat = FakeElement::new("AXApplication").of(CHAT).taking(&["AXFrontmost"]);
    world.desk.describe(CHAT, chat.clone());
    let desk = world.desk.clone();
    once_told(&chat, move || desk.bring_forward(CHAT));
    assert_eq!(put(&mut world, &One::Front, &before), Ok(()));
    assert_eq!((world.front(), world.mac.opened()), (Some(CHAT), vec![]));
    assert_eq!(chat.done(), ["AXFrontmost = true"]);
}

#[test]
fn an_app_that_has_ended_is_gone_also_when_it_runs_again() {
    let mut world = world();
    let before = look(&mut world, &One::Front);
    world.desk.quit(NOTES);
    assert_eq!(put(&mut world, &One::Front, &before), Err(Stays::IsGone));
    world.desk.open_app(NOTES, "Notes", "org.example.notes");
    assert!(look(&mut world, &One::Front) != before);
    assert_eq!(put(&mut world, &One::Front, &before), Err(Stays::IsGone));
    assert_eq!(world.mac.opened(), []);
}

#[test]
fn dardo_itself_is_nobodys_app_in_front() {
    let mut world = world();
    world.desk.open_app(own(), "Dardo", "org.example.dardo");
    assert!(look(&mut world, &One::Front) == Look::Silent);
    world.desk.quit(own());
    assert!(look(&mut world, &One::Front) == Look::Silent, "and nobody is none");
}

#[test]
fn nothing_comes_to_the_front_in_the_background_or_after_a_stop() {
    let mut world = world();
    let before = look(&mut world, &One::Front);
    world.show_chat();
    let behind = on(&mut world, Mode::Background, false, |mac| mac.put(&One::Front, &before));
    assert_eq!((behind, world.mac.opened()), (Err(Stays::DidNotWork), vec![]));
    let brake = world.brake.clone();
    world.mac.then(move || brake.pull());
    assert_eq!(put(&mut world, &One::Front, &before), Err(Stays::Stopped));
    assert_eq!((world.front(), world.mac.opened().len()), (Some(CHAT), 1));
}

/// Of these fields of Notes the first one has the keys, unless only another was told to
/// take them.
fn with_fields() -> (World, [Arc<FakeElement>; 2], One) {
    let (world, fields) = (world(), [field(), long_field()]);
    let notes = FakeElement::new("AXApplication").of(NOTES).around(&fields);
    let (me, all) = (Arc::downgrade(&notes), fields.clone());
    let notes = notes.meanwhile(move || {
        let told = all.iter().find(|field| !field.done().is_empty());
        let has_them: Handle = told.unwrap_or(&all[0]).clone();
        let notes = me.upgrade().unwrap();
        let _ = notes.with("AXFocusedUIElement", Attribute::Element(has_them));
    });
    world.desk.describe(NOTES, notes);
    let keys = One::Keys(app(&world, NOTES));
    (world, fields, keys)
}

#[test]
fn the_keys_go_back_to_the_field_they_were_in() {
    let (mut world, [to, words], keys) = with_fields();
    let before = look(&mut world, &keys);
    assert!(words.set("AXFocused", Attribute::Flag(true)));
    assert!(look(&mut world, &keys) != before);
    assert_eq!(put(&mut world, &keys, &before), Ok(()));
    assert!(look(&mut world, &keys) == before);
    assert_eq!((to.done().len(), words.done().len()), (1, 1));
    let next = world.runner.field.clone().unwrap();
    assert!(next.is(&*to), "the next text goes there");
}

#[test]
fn a_field_that_is_gone_or_stays_without_the_keys_gets_no_text() {
    let (mut world, [to, words], keys) = with_fields();
    let before = look(&mut world, &keys);
    // Whatever anybody tells it.
    world.show(&[to.clone(), words]);
    assert_eq!(put(&mut world, &keys, &before), Err(Stays::DidNotWork));
    assert!(world.runner.field.is_none());
    to.forget();
    assert_eq!(put(&mut world, &keys, &before), Err(Stays::IsGone));
}

#[test]
fn an_app_that_does_not_say_what_has_the_keys_is_silent() {
    let mut world = world();
    let keys = One::Keys(app(&world, NOTES));
    let notes = || FakeElement::new("AXApplication").of(NOTES);
    let mut says = |told: Arc<FakeElement>| {
        world.desk.describe(NOTES, told);
        look(&mut world, &keys)
    };
    assert!(says(notes()) == Look::Is(State::Keys(None)), "nothing has them");
    for why in [Unanswered::NoReply, Unanswered::NotAllowed] {
        assert!(says(notes().silent_on("AXFocusedUIElement", why)) == Look::Silent);
    }
    assert!(says(notes().meanwhile(|| thread::sleep(LATE))) == Look::Silent);
    world.desk.quit(NOTES);
    assert!(look(&mut world, &keys) == Look::Gone);
}

#[test]
fn after_a_stop_no_field_is_told_to_take_the_keys() {
    let (mut world, [to, _], keys) = with_fields();
    let before = look(&mut world, &keys);
    stops_at(1, &to, world.brake.clone());
    assert_eq!(put(&mut world, &keys, &before), Err(Stays::Stopped));
    assert!(to.done().is_empty());
}

/// Notes has a window with two tabs, of which the first is on, before another one.
fn two_windows() -> (World, [Arc<FakeElement>; 2], Vec<Arc<FakeElement>>, One) {
    let world = world();
    let (bar, tabs) = bar(&["Inbox", "Trains"], 0);
    let windows = [window("Inbox", &[bar]), window("Plan", &[])];
    has(&world, NOTES, &windows);
    let shown = One::Shown(app(&world, NOTES));
    (world, windows, tabs, shown)
}

/// Somebody goes to the other tab, and then to the other window.
fn goes_on([_, plan]: &[Arc<FakeElement>; 2], tabs: &[Arc<FakeElement>]) {
    assert!(tabs[1].perform("AXPress") && plan.set("AXMain", Attribute::Flag(true)));
}

#[test]
fn the_window_and_the_tab_from_before_come_back() {
    // What an app behind has does not come over what is in front.
    for (front, raised) in [(NOTES, &["AXRaise"][..]), (CHAT, &[])] {
        let (mut world, windows, tabs, shown) = two_windows();
        let before = look(&mut world, &shown);
        goes_on(&windows, &tabs);
        world.desk.bring_forward(front);
        assert!(look(&mut world, &shown) != before);
        let mail = windows[0].clone().with("AXMinimized", Attribute::Flag(true));
        assert_eq!(put(&mut world, &shown, &before), Ok(()));
        assert!(look(&mut world, &shown) == before);
        let steps = [&["AXMinimized = false", "AXMain = true"][..], raised].concat();
        assert_eq!(mail.done(), steps);
        assert_eq!(tabs[0].done(), ["AXPress"]);
        assert_eq!((world.front(), world.mac.opened()), (Some(front), vec![]));
        assert_eq!(world.runner.app(), None, "the next line goes on where it would have");
    }
}

#[test]
fn a_new_title_is_no_other_tab_and_a_new_bar_has_the_same_ones() {
    let (mut world, [mail, _], tabs, shown) = two_windows();
    let before = look(&mut world, &shown);
    let _ = (mail.clone().titled("Inbox (4)"), tabs[0].clone().titled("Inbox (4)"));
    assert!(look(&mut world, &shown) == before);
    let _ = mail.clone().around(&[bar(&["Inbox", "Trains"], 1).0]);
    assert!(look(&mut world, &shown) != before);
    assert_eq!(put(&mut world, &shown, &before), Ok(()));
    assert!(look(&mut world, &shown) == before);
}

#[test]
fn a_tab_that_another_took_the_place_of_is_not_taken_for_it() {
    let (mut world, [mail, _], _, shown) = two_windows();
    let before = look(&mut world, &shown);
    let (bar, tabs) = bar(&["Rivers", "Trains"], 1);
    let _ = mail.clone().around(&[bar]);
    assert_eq!(put(&mut world, &shown, &before), Err(Stays::IsGone));
    assert!(mail.done().is_empty() && tabs[0].done().is_empty());
}

#[test]
fn a_bar_that_comes_late_is_silence_and_not_no_tabs() {
    let mut world = world();
    let shown = One::Shown(app(&world, NOTES));
    let mut says = |inside: &[Arc<FakeElement>]| {
        has(&world, NOTES, &[window("Inbox", inside)]);
        look(&mut world, &shown)
    };
    assert!(matches!(says(&[]), Look::Is(State::Shown(now)) if now.tab.is_none()));
    let late = bar(&["Inbox"], 0).0.meanwhile(|| thread::sleep(LATE));
    assert!(says(&[late]) == Look::Silent);
    let unknown = FakeElement::new("AXRadioButton").titled("Inbox");
    let unknown = FakeElement::new("AXTabGroup").around(&[unknown]);
    assert!(says(&[unknown]) == Look::Silent, "nobody says which one is on");
    let notes = FakeElement::new("AXApplication").of(NOTES);
    world.desk.describe(NOTES, notes.clone());
    assert!(look(&mut world, &shown) == Look::Gone, "it has no window");
    let notes = notes.meanwhile(|| thread::sleep(LATE));
    assert!(look(&mut world, &shown) == Look::Silent, "it says so too late");
    let _ = notes.meanwhile(|| {}).silent_on("AXFocusedWindow", Unanswered::NoReply);
    assert!(look(&mut world, &shown) == Look::Silent);
}

#[test]
fn after_a_stop_neither_the_window_nor_the_tab_is_told_anything() {
    for answer in 1.. {
        let (mut world, windows, tabs, shown) = two_windows();
        let before = look(&mut world, &shown);
        goes_on(&windows, &tabs);
        let by_then = stops_at(answer, &windows[0], world.brake.clone());
        let done = put(&mut world, &shown, &before);
        let Some(by_then) = by_then.get() else {
            assert!(done.is_ok() && answer > 1);
            break;
        };
        assert_eq!(&windows[0].done(), by_then, "answer {answer}");
        if by_then.is_empty() {
            assert_eq!((done, tabs[0].done()), (Err(Stays::Stopped), vec![]), "answer {answer}");
        }
    }
}

/// Notes with the tabs of macOS: each is a window with a number and a bar of its own.
/// Only the one that is on is on the screens, and the others say nothing.
struct Apart {
    desk: Arc<FakeDesk>,
    app: Weak<FakeElement>,
    /// Their names, and the numbers of their windows.
    tabs: Vec<(&'static str, u32)>,
    window: Arc<FakeElement>,
    buttons: Vec<Arc<FakeElement>>,
}

impl Apart {
    /// The first one is on.
    fn of(world: &World, tabs: &[(&'static str, u32)]) -> Arc<Mutex<Apart>> {
        let app = FakeElement::new("AXApplication").of(NOTES);
        let apart = Arc::new(Mutex::new(Apart {
            desk: world.desk.clone(),
            app: Arc::downgrade(&app),
            tabs: tabs.to_vec(),
            window: window("", &[]),
            buttons: vec![],
        }));
        apart.lock().unwrap().goes_to(0);
        let hears = apart.clone();
        let app = app.meanwhile(move || {
            let mut apart = hears.lock().unwrap();
            if let Some(pressed) = apart.buttons.iter().position(|button| !button.done().is_empty()) {
                apart.goes_to(pressed);
            }
        });
        world.desk.describe(NOTES, app);
        apart
    }

    fn goes_to(&mut self, on: usize) {
        self.window.forget();
        self.buttons.iter().for_each(|button| button.forget());
        let mut shown = self.desk.windows();
        shown.retain(|window| window.pid == NOTES);
        shown.iter().for_each(|window| self.desk.close_window(window.id));
        let names: Vec<&str> = self.tabs.iter().map(|(name, _)| *name).collect();
        let (bar, buttons) = bar(&names, on);
        self.buttons = buttons;
        self.window = window(names[on], &[bar]).placed(HERE);
        self.desk.open_window(self.tabs[on].1, NOTES, HERE);
        let notes = self.app.upgrade().unwrap();
        let _ = notes.with("AXMainWindow", Attribute::Element(self.window.clone()));
    }
}

#[test]
fn a_tab_with_a_window_of_its_own_comes_back_by_the_number_of_that() {
    let mut world = world();
    let shown = One::Shown(app(&world, NOTES));
    let apart = Apart::of(&world, &[("ana", 1), ("vim", 21)]);
    let before = look(&mut world, &shown);
    apart.lock().unwrap().goes_to(1);
    let after = look(&mut world, &shown);
    assert!(after != before);
    assert_eq!(put(&mut world, &shown, &before), Ok(()));
    assert!(look(&mut world, &shown) == before);
    // It closes, and another one of its name comes to its place.
    apart.lock().unwrap().tabs[0].1 = 31;
    apart.lock().unwrap().goes_to(1);
    assert_eq!(put(&mut world, &shown, &before), Err(Stays::DidNotWork));
    assert!(look(&mut world, &shown) == after, "the one that was on is on again");
    apart.lock().unwrap().tabs.push(("zsh", 41));
    apart.lock().unwrap().goes_to(1);
    assert_eq!(
        put(&mut world, &shown, &before),
        Err(Stays::IsGone),
        "nobody knows its place"
    );
}

/// With the tabs of macOS it comes with the second one.
#[test]
fn a_window_that_gets_a_bar_shows_the_same_as_before() {
    let mut world = world();
    let shown = One::Shown(app(&world, NOTES));
    let notes = window("ana", &[]).placed(HERE);
    has(&world, NOTES, from_ref(&notes));
    let before = look(&mut world, &shown);
    let notes = notes.around(&[bar(&["ana", "vim"], 0).0]);
    assert!(look(&mut world, &shown) == before);
    let _ = notes.placed(WINDOW);
    assert!(look(&mut world, &shown) != before, "nobody knows its number");
}

/// The page in that tab of the browser.
fn page_in(world: &World, nth: usize) -> One {
    let window = shown_by(&world.desk.elements(BROWSER)).unwrap();
    let mut tabs = tabs_in(&window, Instant::now() + Duration::from_secs(60));
    One::Page {
        app: app(world, BROWSER),
        window: Same(window),
        tab: Some(Same(tabs.remove(nth).button)),
    }
}

/// That app is in front, and the news have come where the mail was in the browser.
fn news_for_mail(front: i32) -> (World, Arc<Web>, One, Look<State>) {
    let (mut world, web) = browsing();
    world.desk.bring_forward(front);
    let page = page_in(&world, 0);
    let before = look(&mut world, &page);
    web.goes_to(0, NEWS);
    assert!(look(&mut world, &page) != before);
    (world, web, page, before)
}

/// The browser has this page once it has heard the keys.
fn goes_by_the_keys(world: &World, web: &Arc<Web>, address: &'static str) {
    let web = web.clone();
    world.sent.after(EVENTS, move || web.goes_to(0, address));
}

#[test]
fn a_page_goes_back_by_the_keys() {
    for front in [BROWSER, NOTES] {
        let (mut world, web, page, before) = news_for_mail(front);
        goes_by_the_keys(&world, &web, INBOX);
        assert_eq!(put(&mut world, &page, &before), Ok(()));
        assert!(look(&mut world, &page) == before);
        let there = To::Process(BROWSER);
        assert_eq!(world.keys(), [("cmd", there), ("[", there)]);
        assert_eq!((world.front(), world.mac.opened()), (Some(front), vec![]));
        assert_eq!((web.field.done(), world.runner.app()), (vec![], None));
        assert_eq!(put(&mut world, &page, &before), Ok(()));
        assert_eq!(world.keys(), [], "once more would be too far");
    }
    // Another tab is on by now. The one that goes back stays on.
    let (mut world, web, page, before) = news_for_mail(NOTES);
    web.goes_to(1, PLAN);
    goes_by_the_keys(&world, &web, INBOX);
    assert_eq!(put(&mut world, &page, &before), Ok(()));
    assert_eq!((web.pressed(), &*web.shows()), (vec![1, 0], INBOX));
}

#[test]
fn a_page_is_the_same_however_its_address_is_written() {
    let (mut world, web) = browsing();
    let page = page_in(&world, 0);
    let mut says = |address: &str| {
        web.goes_to(0, address);
        look(&mut world, &page)
    };
    let [trains, tomorrow] = ["https://example.com/trains", "https://example.com/trains?day=2"].map(&mut says);
    assert!(trains == tomorrow, "one of them can say more");
    assert!(tomorrow == trains, "whichever that is");
    assert!(says("http://www.example.com/trains/#north") == trains);
    assert!(says("https://example.com/rivers") != trains);
    assert!(says("about:blank") == says("about:blank"), "it is no page of the web");
}

#[test]
fn a_page_that_does_not_come_by_the_keys_gets_its_address_into_the_field() {
    // Nothing happens, or another page comes.
    for comes in [NEWS, PLAN] {
        let (mut world, web, page, before) = news_for_mail(BROWSER);
        goes_by_the_keys(&world, &web, comes);
        let field = web.field.clone().doing(&["AXConfirm"]);
        assert_eq!(put(&mut world, &page, &before), Ok(()));
        assert!(look(&mut world, &page) == before);
        let link = format!("AXValue = {INBOX:?}");
        assert_eq!(field.done(), ["AXFocused = true", &link, "AXConfirm"]);
    }
}

#[test]
fn while_the_user_writes_in_the_field_the_page_stays() {
    let (mut world, web, page, before) = news_for_mail(BROWSER);
    assert!(web.field.set("AXValue", Attribute::Text("river ba".into())));
    assert_eq!(put(&mut world, &page, &before), Err(Stays::DidNotWork));
    assert_eq!((&*web.shows(), web.field.done().len()), (NEWS, 1));
}

#[test]
fn only_in_front_does_an_address_go_into_the_field() {
    for (front, mode) in [(NOTES, Mode::Drive), (BROWSER, Mode::Background)] {
        let (mut world, web, page, before) = news_for_mail(front);
        let done = on(&mut world, mode, false, |mac| mac.put(&page, &before));
        assert_eq!((done, &*web.shows()), (Err(Stays::DidNotWork), NEWS));
        assert_eq!((web.field.done(), world.keys().len()), (vec![], 2));
        assert_eq!((world.front(), world.mac.opened()), (Some(front), vec![]));
    }
}

#[test]
fn the_look_at_a_page_that_is_not_on_leaves_the_tab_on_that_was_on() {
    for (late, comes) in [(0, true), (3, true), (usize::MAX, false)] {
        let (mut world, web) = browsing();
        let [mail, plan] = [0, 1].map(|nth| page_in(&world, nth));
        let before = look(&mut world, &mail);
        let only_looks = on(&mut world, Mode::Drive, true, |mac| mac.look(&plan));
        assert!(only_looks == Look::Silent && web.pressed() == [0, 0]);
        web.inside().late = late;
        match look(&mut world, &plan) {
            Look::Is(State::Page(page)) => assert_eq!((comes, &*page.0), (true, PLAN)),
            told => assert!(!comes && told == Look::Silent),
        }
        assert!(look(&mut world, &mail) == before, "and its window says so again");
        assert_eq!((web.pressed(), &*web.shows()), (vec![1, 1], INBOX));
    }
}

#[test]
fn no_key_goes_out_for_a_tab_that_is_gone_or_that_nobody_knows() {
    let (mut world, web, page, before) = news_for_mail(BROWSER);
    let One::Page { app, window, .. } = page.clone() else {
        unreachable!()
    };
    let unnamed = One::Page { app, window, tab: None };
    assert!(look(&mut world, &unnamed) == Look::Silent);
    assert_eq!(put(&mut world, &unnamed, &before), Err(Stays::DidNotWork));
    web.closes(0);
    assert!(look(&mut world, &page) == Look::Gone);
    assert_eq!(put(&mut world, &page, &before), Err(Stays::IsGone));
    assert_eq!((world.keys(), web.field.done()), (vec![], vec![]));
}

/// Whether to leave it, with something written in it.
#[test]
fn a_page_that_asks_first_stays_and_hears_a_no() {
    for is_behind in [false, true] {
        let mut world = world();
        if is_behind {
            world.show_chat();
        }
        let of = |address: &str| Attribute::Text(address.into());
        let shown = window("Trains", &[]).with("AXDocument", of(INBOX));
        has(&world, NOTES, from_ref(&shown));
        let page = One::Page {
            app: app(&world, NOTES),
            window: Same(shown.clone()),
            tab: None,
        };
        let before = look(&mut world, &page);
        let shown = shown.with("AXDocument", of(NEWS));
        let no = answer("Cancel");
        let question = FakeElement::new("AXSheet").around(from_ref(&no));
        let question = question.with("AXCancelButton", Attribute::Element(no.clone()));
        let asked = question.clone();
        once_told(&no, move || asked.forget());
        world
            .sent
            .after(EVENTS, move || drop(shown.clone().around(from_ref(&question))));
        assert_eq!(
            put(&mut world, &page, &before),
            Err(Stays::AppAsks),
            "behind: {is_behind}"
        );
        assert_eq!((no.done(), world.keys().len()), (vec!["AXPress".to_owned()], 2));
    }
}

#[test]
fn after_a_stop_no_address_goes_into_the_field() {
    for (events, keys) in [(1, 1), (EVENTS, 2)] {
        let (mut world, web, page, before) = news_for_mail(BROWSER);
        let brake = world.brake.clone();
        world.sent.after(events, move || brake.pull());
        assert_eq!(put(&mut world, &page, &before), Err(Stays::Stopped));
        assert_eq!((world.keys().len(), web.field.done()), (keys, vec![]));
        assert!(world.runner.held().is_empty());
    }
}
