//! What the words of a step say of it, before anybody writes a line for it.

use super::{Early, Why};

/// Whether a hand may try that `step` of what they `said`. Each line of it is
/// asked about again.
pub fn of_words(_said: &str, _step: &str) -> Early {
    Early::Waits(Why::Unknown)
}
