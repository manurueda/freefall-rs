//! What has happened to the list, for whoever shows it, counts it or keeps it.

use dardo_lines::LineId;

use crate::entry::Id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Added(Id),
    /// Its words, or where it goes.
    Changed(Id),
    /// It is in another state.
    Is(Id),
    Ran(Id, LineId),
    /// They have finished: all that is on the list may go out.
    Finished,
    /// They had not: they say more.
    GoesOn,
    /// Nothing of that order is left to do.
    Over(u32),
    /// Nobody can take these back any more.
    Forgotten(Vec<LineId>),
}
