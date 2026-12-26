//! What every part of the Mac app knows of the Mac: places on its screens,
//! apps, windows and what accessibility says of them. [`Desk`] is what the
//! parts ask for; [`Mac`] is the one behind it, and tests have their own.
//!
//! What calls macOS is compiled there alone. All else is plain Rust, and tested
//! on a Linux, too.
#![cfg(unix)]

mod desk;
mod element;
mod own;
mod place;
mod process;
mod reopen;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod tidy;
mod under;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod event;
#[cfg(target_os = "macos")]
mod internet;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod main_thread;
#[cfg(target_os = "macos")]
mod others;
#[cfg(target_os = "macos")]
mod ours;

pub use desk::{App, Desk, MENU_BAR, MENU_BOX, OVERLAY, Window};
pub use element::{Answer, Attribute, Element, Facts, Handle, Unanswered};
pub use own::OwnWindows;
pub use place::{Display, Mapping, Point, Rect};
pub use process::Process;
pub use reopen::Reopen;
pub use tidy::tidy_after;

#[cfg(target_os = "macos")]
pub use event::{EVENT_TAG, address};
#[cfg(target_os = "macos")]
pub use internet::Internet;
#[cfg(target_os = "macos")]
pub use mac::{Mac, browse, clicks, is_locked, root_of};
#[cfg(target_os = "macos")]
pub use main_thread::{ask_on_main, spawn_on_main};
#[cfg(target_os = "macos")]
pub use others::show_to_others;
#[cfg(target_os = "macos")]
pub use ours::{OVERLAY_ID, Ours};
