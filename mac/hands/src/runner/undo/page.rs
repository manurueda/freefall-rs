//! The page that a tab of a browser shows.

use std::cell::Cell;
use std::time::Instant;

use dardo_protocol::Mode;
use dardo_system::Process;
use dardo_undo::{Look, Stays};

use super::front::{TELLS_WITHIN, is_there};
use super::shown::comes_first;
use super::{OnMac, Same, State};
use crate::address::is_same_page;
use crate::brake::Ticket;
use crate::order::Action;
use crate::question::asks;
use crate::runner::again::shows;
use crate::runner::open::SHOWS_WITHIN;
use crate::runner::send::is_so_within;
use crate::tabs::{AppWindow, Tab, shown_by, tabs_in};
use crate::web::address_in;

/// Two are the same when they are of one page, however they are written.
#[derive(Clone)]
pub struct Address(pub String);

impl PartialEq for Address {
    fn eq(&self, other: &Address) -> bool {
        let (one, other) = (&*self.0, &*other.0);
        // A browser can add to an address while the page loads.
        one == other || is_same_page(one, other) || is_same_page(other, one)
    }
}

/// A window of a browser as it is now, and the tab in it that somebody asks about.
struct Seen {
    window: AppWindow,
    /// So many are before it. `None`: the window names no tabs, or only this one.
    nth: Option<usize>,
}

impl Seen {
    fn of(window: &Same, tab: Option<&Same>, until: Instant) -> Look<Seen> {
        let window = &window.0;
        match is_there(window) {
            Look::Is(()) => {}
            Look::Gone => return Look::Gone,
            Look::Silent => return Look::Silent,
        }
        let (tabs, page) = (tabs_in(window, until), address_in(window, until));
        let place = |ours: &Same| tabs.iter().position(|tab| tab.button.is(&*ours.0));
        let nth = match tab.map(place) {
            _ if Instant::now() >= until => return Look::Silent,
            _ if tabs.is_empty() => None,
            Some(None) => return Look::Gone,
            Some(nth) => nth,
            // It named none before, and nobody knows which of these it was.
            None if tabs.len() > 1 => return Look::Silent,
            None => None,
        };
        let window = AppWindow {
            window: window.clone(),
            name: String::new(),
            tabs,
            page,
        };
        Look::Is(Seen { window, nth })
    }

    fn tab(&self) -> Option<&Tab> {
        self.window.tabs.get(self.nth?)
    }

    /// The page in the window is that of the tab.
    fn is_on(&self) -> bool {
        self.tab().is_none_or(|tab| tab.is_on == Some(true))
    }

    /// The page of the tab while another one is on, which is on again after that.
    /// `None`: nobody says which it is.
    fn visit(&self, ticket: &Ticket) -> Option<String> {
        let (tab, on) = (self.tab()?, self.window.tab_on()?);
        let page = Cell::new(None);
        // None is the right one, so the tab that was on comes back.
        let keep = |now: &str| {
            page.set(Some(now.to_owned()));
            false
        };
        shows(&self.window, tab, keep, ticket);
        // For a moment the window can still have the address of the other one.
        let (window, on) = (Same(self.window.window.clone()), Same(on.button.clone()));
        let is_back = || {
            let now = Seen::of(&window, Some(&on), Instant::now() + TELLS_WITHIN);
            matches!(now, Look::Is(now) if now.is_on() && now.window.page == self.window.page)
        };
        is_so_within(SHOWS_WITHIN, ticket, is_back);
        page.into_inner().filter(|page| Some(page) != self.window.page.as_ref())
    }
}

impl OnMac<'_> {
    pub(super) fn page_in(&mut self, app: Process, window: &Same, tab: Option<&Same>) -> Look<State> {
        if !self.runner.is_running(app) {
            return Look::Gone;
        }
        let seen = match Seen::of(window, tab, Instant::now() + TELLS_WITHIN) {
            Look::Is(seen) => seen,
            Look::Gone => return Look::Gone,
            Look::Silent => return Look::Silent,
        };
        let page = match seen.is_on() {
            true => seen.window.page,
            false if self.only_looks => None,
            false => seen.visit(self.ticket),
        };
        page.map_or(Look::Silent, |page| Look::Is(State::Page(Address(page))))
    }

    /// That tab has the page at this address again.
    pub(super) fn goes_back(
        &mut self,
        app: Process,
        window: &Same,
        tab: Option<&Same>,
        address: &Address,
    ) -> Result<(), Stays> {
        if !self.runner.is_running(app) {
            return Err(Stays::IsGone);
        }
        comes_on(self, app, window, tab)?;
        let is_back = || {
            let now = address_in(&window.0, Instant::now() + TELLS_WITHIN);
            now.is_some_and(|now| Address(now) == *address)
        };
        // Once more would be too far.
        if is_back() {
            return Ok(());
        }
        // This also keeps what was written in the page, and how far down they were.
        self.acts(app, Action::Press(vec!["cmd", "["]))?;
        if is_so_within(SHOWS_WITHIN, self.ticket, is_back) {
            return Ok(());
        }
        // As whether to leave a page with something written in it.
        let front = shown_by(&self.runner.desk.glance(app.pid));
        if front.is_some_and(|front| asks(&front)) {
            return Err(self.hears_no(app));
        }
        match goes_by_its_field(self, app, window, tab, address) && is_so_within(SHOWS_WITHIN, self.ticket, is_back) {
            true => Ok(()),
            false => Err(self.stays(Stays::DidNotWork)),
        }
    }
}

/// The tab is on in its window, and that has the keys of its app: only then are they
/// for this page.
fn comes_on(mac: &OnMac<'_>, app: Process, window: &Same, tab: Option<&Same>) -> Result<(), Stays> {
    let seen = match Seen::of(window, tab, Instant::now() + SHOWS_WITHIN) {
        Look::Is(seen) => seen,
        Look::Gone => return Err(Stays::IsGone),
        Look::Silent => return Err(mac.stays(Stays::DidNotWork)),
    };
    comes_first(mac, app, &window.0);
    let has_come = |page: &str| seen.window.page.as_deref() != Some(page);
    let goes_to = |tab| shows(&seen.window, tab, has_come, mac.ticket);
    let is_on = seen.is_on() || seen.tab().is_some_and(goes_to);
    let root = mac.runner.desk.glance(app.pid);
    // Another window can have them, or what this one asks.
    let has_the_keys = || {
        let now = Seen::of(window, tab, Instant::now() + TELLS_WITHIN);
        matches!(now, Look::Is(now) if now.is_on())
            && !asks(&window.0)
            && shown_by(&root).is_some_and(|front| front.is(&*window.0))
    };
    match is_on && is_so_within(SHOWS_WITHIN, mac.ticket, has_the_keys) {
        true => Ok(()),
        false => Err(mac.stays(Stays::DidNotWork)),
    }
}

/// The address goes into the field that shows the one of the page. That brings the
/// browser to the front, so it has to be there already. Whether it was sent off: while
/// the user writes in the field, nobody finds it.
fn goes_by_its_field(mac: &mut OnMac<'_>, app: Process, window: &Same, tab: Option<&Same>, address: &Address) -> bool {
    let scope = mac.only_in(app).filter(|scope| scope.mode == Mode::Drive);
    let (Some(scope), Some(its)) = (scope, mac.runner.desk.running(app.pid)) else {
        return false;
    };
    let Look::Is(seen) = Seen::of(window, tab, Instant::now() + TELLS_WITHIN) else {
        return false;
    };
    let Some(page) = seen.window.page.as_deref().filter(|_| seen.is_on()) else {
        return false;
    };
    let there = (&its, &seen.window);
    let is_sent = mac
        .runner
        .open_over(page, &address.0, there, &scope, mac.ticket)
        .is_some();
    if !is_sent {
        // Its key can be down still.
        mac.runner.let_go();
    }
    is_sent
}
