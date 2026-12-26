//! Which app is in front, and which element of an app has its keys.

use std::time::{Duration, Instant};

use dardo_protocol::Mode;
use dardo_system::{Answer, Attribute, Handle, Process, Unanswered};
use dardo_undo::{Look, Stays};

use super::{OnMac, Same, State};
use crate::runner::ours::is_us;
use crate::runner::send::{FORWARD, is_so_within};

/// For an app to say how something is. Half an answer is worse than none, so what
/// comes later counts as silence.
pub(super) const TELLS_WITHIN: Duration = Duration::from_millis(150);

impl OnMac<'_> {
    pub(super) fn app_in_front(&self) -> Look<State> {
        // Nobody works in Dardo itself.
        let front = self.runner.front().filter(|app| !is_us(*app));
        front.map_or(Look::Silent, |app| Look::Is(State::App(app)))
    }

    /// That one is in front again.
    pub(super) fn brings(&mut self, app: Process) -> Result<(), Stays> {
        let desk = &*self.runner.desk;
        let its = desk.running(app.pid).filter(|_| self.runner.is_running(app));
        let its = its.ok_or(Stays::IsGone)?;
        if self.runner.is_front(app) {
            return Ok(());
        }
        if self.mode != Mode::Drive || !self.ticket.holds() {
            return Err(self.stays(Stays::DidNotWork));
        }
        let mut windows = desk.windows().into_iter();
        let is_called = match windows.any(|window| window.pid == app.pid && window.is_ordinary()) {
            true => self.runner.call_forward(&its).is_ok(),
            // For one that has none, that opens a new one.
            false => desk.glance(app.pid).set("AXFrontmost", Attribute::Flag(true)),
        };
        match is_called && self.runner.comes_forward(app, self.ticket) {
            true => Ok(()),
            false => Err(self.stays(Stays::DidNotWork)),
        }
    }

    pub(super) fn has_the_keys(&self, app: Process) -> Look<State> {
        if !self.runner.is_running(app) {
            return Look::Gone;
        }
        let until = Instant::now() + TELLS_WITHIN;
        let told = self.runner.desk.glance(app.pid).ask(&["AXFocusedUIElement"]).pop();
        match told {
            Some(Ok(element)) if Instant::now() < until => {
                Look::Is(State::Keys(element.and_then(Attribute::element).map(Same)))
            }
            _ => Look::Silent,
        }
    }

    /// The keys of that app go to this element again.
    pub(super) fn gives_the_keys(&mut self, app: Process, element: &Handle) -> Result<(), Stays> {
        if !self.runner.is_running(app) || is_there(element) == Look::Gone {
            return Err(Stays::IsGone);
        }
        let had_them = self.runner.field.clone();
        let root = self.runner.desk.glance(app.pid);
        let has_them = || root.focused().is_some_and(|now| now.is(&**element));
        if self.runner.focus(element, self.ticket) && is_so_within(FORWARD, self.ticket, has_them) {
            return Ok(());
        }
        // Else the next text would go into it all the same.
        self.runner.field = had_them;
        Err(self.stays(Stays::DidNotWork))
    }
}

/// Whether an element is there that somebody saw before.
pub(super) fn is_there(element: &Handle) -> Look<()> {
    match element.ask(&["AXRole"]).pop() {
        Some(Ok(Some(_))) => Look::Is(()),
        Some(told) if is_silence(&told) => Look::Silent,
        // Whatever is there has a role.
        _ => Look::Gone,
    }
}

/// Whether its app says nothing about one of these. A no is an answer.
pub(super) fn keeps_silent(element: &Handle, names: &[&str]) -> bool {
    element.ask(names).iter().any(is_silence)
}

fn is_silence(told: &Answer<Attribute>) -> bool {
    matches!(told, Err(Unanswered::NoReply | Unanswered::NotAllowed))
}
