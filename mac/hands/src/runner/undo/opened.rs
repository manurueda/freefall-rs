//! What came up with a line: an app, a window, a tab. It closes again.

use std::thread;
use std::time::{Duration, Instant};

use dardo_protocol::Mode;
use dardo_system::{Attribute, Desk, Handle, Process, Unanswered, Window};
use dardo_undo::{Look, Stays};

use super::{OnMac, One, Same, State};
use crate::find::is_near;
use crate::open_now::Goal;
use crate::order::Action;
use crate::question::asks;
use crate::runner::send::{FORWARD, is_so_within};
use crate::tabs::{Tab, shown_by, tabs_in};

/// For an app to say what is open in it. `Desk::glance` waits longer than this for a
/// single answer: so one that does not come is always noticed.
const TELLS_WITHIN: Duration = Duration::from_millis(150);

/// For what was told to close, and for an app that is busy to answer again.
const CLOSES_WITHIN: Duration = Duration::from_millis(1500);

/// What there was before a line that may open something.
pub struct Had {
    /// The apps that ran.
    running: Vec<Process>,
    /// The numbers of all windows on this Mac, also of those that nobody sees. One that
    /// comes back has the number that it had.
    windows: Vec<u32>,
    /// Of each app that may open it, such as every browser: the number of its front
    /// window, and the tabs in that.
    fronts: Vec<(Process, u32, Vec<Same>)>,
}

/// The front window of an app, and its number on the desk.
struct Front {
    number: u32,
    window: Handle,
    tabs: Vec<Tab>,
}

impl OnMac<'_> {
    /// Before the line. `apps`: those that run and may be the one that opens it.
    pub(in crate::runner) fn had(&mut self, apps: &[Process]) -> Had {
        let desk = &*self.runner.desk;
        // All at once: one that hangs does not add its time to that of the others.
        let fronts = thread::scope(|threads| {
            let ask = |app: Process| {
                threads.spawn(move || {
                    let Front { number, tabs, .. } = Front::of(desk, app)?;
                    let tabs = tabs.into_iter().map(|tab| Same(tab.button)).collect();
                    Some((app, number, tabs))
                })
            };
            let asked: Vec<_> = apps.iter().copied().map(ask).collect();
            asked.into_iter().filter_map(|asked| asked.join().ok()?).collect()
        });
        Had {
            running: desk.apps().iter().filter_map(|app| desk.process(app.pid)).collect(),
            windows: desk.numbers(),
            fronts,
        }
    }

    /// What has come up in that app since then: only one thing for a line. `known`: what
    /// came up for others.
    pub(in crate::runner) fn came_up_in(&mut self, app: Process, had: &Had, known: &[One]) -> Option<One> {
        let desk = &*self.runner.desk;
        if !had.running.contains(&app) {
            return Some(One::App(app)).filter(|one| !known.contains(one));
        }
        new_window(desk, app, had, known).or_else(|| new_tab(desk, app, had, known))
    }

    pub(super) fn app_that_came(&self, app: Process) -> Look<State> {
        there(self, self.runner.is_running(app))
    }

    pub(super) fn window_that_came(&self, _app: Process, number: u32, _window: &Same) -> Look<State> {
        there(self, self.runner.desk.numbers().contains(&number))
    }

    pub(super) fn tab_that_came(&self, app: Process, window: &Same, tab: &Same) -> Look<State> {
        if !self.runner.is_running(app) {
            return Look::Gone;
        }
        let Some(tabs) = bar_of(&window.0) else {
            return Look::Silent;
        };
        // One that is not in there and still answers was moved by the user.
        let is_there = match tabs.iter().any(|now| now.button.is(&*tab.0)) {
            true => Some(true),
            false => has(&tab.0, "AXRole"),
        };
        is_there.map_or(Look::Silent, |is_there| there(self, is_there))
    }

    pub(super) fn closes_the_window(&mut self, app: Process, number: u32, window: &Same) -> Result<(), Stays> {
        let (desk, window) = (self.runner.desk.clone(), &window.0);
        let is_gone = || !desk.numbers().contains(&number);
        if is_gone() {
            return Ok(());
        }
        let tabs = bar_once_it_answers(self, window).map(|tabs| tabs.len());
        // A browser has all of them in one window, and the keys would take a single one.
        let Some(tabs) = tabs.filter(|tabs| *tabs < 2 || !is_browser(self, app)) else {
            return Err(self.stays(Stays::DidNotWork));
        };
        // About something else than what closes now.
        let all = desk.glance(app.pid).windows().into_iter().chain([window.clone()]);
        let asked: Vec<Handle> = all.filter(asks).collect();
        // With the tabs of macOS this one is a tab, and the button closes the others, too.
        let button = window
            .element("AXCloseButton")
            .filter(|_| tabs < 2 && self.ticket.holds());
        let told = match button.is_some_and(|button| button.perform("AXPress")) {
            true => Ok(()),
            false => {
                let goal = Goal {
                    window,
                    name: "",
                    tab: None,
                    place: None,
                };
                presses_cmd_w(self, app, &goal, |front| front.number == number)
            }
        };
        let asks_now = || {
            let front = shown_by(&desk.glance(app.pid));
            let mut both = front.into_iter().chain([window.clone()]);
            both.any(|one| !asked.iter().any(|asked| asked.is(&*one)) && asks(&one))
        };
        if told.is_ok() {
            is_so_within(CLOSES_WITHIN, self.ticket, || is_gone() || asks_now());
        }
        match told {
            // Also when the line with the keys says that nothing closed. It watches the first
            // window of the app, and of one that is behind that can be another.
            _ if is_gone() => Ok(()),
            Ok(()) if asks_now() => Err(self.hears_no(app)),
            told => told.and(Err(self.stays(Stays::DidNotWork))),
        }
    }

    pub(super) fn closes_the_tab(&mut self, app: Process, window: &Same, tab: &Same) -> Result<(), Stays> {
        if self.tab_that_came(app, window, tab) == Look::Gone {
            return Ok(());
        }
        let tabs = bar_once_it_answers(self, &window.0).unwrap_or_default();
        let is_ours = |now: &&Tab| now.button.is(&*tab.0);
        // Its window would go with the only one.
        let Some(ours) = tabs.iter().find(is_ours).filter(|_| tabs.len() > 1) else {
            return Err(self.stays(Stays::DidNotWork));
        };
        let goal = Goal {
            window: &window.0,
            name: &ours.name,
            tab: Some(ours),
            place: None,
        };
        let is_on = |front: &Front| {
            let ours = front.tabs.iter().find(is_ours);
            front.tabs.len() > 1 && ours.is_some_and(|ours| ours.is_on == Some(true))
        };
        let told = presses_cmd_w(self, app, &goal, is_on);
        let time = if told.is_ok() { CLOSES_WITHIN } else { Duration::ZERO };
        let is_gone = || self.tab_that_came(app, window, tab) == Look::Gone;
        match is_so_within(time, self.ticket, is_gone) {
            true => Ok(()),
            false => told.and(Err(self.stays(Stays::DidNotWork))),
        }
    }
}

impl Front {
    /// `None`: there is none, nobody can tell which one on the desk it is, or its tabs did
    /// not come in time.
    fn of(desk: &dyn Desk, app: Process) -> Option<Front> {
        let window = shown_by(&desk.glance(app.pid))?;
        let area = window.facts()?.area?;
        let is_it = |seen: &Window| seen.pid == app.pid && seen.is_ordinary() && is_near(seen.area, area);
        let number = desk.windows().into_iter().find(is_it)?.id;
        let tabs = bar_of(&window)?;
        Some(Front { number, window, tabs })
    }
}

/// Whatever the user presses from now on makes it theirs.
fn there(mac: &OnMac, is_there: bool) -> Look<State> {
    match is_there {
        true => Look::Is(State::There(mac.presses())),
        false => Look::Gone,
    }
}

/// Whether an element has something of that name. `None`: its app does not say.
fn has(element: &Handle, name: &str) -> Option<bool> {
    match element.ask(&[name]).pop()? {
        Ok(told) => Some(told.is_some()),
        Err(Unanswered::Failed) => Some(false),
        Err(Unanswered::NoReply | Unanswered::NotAllowed) => None,
    }
}

/// The tabs that a window names, if any. `None`: not all of the answers came in time.
fn bar_of(window: &Handle) -> Option<Vec<Tab>> {
    let until = Instant::now() + TELLS_WITHIN;
    let tabs = tabs_in(window, until);
    let is_told = Instant::now() < until && (!tabs.is_empty() || has(window, "AXChildren").is_some());
    is_told.then_some(tabs)
}

/// The same for whoever closes something: the app can be busy with what came up.
fn bar_once_it_answers(mac: &OnMac, window: &Handle) -> Option<Vec<Tab>> {
    is_so_within(CLOSES_WITHIN, mac.ticket, || has(window, "AXChildren").is_some());
    bar_of(window)
}

/// What an app tells of a window that is on the screen.
enum Told {
    Is(Handle),
    /// Nobody can make it the main one: what macOS and browsers put over a window, as a
    /// sign at the text cursor or a bubble that asks something.
    IsOver,
    /// Nothing in time, or not which one it is.
    Unknown,
}

/// The front one of the windows that were not there. While nobody can tell what that is,
/// it is none: the next one can be of the user.
fn new_window(desk: &dyn Desk, app: Process, had: &Had, known: &[One]) -> Option<One> {
    let is_known = |window: &Window| {
        let is_it = |one: &One| matches!(one, One::Window { number, .. } if *number == window.id);
        had.windows.contains(&window.id) || known.iter().any(is_it)
    };
    let mut seen = desk.windows();
    seen.retain(|window| window.pid == app.pid && window.is_ordinary());
    for new in seen.iter().filter(|window| !is_known(window)) {
        match told_of(desk, new, &seen) {
            Told::Is(window) => {
                return Some(One::Window {
                    app,
                    number: new.id,
                    window: Same(window),
                });
            }
            Told::IsOver => {}
            Told::Unknown => return None,
        }
    }
    None
}

/// The same window as its app tells of it. `seen`: all that the app has on the screens.
///
/// Several can lie in one place, as those that fill the screen, and one of them is the
/// user's. There only the front one can be told: it is the first in both lists, and has the
/// keys. And its app has to tell of all that lie there, or the new one may be missing.
fn told_of(desk: &dyn Desk, window: &Window, seen: &[Window]) -> Told {
    let (app, until) = (desk.glance(window.pid), Instant::now() + TELLS_WITHIN);
    let is_there = |told: &Handle| {
        let facts = told.facts().filter(|facts| facts.role == "AXWindow");
        let area = facts.and_then(|facts| facts.area);
        // One in the Dock says where it was.
        let is_in_the_dock = || told.get("AXMinimized").and_then(Attribute::flag) == Some(true);
        area.is_some_and(|area| is_near(area, window.area)) && !is_in_the_dock()
    };
    let told = app.windows().into_iter().take_while(|_| Instant::now() < until);
    let told: Vec<Handle> = told.filter(is_there).collect();
    let seen: Vec<&Window> = seen.iter().filter(|seen| is_near(seen.area, window.area)).collect();
    let it = match (&seen[..], &told[..]) {
        ([_], [only]) => Some(only.clone()),
        ([front, ..], [first, ..]) if front.id == window.id && seen.len() == told.len() => {
            shown_by(&app).filter(|shown| shown.is(&**first))
        }
        _ => None,
    };
    match it.map(|it| (it.can_set("AXMain"), it)) {
        _ if Instant::now() >= until => Told::Unknown,
        Some((true, it)) => Told::Is(it),
        Some((false, _)) => Told::IsOver,
        None => Told::Unknown,
    }
}

/// The one tab that was not there, in the window that was in front.
fn new_tab(desk: &dyn Desk, app: Process, had: &Had, known: &[One]) -> Option<One> {
    let (_, number, before) = had.fronts.iter().find(|(front, ..)| *front == app)?;
    let Front { window, tabs, .. } = Front::of(desk, app).filter(|front| front.number == *number)?;
    let all = tabs.len();
    let was_there = |tab: &Tab| before.iter().any(|before| before.0.is(&*tab.button));
    let mut new: Vec<Tab> = tabs.into_iter().filter(|tab| !was_there(tab)).collect();
    if before.is_empty() {
        // A browser can hide its bar while there is only one tab. That one is among these,
        // and with two of them it is the one that is not on.
        new.retain(|tab| all == 2 && tab.is_on == Some(true));
    } else if all - new.len() < before.len() {
        // An app can make a button anew: what looks new may be the one that is missing.
        return None;
    }
    let is_known = |tab: &Tab| {
        let is_it = |one: &One| matches!(one, One::Tab { tab: known, .. } if known.0.is(&*tab.button));
        known.iter().any(is_it)
    };
    new.retain(|tab| !is_known(tab));
    let [tab]: [Tab; 1] = new.try_into().ok()?;
    Some(One::Tab {
        app,
        window: Same(window),
        tab: Same(tab.button),
    })
}

fn is_browser(mac: &OnMac, app: Process) -> bool {
    let path = mac.runner.desk.running(app.pid).and_then(|app| app.path);
    path.is_some_and(|path| mac.runner.workspace.is_browser(&path))
}

/// The window comes before the others of its app, with that tab on. The keys go out once it
/// is seen to have them there, and `is_it` says that they close the right thing.
fn presses_cmd_w(mac: &mut OnMac, app: Process, goal: &Goal, is_it: impl Fn(&Front) -> bool) -> Result<(), Stays> {
    let desk = mac.runner.desk.clone();
    let running = desk.running(app.pid).filter(|_| mac.ticket.holds());
    let running = running.ok_or_else(|| mac.stays(Stays::IsGone))?;
    let goes_on = mac.runner.app;
    // The app is never called forward: the user may be in another one by now.
    let came = mac.runner.go_to(&running, goal, false, mac.ticket);
    // The next line goes on from where it would have without this.
    mac.runner.app = goes_on;
    // One that is behind is not raised: it could cover what the user looks at.
    if came.is_ok() && mac.mode == Mode::Drive && mac.runner.is_front(app) {
        goal.window.perform("AXRaise");
    }
    let has_the_keys = || {
        let front = Front::of(&*desk, app).filter(|front| front.window.is(&**goal.window));
        front.is_some_and(|front| is_it(&front))
    };
    if came.is_err() || !is_so_within(FORWARD, mac.ticket, has_the_keys) {
        return Err(mac.stays(Stays::DidNotWork));
    }
    mac.acts(app, Action::Press(vec!["cmd", "w"]))
}
