//! Events on their way to the Mac or to one of its processes.

#[cfg(target_os = "macos")]
mod this_mac;

use dardo_lines::keys::Key;

use crate::order::Refusal;
use crate::plan::{Event, To};
#[cfg(target_os = "macos")]
pub use this_mac::Quartz;

pub trait Poster {
    fn post(&mut self, event: &Event, to: To) -> Result<(), Refusal>;
    /// The keys that menus have for these on the user's keyboard. `None`: the
    /// same ones.
    fn in_menus(&self, keys: &[Key]) -> Option<Vec<Key>>;
}
