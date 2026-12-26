//! What only the services of the Mac can do: open things, end an app, and the clipboard.

#[cfg(target_os = "macos")]
mod this_mac;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use dardo_lines::itself::Part;

use crate::order::Refusal;
use crate::places::Place;
#[cfg(target_os = "macos")]
pub use this_mac::MacWorkspace;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opening {
    Place(Place),
    /// `with`: the app for it. `None`: the one the user chose for such links.
    Link {
        url: String,
        with: Option<PathBuf>,
    },
}

/// The app that something opened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub pid: i32,
    pub name: String,
    /// It has a place in the Dock.
    pub in_dock: bool,
    /// The number of the window, of Dardo itself: another one of it may be
    /// there already.
    pub window: Option<u32>,
}

/// Who hears the number of a window, once it is open. `None`: it does not open.
pub type Tell = Box<dyn FnOnce(Option<u32>) + Send>;

/// The windows of Dardo itself. Only the program can open them, and knows what
/// they ask.
pub trait Itself {
    /// `in_front`: the user has it before them then.
    fn open(&self, part: Part, in_front: bool, tell: Tell);
    /// What they ask goes away, as if the user had pressed Cancel there. `tell`
    /// hears whether one of them asked anything.
    fn cancel(&self, tell: Box<dyn FnOnce(bool) + Send>);
}

pub trait Workspace {
    fn find(&self, name: &str) -> Option<Place>;
    /// The apps that are called nearly so.
    fn like(&self, name: &str) -> Vec<String>;
    fn bundle_id(&self, app: &Path) -> Option<String>;
    /// The app opens web pages in general, not only some links.
    fn is_browser(&self, app: &Path) -> bool;
    /// `front`: and brings it forward. What comes out of it is there when the
    /// Mac says so; `None` when it does not open.
    fn open(&self, what: &Opening, front: bool) -> Result<Receiver<Option<Opened>>, Refusal>;
    /// Asks the app with that process id to end, as Quit in its menu does: it can ask
    /// the user something first. Whether it could be asked.
    fn ends(&self, app: i32) -> bool;
    /// What the windows of Dardo itself ask goes away. Whether they asked
    /// anything comes out once it has gone.
    fn cancel_ours(&self) -> Receiver<bool>;
    /// Whether the clipboard has the picture now.
    fn copy(&self, png: &[u8]) -> bool;
    /// Another number each time that something else is in it.
    fn clipboard(&self) -> isize;
}
