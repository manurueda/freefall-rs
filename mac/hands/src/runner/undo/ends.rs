//! An app that came up with a line ends again, as when the user chooses Quit. When it
//! asks something first, such as whether to save, it stays: nothing is lost for that.

use std::process;
use std::time::{Duration, Instant};

use dardo_system::Process;
use dardo_undo::Stays;

use super::OnMac;
use crate::question::asks;
use crate::runner::send::{FORWARD, LOOK, is_so_within};
use crate::tabs::shown_by;

/// For an app to put away what it has open.
const ENDS_WITHIN: Duration = Duration::from_secs(3);

impl OnMac<'_> {
    /// Waits until it has ended.
    pub(in crate::runner) fn quits(&mut self, app: Process) -> Result<(), Stays> {
        if !self.runner.is_running(app) {
            return Ok(());
        }
        if app.pid == process::id() as i32 {
            return Err(self.stays(Stays::DidNotWork));
        }
        // Many ask which file to open as they come up. That is no question about their end.
        let had_asked = self.asks_something(app);
        if !self.ticket.holds() || !self.runner.workspace.ends(app.pid) {
            return Err(self.stays(Stays::DidNotWork));
        }
        let until = Instant::now() + ENDS_WITHIN;
        while self.runner.is_running(app) {
            if !had_asked && self.asks_something(app) {
                return Err(self.hears_no(app));
            }
            if Instant::now() >= until || !self.ticket.rest(LOOK) {
                return Err(self.stays(Stays::DidNotWork));
            }
        }
        // macOS calls the next one forward a moment later, and until then nobody is in front.
        is_so_within(FORWARD, self.ticket, || self.runner.front().is_some());
        Ok(())
    }

    fn asks_something(&self, app: Process) -> bool {
        shown_by(&self.runner.desk.glance(app.pid)).is_some_and(|front| asks(&front))
    }
}
