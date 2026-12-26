//! What an app shows: its front window, and the tab that is on in it.

use std::time::Instant;

use dardo_system::{Attribute, Handle, Process, Rect, Window};
use dardo_undo::{Look, Stays};

use super::front::{TELLS_WITHIN, is_there, keeps_silent};
use super::{OnMac, Same, State};
use crate::find::is_near;
use crate::runner::Runner;
use crate::runner::open::SHOWS_WITHIN;
use crate::runner::send::is_so_within;
use crate::tabs::{Tab, shown_by, tabs_in};

#[derive(Clone)]
pub struct Showing {
    /// Of its front window, as the Mac counts them. With the tabs of macOS each tab
    /// has a window of its own, and only the one that is on is there: it has the same
    /// number when it is there again. `None`: nobody can tell which window it is.
    pub number: Option<u32>,
    pub window: Same,
    /// `None`: it names no tabs.
    pub tab: Option<TabOn>,
}

#[derive(Clone)]
pub struct TabOn {
    pub button: Same,
    pub name: String,
    /// So many are before it in its bar, which has `of` in all.
    pub nth: usize,
    pub of: usize,
}

/// Its title is not in it: a page that loads changes that.
impl PartialEq for Showing {
    fn eq(&self, other: &Showing) -> bool {
        let numbers = self.number.zip(other.number);
        let is_same_window = match numbers {
            Some((one, other)) => one == other,
            None => self.window == other.window,
        };
        let is_same_tab = match (&self.tab, &other.tab) {
            (None, None) => true,
            (Some(one), Some(other)) => one == other,
            // With the tabs of macOS the bar comes only with the second one, and the
            // number is still that of the same tab.
            _ => numbers.is_some(),
        };
        is_same_window && is_same_tab
    }
}

/// An app can make its bar anew, with other buttons.
impl PartialEq for TabOn {
    fn eq(&self, other: &TabOn) -> bool {
        self.button == other.button || (self.nth, self.of, &self.name) == (other.nth, other.of, &other.name)
    }
}

impl OnMac<'_> {
    pub(super) fn shown_by(&mut self, app: Process) -> Look<State> {
        match Showing::of(self.runner, app) {
            Look::Is(showing) => Look::Is(State::Shown(showing)),
            Look::Gone => Look::Gone,
            Look::Silent => Look::Silent,
        }
    }

    /// That app shows this again.
    pub(super) fn shows_again(&mut self, app: Process, before: &Showing) -> Result<(), Stays> {
        if !self.runner.is_running(app) {
            return Err(Stays::IsGone);
        }
        match is_there(&before.window.0) {
            Look::Is(()) => opens_again(self, app, before),
            // With the tabs of macOS the window of a tab that is not on says nothing.
            Look::Gone => goes_to_its_place(self, app, before),
            Look::Silent => Err(self.stays(Stays::DidNotWork)),
        }
    }
}

impl Showing {
    fn of(runner: &Runner, app: Process) -> Look<Showing> {
        if !runner.is_running(app) {
            return Look::Gone;
        }
        let (root, until) = (runner.desk.glance(app.pid), Instant::now() + TELLS_WITHIN);
        if keeps_silent(&root, &["AXFocusedWindow", "AXMainWindow"]) {
            return Look::Silent;
        }
        let Some(window) = shown_by(&root) else {
            // It can have fallen silent by now.
            return if Instant::now() < until {
                Look::Gone
            } else {
                Look::Silent
            };
        };
        let (facts, tabs) = (window.facts(), tabs_in(&window, until));
        let of = tabs.len();
        let on = tabs.into_iter().enumerate().find(|(_, tab)| tab.is_on == Some(true));
        let tab = on.map(|(nth, Tab { button, name, .. })| TabOn {
            button: Same(button),
            name,
            nth,
            of,
        });
        // A bar that came late is not "no tabs", and of one that does not say which is
        // on nobody knows the way back.
        let is_told = Instant::now() < until && (tab.is_some() || of == 0);
        let Some(facts) = facts.filter(|_| is_told) else {
            return Look::Silent;
        };
        Look::Is(Showing {
            number: number_of(runner, app, facts.area),
            window: Same(window),
            tab,
        })
    }
}

impl TabOn {
    /// The same one among those that its window has now. What has only taken its place
    /// is another.
    fn among<'a>(&self, tabs: &'a [Tab]) -> Option<&'a Tab> {
        let its_button = tabs.iter().find(|tab| tab.button.is(&*self.button.0));
        let is_like_it = |tab: &&Tab| tabs.len() == self.of && tab.name == self.name;
        its_button.or_else(|| tabs.get(self.nth).filter(is_like_it))
    }
}

/// The front one of the app in that place.
fn number_of(runner: &Runner, app: Process, area: Option<Rect>) -> Option<u32> {
    let area = area?;
    let is_it = |window: &Window| window.pid == app.pid && window.is_ordinary() && is_near(window.area, area);
    Some(runner.desk.windows().into_iter().find(is_it)?.id)
}

/// The window comes before the others of its app, and the app stays where it is.
pub(super) fn comes_first(mac: &OnMac<'_>, app: Process, window: &Handle) {
    if mac.ticket.holds() {
        window.set("AXMain", Attribute::Flag(true));
    }
    // From behind it would come over what the user has in front.
    if mac.ticket.holds() && mac.runner.is_front(app) {
        window.perform("AXRaise");
    }
}

fn opens_again(mac: &OnMac<'_>, app: Process, before: &Showing) -> Result<(), Stays> {
    let (window, until) = (&before.window.0, Instant::now() + SHOWS_WITHIN);
    let tabs = before.tab.as_ref().map_or(vec![], |_| tabs_in(window, until));
    if Instant::now() >= until {
        return Err(mac.stays(Stays::DidNotWork));
    }
    let tab = match &before.tab {
        // A bar goes when only one is left.
        Some(tab) if !tabs.is_empty() => Some(tab.among(&tabs).ok_or(Stays::IsGone)?),
        _ => None,
    };
    let is_in_the_dock = matches!(window.get("AXMinimized"), Some(Attribute::Flag(true)));
    if is_in_the_dock && mac.ticket.holds() {
        window.set("AXMinimized", Attribute::Flag(false));
    }
    // Before the tab: that of another one would bring that one back.
    comes_first(mac, app, window);
    let tab = tab.filter(|tab| tab.is_on != Some(true));
    let is_taken = tab.is_none_or(|tab| mac.ticket.holds() && tab.button.perform("AXPress"));
    let is_so = || matches!(Showing::of(mac.runner, app), Look::Is(now) if now == *before);
    match is_taken && is_so_within(SHOWS_WITHIN, mac.ticket, is_so) {
        true => Ok(()),
        false => Err(mac.stays(Stays::DidNotWork)),
    }
}

/// The window of the tab cannot be asked. So the one at its place is pressed, and the
/// number of the window that comes says whether it was the right one.
fn goes_to_its_place(mac: &OnMac<'_>, app: Process, before: &Showing) -> Result<(), Stays> {
    let now = match Showing::of(mac.runner, app) {
        Look::Is(now) => now,
        Look::Gone => return Err(Stays::IsGone),
        Look::Silent => return Err(mac.stays(Stays::DidNotWork)),
    };
    let both = before.tab.as_ref().zip(now.tab.as_ref());
    let is_known = |(tab, on): &(&TabOn, &TabOn)| before.number.is_some() && tab.of == on.of && tab.nth != on.nth;
    let Some((tab, on)) = both.filter(is_known) else {
        return Err(Stays::IsGone);
    };
    if !presses(tab, &now.window.0, mac) {
        return Err(mac.stays(Stays::DidNotWork));
    }
    let is_it = || matches!(Showing::of(mac.runner, app), Look::Is(now) if now.number == before.number);
    if is_so_within(SHOWS_WITHIN, mac.ticket, is_it) {
        return Ok(());
    }
    // The window that is there now has a bar of its own.
    if let Some(window) = shown_by(&mac.runner.desk.glance(app.pid)) {
        presses(on, &window, mac);
    }
    Err(mac.stays(Stays::DidNotWork))
}

/// The one at the place of that tab, in a bar that has as many.
fn presses(tab: &TabOn, window: &Handle, mac: &OnMac<'_>) -> bool {
    let tabs = tabs_in(window, Instant::now() + SHOWS_WITHIN);
    let there = tabs.get(tab.nth).filter(|_| tabs.len() == tab.of);
    mac.ticket.holds() && there.is_some_and(|there| there.button.perform("AXPress"))
}
