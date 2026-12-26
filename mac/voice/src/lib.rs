//! What Dardo hears and says on this Mac: the microphone, and who else uses
//! one, the voice of the agent, Apple's speech recognition. And the small
//! services of the system around them: permissions, opening at login.
//!
//! What calls macOS is compiled there alone. All else is plain Rust, and tested
//! on a Linux, too.
#![cfg(unix)]
#![cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "only a Mac calls most of it"))]

mod chunks;
mod inputs;
mod link;
pub mod login_item;
mod microphone;
mod others;
mod permission;
mod player;
mod resample;
mod ring;
mod watch;
mod whom;

#[cfg(target_os = "macos")]
mod core_audio;
#[cfg(target_os = "macos")]
mod lid;
#[cfg(target_os = "macos")]
mod reader;
#[cfg(target_os = "macos")]
mod recognizer;
#[cfg(target_os = "macos")]
mod speaker;

pub use chunks::Samples;
pub use inputs::Input;
pub use microphone::{Heard, Lost, Microphone};
pub use permission::{Access, Permission};
pub use watch::{Alarm, Watch};
pub use whom::Whom;

#[cfg(target_os = "macos")]
pub use inputs::inputs;
#[cfg(target_os = "macos")]
pub use others::Others;
#[cfg(target_os = "macos")]
pub use player::Player;
#[cfg(target_os = "macos")]
pub use reader::{Reader, Voice, voices};
#[cfg(target_os = "macos")]
pub use recognizer::transcribe;
