//! What a hand and the list have to say to each other.

use dardo_lines::LineId;
use dardo_undo::Taken;
use futures_util::future::LocalBoxFuture;

use crate::entry::{Hand, Hold, Id, What};
use crate::quest::{Finding, Quest};

/// The list, as a hand sees it.
pub trait Work {
    /// All that this hand may do now, in the order in which to do it. From then on
    /// it has them. Dropping the answer takes nothing.
    fn next(&self, hand: Hand) -> LocalBoxFuture<'_, Vec<Given>>;

    /// What becomes of one that the hand has, or of which it holds a line that
    /// `Waits`.
    fn news(&self, id: Id) -> LocalBoxFuture<'_, Turn>;

    /// A line of it has ended, whatever came of that.
    fn did(&self, id: Id, did: Did);

    /// The hand has it no longer.
    fn ends(&self, id: Id, how: Ended);

    /// Whether what cannot be taken back may go out for it.
    fn has_finished(&self, id: Id) -> bool;

    /// The number of the order that it belongs to. 0: nobody knows that entry.
    fn order(&self, id: Id) -> u32;

    /// The lines that ran for it until now, in the order in which they ended.
    fn ran(&self, _: Id) -> Vec<LineId> {
        vec![]
    }

    /// Whether that text is to go out: its sending is on the list, and still open.
    fn goes_out(&self, _: Id) -> bool {
        false
    }
}

/// What a hand is given to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Given {
    pub id: Id,
    pub what: What,
    /// All that they said in this order, word for word. Only this counts as what
    /// they asked for: the words of the step are not theirs.
    pub said: String,
    /// They named it, so it comes to the front. What they did not name happens
    /// behind their windows.
    pub is_named: bool,
    pub found: Vec<(Quest, Finding)>,
    /// When there are any: put these back in this order, and do nothing else.
    pub undoes: Vec<LineId>,
}

/// What becomes of an entry that a hand has. After the first two an Operator
/// stops, says that it gives it back and asks for the next one. The writer goes on
/// with the text as it is now.
#[derive(Debug, Clone, PartialEq)]
pub enum Turn {
    /// It is this now.
    Changes(What),
    TakenBack,
    /// They have finished, so what waited for that may go out.
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Did {
    pub line: LineId,
    /// What it was done in, if anybody knows.
    pub on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// With words for them that they have not seen yet, or none.
    Done(String),
    /// The same.
    Failed(String),
    /// They were asked this.
    Asks(String),
    /// It is written, and may go out only when they have finished.
    Wrote(String),
    /// The rest of it has to wait until they have finished. The hand may hold the
    /// line that goes out then: it hears more of it until the entry is given out
    /// again.
    Waits(Hold),
    /// It is not done, and somebody may take it again. When the writer says so, an
    /// Operator does it.
    GivesBack,
    Undone(Vec<Taken>),
}
