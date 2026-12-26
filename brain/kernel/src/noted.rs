//! What everybody who has a part in an order tells of it, so that it can be
//! counted: when it began, when it was over, and what of it was in vain.
//!
//! Numbers, and names that stand in the code. There is no place here for a word
//! of the user, the name of an app or what stands on the screen, and none is to
//! be made.

use tokio::time::Instant;

use crate::Tokens;

/// Whoever counts. It takes the moment itself, so a thing is told when it
/// happens.
pub trait Notes {
    fn note(&self, what: Noted);
}

/// Nobody counts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoNotes;

impl Notes for NoNotes {
    fn note(&self, _: Noted) {}
}

/// Who asks a model, or does something. Each of them asks one question at a
/// time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    /// A hand. 0 is the one that talks with the user.
    Operator(u8),
    Director,
    Writer,
    Scout(u8),
    /// Nobody was asked: the words were enough.
    Quick,
    /// Whoever judges what a model wants, or looks at the screen once more for
    /// it.
    Reader,
}

/// What came of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Answer {
    /// A line or a word of it was used.
    Used,
    /// Nothing of it was, whether it came to its end or not.
    ThrownAway,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noted {
    /// The user said one more sentence.
    Sentence {
        number: u64,
        letters: u32,
        /// Its first and its last sound.
        began: Instant,
        ended: Instant,
        /// The one before had only seemed to be over.
        goes_on: bool,
        /// So many before it were heard wrong, and this stands in their place.
        replaces: u32,
    },
    /// Nothing changes that sentence any more.
    Stands(u64),
    /// They are taken to have finished.
    Finished,
    /// They had not: they talk again.
    GoesOn,
    /// A question goes out to a model, with so many sentences of theirs that it
    /// had not seen yet.
    Asked { who: Who, sentences: u32 },
    /// The first whole line of its answer is there.
    FirstLine(Who),
    /// Nobody waits for its answer any more. Once for each question, at the
    /// latest before the next one.
    Answered {
        who: Who,
        how: Answer,
        /// `None`: nobody says.
        tokens: Option<Tokens>,
    },
    /// An entry of the list is in another state now.
    Entry {
        id: u32,
        /// Its name in the code.
        state: &'static str,
        /// The last sentence that it comes from.
        from: Option<u64>,
    },
    /// It may not begin yet, for this reason, by its name in the code.
    Held { id: u32, why: &'static str },
    /// A line was carried out, or refused. What began before `Finished` went
    /// ahead of the user.
    Line {
        id: Option<u32>,
        who: Who,
        verb: &'static str,
        began: Instant,
        ok: bool,
    },
    /// Work that was under way ended because the user said more.
    Stopped { id: Option<u32>, why: &'static str },
    /// All words of that text stand where they belong.
    Whole(u32),
    /// It went out.
    Sent(u32),
    /// So many of its lines were put back, and so many could not be.
    Undone { id: u32, back: u32, stuck: u32 },
}

/// Keeps all that it is told, each with its moment.
#[cfg(any(test, feature = "testing"))]
#[derive(Debug, Default)]
pub struct Kept(std::cell::RefCell<Vec<(Instant, Noted)>>);

#[cfg(any(test, feature = "testing"))]
impl Kept {
    /// What it was told since the last time.
    pub fn take(&self) -> Vec<(Instant, Noted)> {
        self.0.take()
    }
}

#[cfg(any(test, feature = "testing"))]
impl Notes for Kept {
    fn note(&self, what: Noted) {
        self.0.borrow_mut().push((Instant::now(), what));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::sleep;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn each_is_kept_with_its_moment() {
        let kept = Kept::default();
        let start = Instant::now();
        kept.note(Noted::Asked {
            who: Who::Director,
            sentences: 1,
        });
        sleep(Duration::from_millis(800)).await;
        kept.note(Noted::FirstLine(Who::Director));

        let moments: Vec<_> = kept.take().into_iter().map(|(at, _)| at - start).collect();
        assert_eq!(moments, [Duration::ZERO, Duration::from_millis(800)]);
        assert!(kept.take().is_empty(), "those were taken");
    }
}
