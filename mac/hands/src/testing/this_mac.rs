//! The real hands, for a test on the Mac it runs on.

use std::sync::Arc;

use dardo_system::{Desk, OwnWindows};

use super::NoWindows;
use crate::layout::Layout;
use crate::poster::Quartz;
use crate::runner::Runner;
use crate::workspace::MacWorkspace;

/// What it runs is done on this Mac.
pub fn real_runner(desk: Arc<dyn Desk>, layout: Layout) -> Runner {
    let poster = Quartz::new(desk.clone(), layout);
    let workspace = MacWorkspace::new(desk.clone(), Box::new(NoWindows));
    Runner::new(desk, OwnWindows::default(), Box::new(poster), Box::new(workspace))
}
