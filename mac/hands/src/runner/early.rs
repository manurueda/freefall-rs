//! A line that begins while the user still talks, and why it waits though it could go back: the reasons that only the app
//! sees. In doubt it waits.

mod apps;
mod script;

use std::path::Path;
use std::time::{Duration, Instant};

use dardo_protocol::{Mode, NotDone};
use dardo_system::{App, Point, Process, Window};

pub(super) use self::apps::is_called_a_chat;
use self::script::is_script;
use super::send::LOOK;
use super::{Keeping, Runner};
use crate::address::is_page;
use crate::brake::{Brake, Ticket};
use crate::order::{Action, Done, Order, Refusal, Scope};
use crate::places::{self, Place};
use crate::plan::{Route, To};
use crate::workspace::Opening;

/// Whoever has pressed nothing for so long is not typing any more.
pub(super) const QUIET: Duration = Duration::from_millis(1500);

/// Whoever talks for so long after their last key may still go on writing where they were.
const GOES_ON: Duration = Duration::from_secs(30);

impl Runner {
    /// Does the order while they still talk, or says that it waits.
    pub(super) fn run_early(
        &mut self,
        line: Keeping,
        order: &Order,
        scope: &Scope,
        sends: bool,
        ticket: &Ticket,
    ) -> Result<Done, Refusal> {
        let way = match order {
            // To close the tab that was read, that one comes up once more.
            Order::HasRead => None,
            _ if self.hands_are_busy(ticket) => None,
            _ => self.without_the_pointer(order, scope),
        };
        let Some((order, its)) = way else {
            self.let_go();
            return Err(unknown().unless_stopped(ticket));
        };
        let goes_on = self.app;
        let done = self.run_kept(line, &order, &its, sends, ticket);
        if its.mode != scope.mode {
            // No line in front says where the next keys go.
            self.app = goes_on;
        }
        done
    }

    /// Asked right before something comes to the front, or shows something else there. While they still talk it may not
    /// when it `acts` by itself, or when their hands have gone to work since the line began.
    pub(super) fn may_come_up(&mut self, acts: impl FnOnce(&Runner) -> bool, ticket: &Ticket) -> Result<(), Refusal> {
        if self.is_early && (acts(self) || self.hands_are_busy(ticket)) {
            // Whoever is told so may go on by another way. The line is over all the same.
            if let Some(keeper) = &mut self.keeper {
                keeper.refuses();
            }
            return Err(unknown());
        }
        Ok(())
    }

    /// Whether they may be typing or dragging. If another window came to the front then, their next keys would land
    /// there: the rest of a password, in a chat. It waits until their hands are quiet, if that comes within [`QUIET`].
    pub(super) fn hands_are_busy(&self, ticket: &Ticket) -> bool {
        let asked = Instant::now();
        loop {
            let is_heard = self.hears_them();
            let last = self.touched.last();
            // After whatever they press or let go of from now on, they are not quiet in time.
            let go_on = self.touched.holds_a_button() || last.is_some_and(|last| last > asked);
            if !is_heard || go_on {
                return true;
            }
            let left = last.map_or(Duration::ZERO, |last| QUIET.saturating_sub(last.elapsed()));
            if !ticket.rest(left.min(LOOK)) {
                return true;
            }
            if left.is_zero() {
                return false;
            }
        }
    }

    /// Whether they may go on writing where the caret is. Taken elsewhere, the rest of a password would go into a search,
    /// and half a name in a mail would become whoever the program had completed it to. Nobody waits here.
    pub(super) fn they_may_be_writing(&self) -> bool {
        let goes_on = |last: Instant| last.elapsed() < GOES_ON;
        !self.hears_them() || self.touched.last_key().is_some_and(goes_on)
    }

    /// While a password field has the keys, macOS tells no tap of them.
    fn hears_them(&self) -> bool {
        self.touched.is_heard() && !self.desk.types_in_secret()
    }

    /// Whether it may do something as soon as it opens, which nobody can take back.
    pub(super) fn acts_by_itself(&self, opening: &Opening) -> bool {
        match opening {
            Opening::Place(Place::App(app)) | Opening::Link { with: Some(app), .. } => self.acts_when_it_comes_up(app),
            // Nobody knows yet which program the Mac opens it in. For a page it is a browser.
            Opening::Place(Place::File(_)) => true,
            Opening::Link { url, with: None } => !is_page(url),
            // What would run something by its path is refused before.
            Opening::Place(Place::Folder(_) | Place::Program(_) | Place::Page(_) | Place::Itself(_)) => false,
        }
    }

    /// The same of a program. A chat, a window with one and a script do so each time, and any other only when it starts,
    /// unless it is known to do nothing then.
    fn acts_when_it_comes_up(&self, app: &Path) -> bool {
        let shows_one = |app: &App| self.titles(app.pid).any(|title| is_called_a_chat(&title));
        let may_come = match self.program_from(app) {
            Some(running) => !is_chat(&running) && !shows_one(&running),
            None => self.workspace.bundle_id(app).is_some_and(|id| apps::may_start(&id)),
        };
        !may_come || is_script(app)
    }

    /// The program that runs from there. The disk is asked only when none has that very path: one can be a link to the
    /// other.
    fn program_from(&self, path: &Path) -> Option<App> {
        let running = self.desk.apps();
        let by = |is_it: fn(&Path, &Path) -> bool| {
            let is_there = |app: &&App| app.path.as_deref().is_some_and(|its| is_it(its, path));
            running.iter().find(is_there)
        };
        by(|one, other| one == other).or_else(|| by(places::is_same)).cloned()
    }

    /// The same line, so that their pointer stays where it is. `None`: there is no such way, and it waits.
    ///
    /// A wheel turns in the window that is right there, as behind the others. That leaves `app` at the program of that
    /// window, which no line in `Drive` does: whoever runs it puts back what was there before.
    pub(super) fn without_the_pointer(&self, order: &Order, scope: &Scope) -> Option<(Order, Scope)> {
        match order.clone() {
            Order::Act(wheel @ Action::Scroll { .. }) if scope.mode == Mode::Drive => {
                let behind = Scope {
                    mode: Mode::Background,
                    ..scope.clone()
                };
                self.turns_behind(&wheel, scope).then_some((Order::Act(wheel), behind))
            }
            Order::Act(action) if scope.mode == Mode::Drive && action.place().is_some() => None,
            Order::Use(mut it) => {
                // A field that does not take the keys would get a click in its middle, and a link may be there.
                it.only_ax = true;
                Some((Order::Use(it), scope.clone()))
            }
            order => Some((order, scope.clone())),
        }
    }

    /// Whether a program that the line is for has a window right there, in which the wheel turns without the pointer.
    fn turns_behind(&self, wheel: &Action, scope: &Scope) -> bool {
        let there = wheel.place().and_then(|at| self.with_a_window_at(at));
        let Some(there) = there else { return false };
        let is_for_it = scope
            .app
            .as_ref()
            .is_none_or(|only| self.process_of(only) == Some(there));
        // A key that a line holds is down for the whole Mac. A wheel for one program is refused then, and the key let go.
        let is_held_elsewhere = self.held.is_elsewhere(Route::all(To::Process(there.pid)));
        // It is refused, too, where a window to pick a file in hears only the pointer. To ask that presses nothing, so
        // there is nothing to stop.
        let is_refused = || self.in_a_panel(wheel, there, &Brake::default().ticket()).is_err();
        is_for_it && !is_held_elsewhere && !is_refused()
    }

    /// The program whose window takes a click there. The menu bar is of none, and what Dardo shows over the screen is for
    /// the user.
    fn with_a_window_at(&self, at: Point) -> Option<Process> {
        let is_of_none = |window: &Window| window.is_menu_bar() || window.is_icon() || window.is_overlay();
        let window = self.desk.clicked(at).filter(|window| !is_of_none(window))?;
        self.desk.process(window.pid)
    }
}

/// What was written last in it counts as read once it comes up, by its own name or by that of a tab or a window. A page
/// that was put into the Dock has only the name.
pub(super) fn is_chat(app: &App) -> bool {
    app.bundle.as_deref().is_some_and(apps::is_chat) || is_called_a_chat(&app.name)
}

/// The line waits until they have finished.
pub(super) fn unknown() -> Refusal {
    Refusal::saying(NotDone::OnlyAfterTheEnd, "unknown")
}
