//! What the Director writes: a line for each thing that follows from what they
//! said.

use crate::entry::{Id, What};
use crate::quest::Quest;

/// The number is the one that the entry has or gets.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// It can be taken back, so it may begin.
    Now(Id, Step),
    Find(Id, Quest),
    /// It waits until they have finished.
    Ready(Id, Step),
    /// A text to somebody, or for some place. It has no words yet.
    Text(Id, String),
    /// More for that text.
    Add(Id, Part),
    /// All of the step, as it is now.
    Change(Id, Step),
    /// Other words for what came from that sentence into the text.
    Mend(Id, u64, String),
    /// They do not want it.
    Undo(Id),
    /// Nor anything else of what they asked for.
    UndoAll,
    /// It is not clear yet what they want.
    Wait,
    /// Nothing follows from it, or the list has it already.
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// In their language, as they would say it alone.
    Do(String),
    /// That text goes out.
    Send(Id),
    Answer(String),
}

/// A part of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// The sentence with that number, as they said it.
    Said(u64),
    Words(String),
}

impl Line {
    /// The number of the entry that it speaks of, if it is about one.
    pub(crate) fn about(&self) -> Option<Id> {
        match self {
            Line::Now(id, _)
            | Line::Find(id, _)
            | Line::Ready(id, _)
            | Line::Text(id, _)
            | Line::Add(id, _)
            | Line::Change(id, _)
            | Line::Mend(id, ..)
            | Line::Undo(id) => Some(*id),
            Line::UndoAll | Line::Wait | Line::Done => None,
        }
    }
}

impl From<Step> for What {
    fn from(step: Step) -> What {
        match step {
            Step::Do(words) => What::Do(words),
            Step::Send(text) => What::Send(text),
            Step::Answer(question) => What::Answer(question),
        }
    }
}
