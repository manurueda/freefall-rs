//! Which key types a character on the user's keyboard. Key codes are places:
//! code 0 is "a" on one keyboard and "q" on another, and there cmd+a would be
//! cmd+q.

#[cfg(target_os = "macos")]
mod this_mac;

#[cfg(target_os = "macos")]
pub use this_mac::{Following, Layout};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub code: u16,
    /// The modifiers the character needs (`CGEventFlags`).
    pub flags: u64,
}
