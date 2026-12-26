//! One thing that they want, and how far it is.

use dardo_gate::early::Why;
use dardo_lines::LineId;
use dardo_undo::Taken;
use dardo_writer::Text;
use tokio::time::Instant;

use crate::quest::Quest;

/// Names an entry for good: none comes twice while the session lives.
pub type Id = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: Id,
    /// The numbers under which the Director wrote parts of it down, when one hand
    /// does all of it. Then only these count for the Director, and `id` may be one
    /// of them. Empty: its own number counts.
    pub also: Vec<Id>,
    pub by: By,
    pub what: What,
    /// The numbers of the sentences that it comes from.
    pub from: Vec<u64>,
    /// What came before it in the same order.
    pub after: Vec<Id>,
    pub state: State,
    /// Whoever wrote it down says that it can be taken back. The gate looks at
    /// each line of it all the same.
    pub is_early: bool,
    /// The lines that ran for it, in the order in which they ended. They stay
    /// when it is done: it may be taken back.
    pub ran: Vec<LineId>,
    /// When a hand took it up first.
    pub began: Option<Instant>,
    /// They had finished, and then asked for this as well.
    pub is_added: bool,
    /// The number of the order that it belongs to.
    pub order: u32,
}

/// Who wants it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    /// The user said it.
    Voice,
    /// The user typed it.
    Typed,
    /// Another program asked for it. This is its name.
    Program(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// All that they said or typed, word for word. Whoever does it finds out what
    /// it takes.
    Whole(String),
    /// One step, in their language and as they would say it alone.
    Do(String),
    /// They ask that, and whoever talks with them says it.
    Answer(String),
    /// Somebody looks it up, beside the work.
    Find(Quest),
    /// Something written, and to whom or where. It grows while they talk.
    Text { to: String, text: Text },
    /// That text goes out.
    Send(Id),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// It may begin as soon as a hand is free.
    Now,
    /// It waits until they have finished.
    Ready(Hold),
    /// A hand has it.
    Taken(Hand),
    /// Its hand asked them this, and waits.
    Asks(String),
    /// With a few words for them, or none.
    Done(String),
    Failed(String),
    /// Nobody wants it any more. What it did until then stays, unless they want
    /// that back.
    Dropped,
    /// What it did is put back.
    Undoing,
    Undone(Vec<Taken>),
    /// From before Dardo ended. It begins only when they want it again.
    Left,
}

/// Why it waits for the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Whoever wrote it down says that it cannot be taken back.
    SaidSo,
    Gate(Why),
    /// It needs something in front of the user that is behind other windows.
    Front,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand {
    /// 0 is the one that talks with the user.
    Operator(u8),
    Writer,
    Scout(u8),
}

impl Entry {
    /// One that the user said, and that may begin.
    pub fn new(id: Id, what: What) -> Entry {
        Entry {
            id,
            also: vec![],
            by: By::Voice,
            what,
            from: vec![],
            after: vec![],
            state: State::Now,
            is_early: true,
            ran: vec![],
            began: None,
            is_added: false,
            order: 1,
        }
    }
}

impl State {
    /// Something is still to come of it.
    pub fn is_open(&self) -> bool {
        matches!(
            self,
            State::Now | State::Ready(_) | State::Taken(_) | State::Asks(_) | State::Undoing
        )
    }

    /// For whoever counts them.
    pub const fn name(&self) -> &'static str {
        match self {
            State::Now => "now",
            State::Ready(_) => "ready",
            State::Taken(_) => "taken",
            State::Asks(_) => "asks",
            State::Done(_) => "done",
            State::Failed(_) => "failed",
            State::Dropped => "dropped",
            State::Undoing => "undoing",
            State::Undone(_) => "undone",
            State::Left => "left",
        }
    }
}
