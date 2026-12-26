//! What came up with a line: which thing that is, whether it is there, and how it closes.

use std::slice;
use std::sync::Mutex;

use dardo_system::{Answer, App, Display};
use dardo_undo::{Computer, Look, Stays};

use super::cancels::{button, once_told};
use super::tab::{bar, has, window};
use super::*;
use crate::runner::undo::{OnMac, One, Same, State};

const MUSIC: i32 = 700;
/// Where Notes has its window, and a place beside it.
const LEFT: Rect = Rect::new(100.0, 100.0, 400.0, 300.0);
const RIGHT: Rect = Rect::new(600.0, 100.0, 400.0, 300.0);
const CMD_W: [(Key, To); 2] = [("cmd", To::Process(NOTES)), ("w", To::Process(NOTES))];
/// They go down and up again.
const EVENTS: usize = 4;
const SOON: Duration = Duration::from_millis(80);
/// Longer than anybody waits for the tabs of an app.
const LATE: Duration = Duration::from_millis(160);

/// The numbers of windows on no screen: in the Dock, on another desktop, behind another tab.
type Hidden = Arc<Mutex<Vec<u32>>>;

struct WithHidden(Arc<FakeDesk>, Hidden);

impl Desk for WithHidden {
    fn numbers(&self) -> Vec<u32> {
        [self.0.numbers(), self.1.lock().unwrap().clone()].concat()
    }

    fn displays(&self) -> Vec<Display> {
        self.0.displays()
    }

    fn pointer(&self) -> Point {
        self.0.pointer()
    }

    fn windows(&self) -> Vec<Window> {
        self.0.windows()
    }

    fn hit(&self, at: Point) -> Option<u32> {
        self.0.hit(at)
    }

    fn in_menu_bar(&self, at: Point) -> Option<i32> {
        self.0.in_menu_bar(at)
    }

    fn apps(&self) -> Vec<App> {
        self.0.apps()
    }

    fn active(&self) -> Option<App> {
        self.0.active()
    }

    fn typing(&self) -> Answer<i32> {
        self.0.typing()
    }

    fn types_in_secret(&self) -> bool {
        self.0.types_in_secret()
    }

    fn touches(&self) -> u32 {
        self.0.touches()
    }

    fn process(&self, pid: i32) -> Option<Process> {
        self.0.process(pid)
    }

    fn elements(&self, pid: i32) -> Handle {
        self.0.elements(pid)
    }
}

/// A window of Notes, and the button that closes it.
struct Shown {
    number: u32,
    area: Rect,
    element: Arc<FakeElement>,
    close: Arc<FakeElement>,
}

fn shown(number: u32, area: Rect, inside: &[Arc<FakeElement>]) -> Shown {
    let close = button("");
    let element = window("Notes", inside).placed(area);
    let element = element.with("AXCloseButton", Attribute::Element(close.clone()));
    Shown {
        number,
        area,
        element,
        close,
    }
}

/// Notes is in front, and somebody keeps what comes up in it.
struct Scene {
    world: World,
    hidden: Hidden,
    notes: Process,
}

impl Scene {
    fn new() -> Scene {
        let (world, hidden) = (world(), Hidden::default());
        let runner = Runner::new(
            Arc::new(WithHidden(world.desk.clone(), hidden.clone())),
            world.own.clone(),
            Box::new(world.sent.clone()),
            Box::new(world.mac.clone()),
        );
        let notes = world.desk.process(NOTES).unwrap();
        let world = World { runner, ..world };
        Scene { world, hidden, notes }
    }

    /// Notes has these windows now, the front one first.
    fn shows(&self, windows: &[&Shown]) -> Arc<FakeElement> {
        let desk = &self.world.desk;
        let old = desk.windows().into_iter().filter(|window| window.pid == NOTES);
        old.for_each(|window| desk.close_window(window.id));
        for Shown { number, area, .. } in windows.iter().rev() {
            desk.open_window(*number, NOTES, *area);
        }
        let elements: Vec<_> = windows.iter().map(|shown| shown.element.clone()).collect();
        has(&self.world, NOTES, &elements)
    }

    fn undo<T>(&mut self, does: impl FnOnce(&mut OnMac) -> T) -> T {
        let ticket = self.world.brake.ticket();
        does(&mut OnMac {
            runner: &mut self.world.runner,
            ticket: &ticket,
            mode: Mode::Drive,
            only_looks: false,
        })
    }

    /// What has come up in Notes once this has happened.
    fn came_up(&mut self, known: &[One], happens: impl FnOnce(&Scene)) -> Option<One> {
        let notes = self.notes;
        let had = self.undo(|mac| mac.had(&[notes]));
        happens(self);
        self.undo(|mac| mac.came_up_in(notes, &had, known))
    }

    fn look(&mut self, one: &One) -> Look<State> {
        self.undo(|mac| mac.look(one))
    }

    fn closes(&mut self, one: &One) -> Result<(), Stays> {
        self.undo(|mac| mac.put(one, &Look::Gone))
    }

    /// The window goes a moment after somebody pressed its button.
    fn obeys(&self, window: &Shown) {
        let (desk, number, element) = (self.world.desk.clone(), window.number, window.element.clone());
        once_told(&window.close, move || {
            element.forget();
            desk.close_window(number);
        });
    }

    fn on_the_screen(&self) -> Vec<u32> {
        self.world.desk.windows().iter().map(|window| window.id).collect()
    }
}

/// A second window came up in Notes, with this in it.
fn with_window(inside: &[Arc<FakeElement>]) -> (Scene, [Shown; 2], One) {
    let mut scene = Scene::new();
    let (old, new) = (shown(1, LEFT, &[]), shown(3, RIGHT, inside));
    scene.shows(&[&old]);
    let one = scene.came_up(&[], |scene| drop(scene.shows(&[&new, &old]))).unwrap();
    assert!(is(&one, &new));
    (scene, [old, new], one)
}

fn is(one: &One, wanted: &Shown) -> bool {
    matches!(one, One::Window { number, window, .. }
        if *number == wanted.number && window.0.is(&*wanted.element))
}

/// A third tab came up in the only window of Notes, which has all of them in it, as that
/// of a browser.
struct Tabbed {
    scene: Scene,
    window: Shown,
    bar: Arc<FakeElement>,
    tabs: Vec<Arc<FakeElement>>,
    one: One,
}

/// `on`: which tab is.
fn with_tab(on: usize) -> Tabbed {
    let mut scene = Scene::new();
    let (bar, tabs) = bar(&["Inbox", "Trains", "Plan"], on);
    let window = shown(1, LEFT, slice::from_ref(&bar));
    scene.shows(&[&window]);
    let _ = bar.clone().around(&tabs[..2]);
    let one = scene.came_up(&[], |_| drop(bar.clone().around(&tabs))).unwrap();
    assert!(matches!(&one, One::Tab { tab, .. } if tab.0.is(&*tabs[2])));
    Tabbed {
        scene,
        window,
        bar,
        tabs,
        one,
    }
}

impl Tabbed {
    /// The third tab goes a moment after cmd+w.
    fn obeys(&self) {
        let (bar, tabs) = (self.bar.clone(), self.tabs.clone());
        self.scene.world.later(EVENTS, SOON, move |_| {
            let _ = bar.around(&tabs[..2]);
            tabs[2].forget();
        });
    }

    fn closes(&mut self) -> Result<(), Stays> {
        self.scene.closes(&self.one)
    }
}

/// Whether to save. It hangs on a window until somebody presses the button for no.
fn question() -> (Arc<FakeElement>, Arc<FakeElement>) {
    let no = button("Cancel");
    let question = FakeElement::new("AXSheet").around(&[button("Save"), no.clone()]);
    let goes = question.clone();
    once_told(&no, move || goes.forget());
    (question, no)
}

fn there(presses: u32) -> Look<State> {
    Look::Is(State::There(presses))
}

#[test]
fn a_new_window_closes_by_its_button() {
    let (mut scene, [old, new], one) = with_window(&[]);
    assert!(scene.look(&one) == there(0));
    scene.obeys(&new);
    assert_eq!(scene.closes(&one), Ok(()));
    assert!(scene.look(&one) == Look::Gone);
    assert_eq!(scene.closes(&one), Ok(()), "it is not there any more");
    assert_eq!(new.close.done(), ["AXPress"], "once");
    assert!(old.close.done().is_empty() && old.element.done().is_empty());
    assert_eq!((scene.on_the_screen(), scene.world.keys()), (vec![1], vec![]));
}

/// With the tabs of macOS each is a window of its own, all of them in one place. Those that
/// are not on say nothing, and are on no screen.
#[test]
fn of_several_tabs_only_the_new_one_closes_and_by_the_keys() {
    let mut scene = Scene::new();
    let (old, new) = (shown(1, LEFT, &[]), shown(3, LEFT, &[bar(&["Inbox", "Trains"], 1).0]));
    scene.shows(&[&old]);
    let one = scene.came_up(&[], |scene| {
        scene.hidden.lock().unwrap().push(1);
        scene.shows(&[&new]);
    });
    let one = one.unwrap();
    assert!(is(&one, &new));
    scene.world.later(EVENTS, SOON, |desk| {
        desk.open_window(1, NOTES, LEFT);
        desk.close_window(3);
    });
    assert_eq!(scene.closes(&one), Ok(()));
    assert_eq!(scene.world.keys(), CMD_W);
    assert!(new.close.done().is_empty(), "it would take the other one along");
    assert_eq!(scene.on_the_screen(), [1]);
}

#[test]
fn a_window_without_a_button_for_it_closes_by_the_keys() {
    let (mut scene, [_, new], one) = with_window(&[]);
    let _ = new.element.clone().silent_on("AXCloseButton", Unanswered::Failed);
    scene.world.later(EVENTS, SOON, |desk| desk.close_window(3));
    assert_eq!(scene.closes(&one), Ok(()));
    assert_eq!(scene.world.keys(), CMD_W);
}

/// Nor is a tab in it, or the window of another app.
#[test]
fn a_window_from_the_dock_or_from_another_desktop_is_not_new() {
    let mut scene = Scene::new();
    let old = shown(1, LEFT, &[]);
    let back = shown(8, RIGHT, &[bar(&["Inbox", "Trains"], 0).0]);
    scene.shows(&[&old]);
    scene.hidden.lock().unwrap().push(8);
    let came = scene.came_up(&[], |scene| {
        scene.shows(&[&back, &old]);
        scene.world.show_chat();
        has(&scene.world, CHAT, &[window("Chat", &[]).placed(WINDOW)]);
    });
    assert!(came.is_none());
}

#[test]
fn a_window_that_came_up_for_another_line_is_not_new() {
    let mut scene = Scene::new();
    let below = Rect::new(100.0, 500.0, 400.0, 300.0);
    let [old, first, second] = [(1, LEFT), (3, RIGHT), (4, below)].map(|(number, area)| shown(number, area, &[]));
    scene.shows(&[&old]);
    let notes = scene.notes;
    let had = scene.undo(|mac| mac.had(&[notes]));
    scene.shows(&[&second, &first, &old]);
    let mut came_up = |known: &[One]| scene.undo(|mac| mac.came_up_in(notes, &had, known));
    let front = came_up(&[]).unwrap();
    let other = came_up(slice::from_ref(&front)).unwrap();
    assert!(is(&front, &second) && is(&other, &first));
    assert!(came_up(&[front, other]).is_none());
}

/// As when each of them fills the screen.
#[test]
fn of_windows_in_one_place_each_line_closes_its_own() {
    let mut scene = Scene::new();
    let [old, first, second] = [1, 3, 4].map(|number| shown(number, LEFT, &[]));
    scene.shows(&[&old]);
    let one = scene.came_up(&[], |scene| drop(scene.shows(&[&first, &old])));
    let next = scene.came_up(&[], |scene| drop(scene.shows(&[&second, &first, &old])));
    let (one, next) = (one.unwrap(), next.unwrap());
    assert!(is(&one, &first) && is(&next, &second));
    scene.obeys(&first);
    assert_eq!(scene.closes(&one), Ok(()));
    assert!(second.close.done().is_empty() && old.close.done().is_empty());
    assert_eq!(scene.on_the_screen(), [4, 1]);
}

/// The app does not tell of the front one yet, and the user can have opened the other.
#[test]
fn while_the_front_one_is_not_told_the_next_one_is_not_taken_for_it() {
    let mut scene = Scene::new();
    let below = Rect::new(100.0, 500.0, 400.0, 300.0);
    let [old, theirs, new] = [(1, LEFT), (3, RIGHT), (4, below)].map(|(number, area)| shown(number, area, &[]));
    scene.shows(&[&old]);
    let came = scene.came_up(&[], |scene| {
        scene.shows(&[&new, &theirs, &old]);
        has(&scene.world, NOTES, &[theirs.element.clone(), old.element.clone()]);
    });
    assert!(came.is_none());
}

/// They lie in one place, and the app may not tell of the new one yet.
#[test]
fn a_window_of_the_user_is_never_taken_for_the_new_one() {
    for (is_told, old_is_in_the_dock, old_has_the_keys, is_known) in [
        (true, false, false, true),
        (false, false, false, false),
        (true, false, true, false),
        // It says where it was.
        (true, true, false, true),
        (false, true, false, false),
    ] {
        let mut scene = Scene::new();
        let (old, new) = (shown(1, LEFT, &[]), shown(3, LEFT, &[]));
        scene.shows(&[&old]);
        let came = scene.came_up(&[], |scene| {
            let _ = old
                .element
                .clone()
                .with("AXMinimized", Attribute::Flag(old_is_in_the_dock));
            if old_has_the_keys {
                old.element.set("AXMain", Attribute::Flag(true));
            }
            scene.shows(&[&new, &old]);
            if old_is_in_the_dock {
                scene.world.desk.close_window(1);
            }
            if !is_told {
                has(&scene.world, NOTES, slice::from_ref(&old.element));
            }
        });
        let why = format!("told: {is_told}, in the Dock: {old_is_in_the_dock}, with the keys: {old_has_the_keys}");
        assert_eq!(came.is_some(), is_known, "{why}");
        assert!(came.is_none_or(|one| is(&one, &new)), "{why}");
    }
}

#[test]
fn a_new_tab_closes_by_the_keys_and_its_window_stays() {
    for on in [2, 0] {
        let mut it = with_tab(on);
        assert!(it.scene.look(&it.one) == there(0));
        it.obeys();
        assert_eq!(it.closes(), Ok(()));
        assert!(it.scene.look(&it.one) == Look::Gone);
        assert_eq!(it.closes(), Ok(()), "it is not there any more");
        assert_eq!(it.scene.world.keys(), CMD_W);
        assert_eq!(it.tabs[2].done().len(), usize::from(on != 2), "it is on by then");
        assert_eq!(it.window.element.done(), ["AXMain = true", "AXRaise"]);
        assert!(it.window.close.done().is_empty());
        assert_eq!(it.scene.on_the_screen(), [1]);
    }
}

/// The new one is pressed and does not come: the other one is still on.
#[test]
fn another_tab_of_the_same_name_is_not_taken_for_it() {
    let mut scene = Scene::new();
    let [on, new] = [true, false].map(|is_on| {
        let tab = FakeElement::new("AXRadioButton").titled("Trains").doing(&["AXPress"]);
        tab.with("AXValue", Attribute::Flag(is_on))
    });
    let bar = FakeElement::new("AXTabGroup").around(slice::from_ref(&on));
    scene.shows(&[&shown(1, LEFT, slice::from_ref(&bar))]);
    let one = scene.came_up(&[], |_| drop(bar.around(&[on, new.clone()])));
    assert_eq!(scene.closes(&one.unwrap()), Err(Stays::DidNotWork));
    assert_eq!((new.done(), scene.world.keys()), (vec!["AXPress".into()], vec![]));
}

#[test]
fn the_only_tab_of_a_window_stays() {
    let mut it = with_tab(2);
    let _ = it.bar.clone().around(&it.tabs[2..]);
    assert_eq!(it.closes(), Err(Stays::DidNotWork));
    assert_eq!(it.scene.world.keys(), []);
    assert!(it.window.element.done().is_empty(), "nothing was tried");
}

/// A session from before can come back in it.
#[test]
fn a_new_window_of_a_browser_stays_with_all_the_tabs_in_it() {
    let (mut scene, [_, new], one) = with_window(&[bar(&["Inbox", "Trains"], 0).0]);
    scene.world.mac.browses_with("/Applications/Notes.app");
    assert_eq!(scene.closes(&one), Err(Stays::DidNotWork));
    assert_eq!(scene.world.keys(), [], "they would take a single one");
    assert!(new.close.done().is_empty() && new.element.done().is_empty());
}

/// Of four tabs these were there before, and those are now. Which one came up?
fn new_among(before: &[usize], now: &[usize], on: usize, known: &[usize]) -> Option<usize> {
    let mut scene = Scene::new();
    let (bar, tabs) = bar(&["Inbox", "Trains", "Plan", "Mail"], on);
    let window = shown(1, LEFT, slice::from_ref(&bar));
    scene.shows(&[&window]);
    let names = |these: &[usize]| {
        let these: Vec<_> = these.iter().map(|tab| tabs[*tab].clone()).collect();
        drop(bar.clone().around(&these));
    };
    let one = |tab: &usize| One::Tab {
        app: scene.notes,
        window: Same(window.element.clone()),
        tab: Same(tabs[*tab].clone()),
    };
    let known: Vec<One> = known.iter().map(one).collect();
    names(before);
    let came = scene.came_up(&known, |scene| {
        names(now);
        // Over the page there is a bubble as well, which nobody can make the main window.
        let area = Rect::new(120.0, 140.0, 200.0, 80.0);
        scene.world.desk.open_window(9, NOTES, area);
        let bubble = FakeElement::new("AXWindow").placed(area);
        has(&scene.world, NOTES, &[bubble, window.element.clone()]);
    });
    let One::Tab { tab, .. } = came? else {
        panic!("it is no tab");
    };
    tabs.iter().position(|button| tab.0.is(&**button))
}

#[test]
fn the_tab_that_came_up_is_the_only_one_that_was_not_there() {
    for (before, now, on, known, new) in [
        (&[0, 1][..], &[0, 1, 2][..], 2, &[][..], Some(2)),
        (&[0, 1], &[0, 1], 1, &[], None),
        (&[0, 1], &[0, 1, 2, 3], 3, &[], None),
        // The other one came up for another line.
        (&[0, 1], &[0, 1, 2, 3], 3, &[3], Some(2)),
        // It can be the one that is missing, with another button.
        (&[0, 1], &[0, 2], 2, &[], None),
        // The bar only comes with the second one.
        (&[], &[0, 1], 1, &[], Some(1)),
        (&[], &[0, 1, 2], 2, &[], None),
        (&[], &[0], 0, &[], None),
    ] {
        assert_eq!(new_among(before, now, on, known), new, "{before:?} {now:?} {known:?}");
    }
}

/// Else one of two that the user had would be the new one.
#[test]
fn tabs_that_come_late_are_not_taken_for_none() {
    let mut scene = Scene::new();
    let (bar, _tabs) = bar(&["Inbox", "Trains"], 1);
    scene.shows(&[&shown(1, LEFT, slice::from_ref(&bar))]);
    let bar = bar.meanwhile(|| thread::sleep(LATE));
    let came = scene.came_up(&[], |_| drop(bar.meanwhile(|| {})));
    assert!(came.is_none());
}

#[test]
fn an_app_that_did_not_run_is_what_came_up() {
    let mut scene = Scene::new();
    let had = scene.undo(|mac| mac.had(&[]));
    let desk = scene.world.desk.clone();
    let starts = || {
        desk.open_app(MUSIC, "Music", "org.example.music");
        desk.open_window(5, MUSIC, RIGHT);
        desk.process(MUSIC).unwrap()
    };
    let music = starts();
    let one = scene.undo(|mac| mac.came_up_in(music, &had, &[])).unwrap();
    assert!(one == One::App(music) && scene.look(&one) == there(0));
    let known = slice::from_ref(&one);
    let again = scene.undo(|mac| mac.came_up_in(music, &had, known));
    assert!(again.is_none(), "it came up for another line");
    desk.quit(MUSIC);
    assert!(scene.look(&one) == Look::Gone);
    starts();
    assert!(scene.look(&one) == Look::Gone, "somebody has started it again");
}

#[test]
fn a_tab_is_gone_once_it_is_in_no_bar_and_says_nothing() {
    let mut it = with_tab(2);
    let _ = it.bar.clone().around(&it.tabs[..2]);
    assert!(it.scene.look(&it.one) == there(0), "the user has moved it");
    let _ = it.tabs[2].clone().silent_on("AXRole", Unanswered::NoReply);
    assert!(it.scene.look(&it.one) == Look::Silent);
    let mut it = with_tab(2);
    it.obeys();
    assert_eq!(it.closes(), Ok(()));
    let bar = it.bar.clone().meanwhile(|| thread::sleep(LATE));
    assert!(it.scene.look(&it.one) == Look::Silent, "it can be in there");
    let _ = bar.meanwhile(|| {});
    assert!(it.scene.look(&it.one) == Look::Gone);
    let silent = it.window.element.clone();
    let _ = silent.silent_on("AXChildren", Unanswered::NoReply);
    assert!(it.scene.look(&it.one) == Look::Silent);
    it.scene.world.desk.quit(NOTES);
    assert!(it.scene.look(&it.one) == Look::Gone);
}

#[test]
fn what_the_user_presses_is_seen_of_all_that_came_up() {
    let (window, _, new) = with_window(&[]);
    let tab = with_tab(2);
    let app = Scene::new();
    let notes = One::App(app.notes);
    for (mut scene, one) in [(app, notes), (window, new), (tab.scene, tab.one)] {
        assert!(scene.look(&one) == there(0));
        scene.world.desk.touch();
        assert!(scene.look(&one) == there(1));
    }
}

#[test]
fn what_asks_whether_to_save_stays_and_hears_a_no() {
    for is_behind in [false, true] {
        let (mut scene, [_, new], one) = with_window(&[]);
        if is_behind {
            scene.world.show_chat();
        }
        let (question, no) = question();
        let asks = new.element.clone();
        once_told(&new.close, move || drop(asks.around(&[question])));
        assert_eq!(scene.closes(&one), Err(Stays::AppAsks), "behind: {is_behind}");
        assert_eq!(
            (no.done(), new.close.done()),
            (vec!["AXPress".into()], vec!["AXPress".into()])
        );
        assert!(scene.on_the_screen().contains(&3));
        assert_eq!(scene.world.keys(), []);
    }
}

/// It is about something else than what closes.
#[test]
fn a_question_from_before_hears_nothing() {
    let no = button("Cancel");
    let question = FakeElement::new("AXSheet").around(slice::from_ref(&no));
    let (mut scene, [_, new], one) = with_window(&[question]);
    assert_eq!(scene.closes(&one), Err(Stays::DidNotWork));
    assert_eq!((no.done(), new.close.done()), (vec![], vec!["AXPress".into()]));
}

/// That window comes to the front when the other one has closed, and the number of the
/// other can stay for a while.
#[test]
fn a_question_from_before_in_another_window_hears_nothing() {
    let no = button("Cancel");
    let (mut scene, [old, new], one) = with_window(&[]);
    let question = FakeElement::new("AXSheet").around(slice::from_ref(&no));
    let (goes, comes) = (new.element.clone(), old.element.clone().around(&[question]));
    once_told(&new.close, move || {
        goes.forget();
        comes.set("AXMain", Attribute::Flag(true));
    });
    assert_eq!(scene.closes(&one), Err(Stays::DidNotWork));
    assert_eq!((no.done(), new.close.done()), (vec![], vec!["AXPress".into()]));
}

#[test]
fn a_tab_that_asks_first_stays_and_hears_a_no() {
    for is_behind in [false, true] {
        let mut it = with_tab(2);
        if is_behind {
            it.scene.world.show_chat();
        }
        let (question, no) = question();
        let (asks, bar) = (it.window.element.clone(), it.bar.clone());
        it.scene
            .world
            .later(EVENTS, SOON, move |_| drop(asks.around(&[question, bar])));
        assert_eq!(it.closes(), Err(Stays::AppAsks), "behind: {is_behind}");
        assert_eq!(
            (no.done(), it.scene.world.keys()),
            (vec!["AXPress".into()], CMD_W.to_vec())
        );
    }
}

#[test]
fn in_an_app_behind_it_closes_there_and_nothing_comes_to_the_front() {
    let mut it = with_tab(0);
    it.scene.world.show_chat();
    it.scene.world.runner.app = it.scene.world.desk.process(CHAT);
    it.obeys();
    assert_eq!(it.closes(), Ok(()));
    assert_eq!(it.scene.world.keys(), CMD_W);
    assert_eq!(it.window.element.done(), ["AXMain = true"], "it is not raised");
    assert_eq!(
        (it.scene.world.front(), it.scene.world.mac.opened()),
        (Some(CHAT), vec![])
    );
    let next = it.scene.world.runner.app().map(|app| app.pid);
    assert_eq!(next, Some(CHAT), "the next line goes on where it would have");
}

/// Another window of Notes lies before it, and stays.
#[test]
fn a_window_that_closes_behind_another_one_of_its_app_is_seen_to() {
    let (mut scene, [old, new], one) = with_window(&[bar(&["Inbox", "Trains"], 0).0]);
    scene.shows(&[&old, &new]);
    scene.world.show_chat();
    scene.world.later(EVENTS, SOON, |desk| desk.close_window(3));
    assert_eq!(scene.closes(&one), Ok(()));
    assert_eq!(
        (scene.on_the_screen(), scene.world.keys()),
        (vec![CHATS, 1], CMD_W.to_vec())
    );
}

#[test]
fn no_key_goes_out_while_another_window_has_them() {
    let (mut scene, [old, new], one) = with_window(&[bar(&["Inbox", "Trains"], 0).0]);
    let app = scene.shows(&[&new, &old]);
    let _ = app.with("AXFocusedWindow", Attribute::Element(old.element.clone()));
    assert_eq!(scene.closes(&one), Err(Stays::DidNotWork));
    assert_eq!((scene.world.keys(), new.close.done()), (vec![], vec![]));
}

#[test]
fn nothing_is_told_to_close_after_a_stop() {
    let (window, [_, new], one) = with_window(&[]);
    let it = with_tab(0);
    for (mut scene, one) in [(window, one), (it.scene, it.one)] {
        let ticket = scene.world.brake.ticket();
        scene.world.brake.pull();
        let mut mac = OnMac {
            runner: &mut scene.world.runner,
            ticket: &ticket,
            mode: Mode::Drive,
            only_looks: false,
        };
        assert_eq!(mac.put(&one, &Look::Gone), Err(Stays::Stopped));
        assert_eq!(scene.world.keys(), []);
    }
    assert!(new.close.done().is_empty() && new.element.done().is_empty());
    assert!(it.window.element.done().is_empty() && it.tabs[2].done().is_empty());
}

#[test]
fn a_stop_in_the_middle_is_the_reason_and_nothing_more_goes_out() {
    // While the window closes.
    let (mut scene, [_, new], one) = with_window(&[]);
    let brake = scene.world.brake.clone();
    once_told(&new.close, move || brake.pull());
    assert_eq!(scene.closes(&one), Err(Stays::Stopped));
    assert_eq!(scene.world.keys(), []);
    // While the window of the tab comes before the others.
    let mut it = with_tab(2);
    let (brake, comes) = (it.scene.world.brake.clone(), Arc::downgrade(&it.window.element));
    let _ = it.window.element.clone().meanwhile(move || {
        if !comes.upgrade().unwrap().done().is_empty() {
            brake.pull();
        }
    });
    assert_eq!(it.closes(), Err(Stays::Stopped));
    assert_eq!(it.scene.world.keys(), []);
    // And once the keys are out.
    let mut it = with_tab(2);
    let brake = it.scene.world.brake.clone();
    it.scene.world.later(EVENTS, SOON, move |_| brake.pull());
    assert_eq!(it.closes(), Err(Stays::Stopped));
    assert_eq!(it.scene.world.keys(), CMD_W, "once");
}
