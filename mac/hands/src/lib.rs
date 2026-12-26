//! Runs the agent's lines on this Mac: mouse, keys, accessibility, opening
//! things, the clipboard. The user's own hands come first: they stop it
//! between two events.
//!
//! What calls macOS is compiled there alone. All else is plain Rust, and tested
//! on a Linux, too.
#![cfg(unix)]
#![cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "only a Mac calls some of it"))]

mod address;
mod aim;
mod brake;
mod came_up;
mod chords;
mod echo;
mod field;
mod find;
pub mod keys;
mod layout;
mod menus;
mod open_now;
mod order;
mod pace;
mod pages;
mod places;
mod plan;
mod poster;
mod question;
mod runner;
mod runs;
mod sections;
mod tabs;
mod takeover;
mod tap;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod touched;
mod twice;
mod unread;
mod view;
mod web;
mod worker;
mod workspace;

#[cfg(target_os = "macos")]
mod bundle;
#[cfg(target_os = "macos")]
mod shortcuts;

pub use brake::Brake;
pub use find::unchanged;
pub use layout::Stroke;
pub use menus::{MenuCommand, command, commands};
pub use open_now::names_open_now;
pub use order::{Action, Done, Order, Refusal, Scope, Target, Use};
pub use places::Place;
pub use plan::{Event, Input, To};
pub use poster::Poster;
pub use question::{Question, asked_by};
pub use runner::{Keeping, Runner};
pub use takeover::{Stops, Tolerance};
pub use tap::Takeover;
pub use touched::Touched;
pub use twice::Twice;
pub use unread::Sent;
pub use worker::{Hands, TookBack, Work};
pub use workspace::{Itself, Opened, Opening, Tell, Workspace};

#[cfg(target_os = "macos")]
pub use layout::{Following, Layout};
#[cfg(target_os = "macos")]
pub use places::installed_apps;
#[cfg(target_os = "macos")]
pub use poster::Quartz;
#[cfg(target_os = "macos")]
pub use tap::Tap;
#[cfg(target_os = "macos")]
pub use workspace::MacWorkspace;
