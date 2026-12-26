//! For whom it is meant what they say while Dardo works: for the list, for the model, for the hand, or for nobody.
//!
//! All that they say until they have finished is one go. Whoever runs the conversation tells what the ears hear of it,
//! in that order, and does what follows. Nothing here waits, asks or acts.

use std::mem::take;
use std::time::Duration;

use dardo_kernel::Sentence;
use dardo_speech::{is_murmur, is_mute, is_stop, may_be_for_dardo};
use tokio::time::Instant;

/// So long the model waits for the rest of a sentence. Two of three pauses in a long order are in the middle of one,
/// and a question that is thrown away costs them their plan.
const FOR_THE_REST: Duration = Duration::from_millis(300);

/// What is at work when they are silent for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// Nothing of theirs.
    Rest,
    /// A hand, with something that counts.
    Work,
    /// They had finished, all their words went to the model as one question, and nothing has come of it yet.
    Trial,
}

/// What all their words of this go are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Are {
    /// No words, a murmur, or an answer to the line that waits: whoever heard them has done what is to be done.
    Nothing,
    /// An order to stop everything.
    Stop,
    /// They want that nobody hears them any more. What is under way goes on.
    Mute,
    Words,
}

/// They are silent for a moment.
pub struct Pause {
    pub are: Are,
    pub at: At,
    /// A line of the hand waits for their yes, for a look, or for what only they can do, and this is no answer to it.
    pub is_for_the_hand: bool,
    /// All that they say now can still be one question to the model (`Keeper::may_go_whole`).
    pub may_go_whole: bool,
    /// A sentence of this order is over already (`Keeper::has_heard`).
    pub has_heard: bool,
    /// Their last sound (`Ears::quiet_since`).
    pub quiet_since: Instant,
}

/// What follows.
#[derive(Debug, Default, PartialEq)]
pub struct Then {
    /// For the list, one after the other.
    pub list: Vec<Tell>,
    pub hand: Goes,
    pub asks: Asks,
}

/// As the list calls it.
#[derive(Debug, PartialEq)]
pub enum Tell {
    Hears(Sentence),
    Stands(u64),
    LeavesOut(u64),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Goes {
    /// Whatever is at work goes on as if they had said nothing.
    #[default]
    On,
    /// It lets go, and nothing more begins until they have finished or talk on.
    Stops,
    /// It lets go, because these words are for it.
    Listens,
}

/// When all their words go to the model as they are. Whoever asks it anew while the last answer is on trial takes that
/// back first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Asks {
    #[default]
    Not,
    Now,
    /// Then, if they say nothing before: see [`Meant::is_quiet`].
    At(Instant),
}

/// They have finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Everything is to stop.
    Stops,
    /// Their last words are for the model, and it was not asked about them yet: now, and they count at once.
    Asks,
    /// Whoever has their words knows what to do.
    Counts,
}

/// One go of theirs, and after it the next one.
#[derive(Default)]
pub struct Meant {
    /// What they said in it, in its order, without what is for nobody.
    said: Vec<Sentence>,
    /// The list has so many of these, from the first one on. The others are held.
    listed: usize,
    /// One ended since they began to talk last, and nothing came after it.
    ends: bool,
    /// They are silent, and a sentence that comes late goes the way of this. The hand has listened by then, and
    /// `may_go_whole` stays only while the moment of [`Asks::At`] is still to come.
    paused: Option<Pause>,
}

impl Meant {
    /// They begin, or go on after a pause. Then a stop was none: "stop the music".
    pub fn talks(&mut self) -> Then {
        (self.ends, self.paused) = (false, None);
        self.tells(self.said.len())
    }

    /// `waits`: a line waits for them.
    pub fn hears(&mut self, mut sentence: Sentence, waits: bool) -> Then {
        // It stands where those stood that were heard wrong, and names only what the list has of them.
        let replaces = take(&mut sentence.replaces);
        let is_wrong = |it: &Sentence| replaces.contains(&it.number);
        let place = self.said.iter().position(is_wrong).unwrap_or(self.said.len());
        let listed = self.said[..self.listed].iter().filter(|it| is_wrong(it));
        let wrong: Vec<u64> = listed.map(|it| it.number).collect();
        self.said.retain(|it| !is_wrong(it));
        self.listed -= wrong.len();
        if place == 0 {
            // What it went on from was for nobody, and the list would join it to whatever it had before.
            sentence.goes_on = None;
        }

        // A pause has to say whether that is all they want. With more behind it on the list it is not.
        let words = &sentence.words;
        let is_unclear = place >= self.listed && (is_stop(words) || is_mute(words) || is_murmur(words));
        let is_said = !words.is_empty();
        let mut list = vec![];
        if wrong.is_empty() || is_unclear {
            list.extend(wrong.into_iter().map(Tell::LeavesOut));
        } else {
            sentence.replaces = wrong;
            self.listed += usize::from(is_said);
            list.push(Tell::Hears(sentence.clone()));
        }
        if is_said {
            // One that comes late ends with the pause, too.
            self.ends |= sentence.may_change || self.paused.is_some();
            self.said.insert(place, sentence);
        }
        let then = match self.paused.take() {
            Some(pause) => self.pauses(pause),
            None if waits || is_unclear || !is_said => Then::default(),
            // They went on, so what was held before it are words like others.
            None => self.tells(place + 1),
        };
        list.extend(then.list);
        Then { list, ..then }
    }

    /// They went on, and this one stays.
    pub fn stands(&mut self, number: u64) -> Then {
        let mut then = Then::default();
        if let Some(place) = self.said.iter().position(|it| it.number == number) {
            self.said[place].may_change = false;
            then.list.extend((place < self.listed).then_some(Tell::Stands(number)));
        }
        then
    }

    pub fn pauses(&mut self, mut pause: Pause) -> Then {
        if self.ends && self.is_a_stop(&pause) {
            pause.are = Are::Stop;
        }
        let (hand, asks) = match pause.are {
            Are::Stop if pause.at != At::Rest => (Goes::Stops, Asks::Not),
            Are::Nothing | Are::Mute | Are::Stop => (Goes::On, Asks::Not),
            Are::Words if pause.is_for_the_hand => (Goes::Listens, Asks::Now),
            // The list has them.
            Are::Words if !pause.may_go_whole => (Goes::On, Asks::Not),
            Are::Words if !pause.has_heard || self.ends => (Goes::On, Asks::Now),
            Are::Words => (Goes::On, Asks::At(pause.quiet_since + FOR_THE_REST)),
        };
        let list = match pause.are {
            Are::Nothing | Are::Mute => {
                let listed = self.said.drain(..).take(take(&mut self.listed));
                listed.map(|it| Tell::LeavesOut(it.number)).collect()
            }
            Are::Stop => vec![],
            Are::Words => self.tells(self.said.len()).list,
        };
        (pause.is_for_the_hand, pause.may_go_whole) = (false, matches!(asks, Asks::At(_)));
        self.paused = Some(pause);
        Then { list, hand, asks }
    }

    /// The moment of [`Asks::At`] has come, and they have said nothing more.
    pub fn is_quiet(&mut self, may_go_whole: bool) -> Then {
        let mut then = Then::default();
        let is_due = self.paused.as_mut().is_some_and(|pause| take(&mut pause.may_go_whole));
        if is_due && may_go_whole {
            then.asks = Asks::Now;
        }
        then
    }

    pub fn finishes(&mut self) -> End {
        let go = take(self);
        match &go.paused {
            // Every sentence was told by now, so the last one is what they ended with, whenever it came.
            Some(pause) if go.is_a_stop(pause) => End::Stops,
            Some(pause) if pause.may_go_whole => End::Asks,
            _ => End::Counts,
        }
    }

    /// What they have said in this go is for nobody. The list hears that from whoever says so.
    pub fn forgets(&mut self) {
        *self = Meant::default();
    }

    /// All of it is, or the last sentence by itself while something is at work. "Para Dardo" behind a request is "for
    /// Dardo", and stops nothing.
    fn is_a_stop(&self, pause: &Pause) -> bool {
        // They may have paused in the middle of it: "press … cancel", "stop that … please".
        let first = self.said.iter().rposition(|it| it.goes_on.is_none()).unwrap_or(0);
        let last = self.said[first..]
            .iter()
            .fold(String::new(), |before, it| it.after(&before));
        let ends_in_one = pause.at != At::Rest && is_stop(&last) && !may_be_for_dardo(&last);
        pause.are == Are::Stop || pause.are == Are::Words && ends_in_one
    }

    /// The list hears what is held in front of this place.
    fn tells(&mut self, place: usize) -> Then {
        let mut then = Then::default();
        let held = self.said.iter().take(place).skip(self.listed);
        then.list.extend(held.cloned().map(Tell::Hears));
        self.listed = self.listed.max(place);
        then
    }
}

#[cfg(test)]
mod tests;
