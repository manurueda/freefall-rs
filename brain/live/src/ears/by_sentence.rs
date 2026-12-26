//! What they say in one go, sentence by sentence, beside all the words of each
//! pause.
//!
//! What something follows is over. Of the end nobody knows that yet: it waits for
//! some quiet, or until they have finished.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dardo_protocol::media::RATE;
use dardo_text::ending::Ending;
use dardo_text::tongue::Tongue;
use tokio::time::Instant;

use super::{Heard, MAY_GO_ON, WHOLE, Words};
use crate::sentences::{Change, Changes, New, Sentences};

/// From one pause to the next.
pub type Talked = Vec<Range<Instant>>;

pub struct BySentence {
    /// So many were told in the whole session.
    count: Rc<Cell<u64>>,
    sentences: Sentences,
    /// When they talked in this go. The last one is not over while they talk.
    pub talked: Talked,
    /// The end of the last hearing. It may go on.
    waits: Option<(New, Ending)>,
    /// The last sound of the latest hearing that was used.
    until: Option<Instant>,
}

impl BySentence {
    pub fn new(count: Rc<Cell<u64>>, tongue: Tongue) -> BySentence {
        BySentence {
            count,
            sentences: Sentences::new(tongue),
            talked: vec![],
            waits: None,
            until: None,
        }
    }

    /// They began to talk, and so many samples of it are there already.
    pub fn begins(&mut self, samples: usize) {
        let began = Instant::now() - Duration::from_secs_f64(samples as f64 / f64::from(RATE));
        self.talked = vec![began..began];
    }

    /// They talk again after a pause.
    pub fn goes_on(&mut self) {
        let now = Instant::now();
        self.talked.push(now..now);
    }

    /// Their last sound was `at` that moment.
    pub fn falls_silent(&mut self, at: Instant) {
        if let Some(talk) = self.talked.last_mut() {
            // Seconds that come at once have only one moment.
            talk.end = at.max(talk.start);
        }
    }

    /// All that they said in this go, and when they talked until then. The answer is
    /// what of it is over, and its end waits.
    pub fn hears(&mut self, words: &Words, talked: &Talked) -> Vec<Change> {
        let changes = words
            .as_ref()
            .ok()
            .and_then(|words| self.sentences.hears(words, talked));
        let Some(Changes { over, last }) = changes else {
            return vec![];
        };
        self.waits = last;
        self.until = talked.last().map(|talk| talk.end);
        over
    }

    /// The same until a cut in the middle of what they say, which is no end. When
    /// more than that was heard before its words were known, it says nothing.
    pub fn hears_a_part(&mut self, words: &Words, talked: &Talked) -> Vec<Change> {
        if self.until > talked.last().map(|talk| talk.end) {
            return vec![];
        }
        let over = self.hears(words, talked);
        self.waits = None;
        over
    }

    /// It was over when it was heard.
    pub fn tells(&mut self, change: Change) -> Heard {
        self.sentences.tells(change, false, &self.count)
    }

    /// The end, if it is time for it: they have finished, or it has been quiet for
    /// long enough.
    pub fn tells_the_end(&mut self, have_finished: bool, quiet: Duration) -> Option<Heard> {
        let is_time = |ending: Ending| match ending {
            Ending::Whole => quiet >= WHOLE,
            Ending::MayGoOn => quiet >= MAY_GO_ON,
            Ending::GoesOn | Ending::OneWord => false,
        };
        let (new, _) = self.waits.take_if(|(_, ending)| have_finished || is_time(*ending))?;
        Some(self.sentences.tells(Change::New(new), !have_finished, &self.count))
    }

    /// They went on before its end was told: the next hearing says what became of it.
    pub fn drops_the_end(&mut self) {
        self.waits = None;
    }

    /// What they say next has nothing to do with what was told.
    pub fn begins_anew(&mut self) {
        self.sentences.begins_anew();
        (self.waits, self.until) = (None, None);
    }
}
