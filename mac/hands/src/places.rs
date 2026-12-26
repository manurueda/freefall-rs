//! What the user calls by a name: an app, a folder, a page of System Settings
//! or a window of Dardo itself, and what lies at a path. Only what is there and
//! has that name, never the nearest one. An app wins: "Music" is both, and
//! "Music folder" says which.

#[cfg(target_os = "macos")]
mod this_mac;

use std::fs;
use std::path::{Path, PathBuf};

use dardo_lines::itself::Part;

use crate::pages::Page;
#[cfg(target_os = "macos")]
pub use this_mac::{Places, bundle_id, installed_apps};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Folder(PathBuf),
    /// Its app shows it, and runs nothing for that.
    File(PathBuf),
    /// By its path it never opens. See [`crate::runs`].
    Program(PathBuf),
    App(PathBuf),
    /// In [`SETTINGS`].
    Page(Page),
    Itself(Part),
}

/// The app that shows the pages.
pub const SETTINGS: &str = "/System/Applications/System Settings.app";

/// Also when one is a link to the other, as Safari's is.
pub fn is_same(one: &Path, other: &Path) -> bool {
    one == other || matches!((fs::canonicalize(one), fs::canonicalize(other)), (Ok(one), Ok(other)) if one == other)
}

/// Without the ".app".
pub fn plain_name(app: &Path) -> String {
    app.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
