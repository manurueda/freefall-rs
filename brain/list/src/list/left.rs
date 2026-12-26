//! What is not over: for whoever waits until it is, and for whoever keeps it for
//! after a restart.

use std::collections::BTreeSet;
use std::mem::take;

use super::{List, Then};
use crate::entry::{By, Entry, Id, State, What};
use crate::event::Event;

impl List {
    /// Something of what they said or typed goes on by itself, or they talk. What waits
    /// for an answer of theirs does not, and neither does what they asked to wait with,
    /// nor what stands behind one of these.
    pub fn has_open(&self) -> bool {
        let is_held = self.is_held && !self.talks;
        let waits = |entry: &Entry| {
            let is_with_them = is_held && entry.by == By::Voice && self.has_to_wait(entry);
            self.waits_for_an_answer(entry) || is_with_them
        };
        let goes_on = |entry: &Entry| is_theirs(entry) && entry.state.is_open() && !waits(entry);
        let is_owed = self.goes_on() && !is_held && !self.heard.is_empty();
        is_owed || self.entries.iter().any(goes_on)
    }

    /// Whoever talked with them is gone in the middle of it, and their hands with them.
    /// What was still to be done of what they said is left, in their own words, and
    /// begins when they want it again. What only goes back goes on doing so, and holds
    /// no order open.
    pub fn leaves(&mut self) -> Vec<Event> {
        let left = self.left_of(|entry| entry.by == By::Voice && entry.state.is_open());
        let has_it = |number: &u64| self.entries.iter().any(|entry| entry.from.contains(number));
        let nobodys: Vec<u64> = self.unheard().filter(|number| !has_it(number)).collect();
        self.stopped.append(&mut self.goes_back);
        let mut events = vec![];
        for entry in &mut self.entries {
            if entry.by != By::Voice || !entry.state.is_open() {
                continue;
            }
            let id = entry.id;
            let goes_back = entry.state == State::Undoing || self.then.get(&id) == Some(&Then::GoesBack);
            if let State::Taken(hand) = &entry.state {
                self.stopped.insert(id, *hand);
            }
            entry.state = match left.iter().find(|(left, _)| *left == id) {
                Some((_, words)) => {
                    entry.what = What::Whole(words.clone());
                    State::Left
                }
                None if goes_back && !entry.ran.is_empty() => State::Undoing,
                None => State::Dropped,
            };
            events.push(Event::Is(id));
            self.news.remove(&id);
            self.then.remove(&id);
            self.held.remove(&id);
            self.again.remove(&id);
            self.by_gate.remove(&id);
            self.plays.remove(&id);
        }
        if !nobodys.is_empty() {
            let words = What::Whole(self.words_from(&nobodys));
            events.push(Event::Added(self.push(By::Voice, words, State::Left, nobodys)));
        }
        self.parts.clear();
        self.trial = None;
        (self.is_lost, self.gave_up) = (false, false);
        self.is_answered();
        self.round_ends();
        events = self.settles(events);
        if take(&mut self.is_open) {
            self.is_told = false;
            events.push(Event::Over(self.order));
            events.extend(self.forgets(self.order - 1));
        }
        events
    }

    /// All of that in the user's own words, one text for each entry, as they said
    /// them. The words of the Director are not theirs, so nobody finds them there.
    pub fn left(&self) -> Vec<String> {
        let left = self.left_of(|_| true).into_iter();
        left.map(|(_, words)| words).collect()
    }

    fn left_of(&self, among: impl Fn(&Entry) -> bool) -> Vec<(Id, String)> {
        let mut said = BTreeSet::new();
        let mut left = vec![];
        for entry in self.entries.iter().filter(|entry| self.is_left(entry) && among(entry)) {
            // Several can come from the same sentences.
            let from: BTreeSet<u64> = entry.from.iter().copied().collect();
            if !from.is_empty() && !said.insert(from) {
                continue;
            }
            let words = match &entry.what {
                What::Whole(words) => words.clone(),
                _ => self.words_from(&entry.from),
            };
            left.push((entry.id, words));
        }
        left.retain(|(_, words)| !words.is_empty());
        left
    }

    /// They still want it: it does not only go back, and nobody else does it.
    pub(super) fn is_left(&self, entry: &Entry) -> bool {
        let goes_on = match (&entry.state, self.then.get(&entry.id)) {
            (State::Undoing, _) => self.again.contains(&entry.id),
            (State::Taken(_), then) => matches!(then, None | Some(Then::Changed)),
            (state, _) => state.is_open() || *state == State::Left,
        };
        is_theirs(entry) && goes_on
    }
}

fn is_theirs(entry: &Entry) -> bool {
    !matches!(entry.by, By::Program(_))
}
