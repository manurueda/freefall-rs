//! What Dardo sees of this Mac: pictures of the screen or of one app, and
//! what accessibility lists in them. A picture leaves only when every password
//! field that is known is black in it; while that is in doubt, none does. The apps
//! that keep passwords are black as a whole, and nothing is listed of them.
//!
//! What calls macOS is compiled there alone. All else is plain Rust, and tested
//! on a Linux, too.
#![cfg(unix)]
#![cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "only `watch` calls most of it"))]

mod aim;
mod audience;
mod budget;
mod camera;
mod closed;
mod elements;
mod gate;
mod hold;
mod hurried;
mod jpeg;
mod pace;
mod pixels;
mod plan;
mod secrets;
mod seen;
#[cfg(feature = "testing")]
pub mod testing;
mod watcher;

#[cfg(target_os = "macos")]
mod stream;
#[cfg(target_os = "macos")]
mod watch;

pub use closed::is_closed;
pub use elements::{
    Row, Table, bundle_of, clicked, focus, search, secure_fields, table, under, under_with_link, words_of,
};
pub use hold::Hold;
pub use pace::Acted;
pub use secrets::Scope;
pub use seen::{Lost, Options, Seen, Shot, Sight};

#[cfg(target_os = "macos")]
pub use secrets::typing;
#[cfg(target_os = "macos")]
pub use stream::is_unanswered;
#[cfg(target_os = "macos")]
pub use watch::{Eyes, undo_a_crash, watch};
