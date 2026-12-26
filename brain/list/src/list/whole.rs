//! All that they said goes to one hand, as one entry.

use std::mem::take;

use dardo_kernel::Sentence;
use tokio::time::Instant;

use super::trial::Trial;
use super::{List, News, Then, has_asked, one};
use crate::entry::{By, Entry, Hand, Id, State, What};
use crate::event::Event;
use crate::work::Given;

impl List {
    /// They have finished, and all that is new [`may_go_whole`](List::may_go_whole). So
    /// it goes to the first Operator, which has heard these `words` and has an answer by
    /// now. It is also the answer to what a hand had asked them. Until something comes of
    /// it they may go on, and then it can still be [`not_yet`](List::not_yet).
    pub fn goes_whole(&mut self, words: String, now: Instant) -> (Given, Vec<Event>) {
        self.begins();
        self.stands_by_itself();
        let round = self.round;
        self.round_ends();
        // Whatever the Director could not write down of them, that hand has it now. It is
        // not asked again in this order all the same.
        self.gave_up |= take(&mut self.is_lost);
        self.refused.clear();
        let new = self.heard.iter().map(|sentence| sentence.number);
        let from = new.filter(|number| *number > round).collect();
        let (id, asked, mut events) = self.is_one_entry(words.clone(), from);
        events.extend(self.takes(id, Hand::Operator(0), now));
        self.trial = Some(Trial { id, round, asked });
        let given = Given {
            id,
            what: What::Whole(words),
            said: self.said(),
            is_named: true,
            found: vec![],
            undoes: vec![],
        };
        (given, self.settles(events))
    }

    /// One entry for these words. It is the answer to what hands had asked them, with the
    /// questions: what waited for that waits for this one now. Nothing goes back. While
    /// they talked they saw no question, so it answers none that they were not told yet.
    pub(super) fn is_one_entry(&mut self, words: String, from: Vec<u64>) -> (Id, Vec<(Id, String)>, Vec<Event>) {
        // Before anything is answered.
        let is_theirs = |entry: &&Entry| match entry.by {
            By::Voice => self.is_of_this_order(entry),
            By::Typed => true,
            By::Program(_) => false,
        };
        let is_seen = |entry: &&Entry| !self.untold.iter().any(|(id, _)| *id == entry.id);
        let waits: Vec<Id> = self
            .of_this_order()
            .filter(|entry| !has_asked(entry) && self.waits_for_an_answer(entry))
            .map(|entry| entry.id)
            .collect();
        let asked: Vec<(Id, String)> = self
            .entries
            .iter()
            .filter(is_theirs)
            .filter(is_seen)
            .filter_map(|entry| match &entry.state {
                State::Asks(question) => Some((entry.id, question.clone())),
                _ => None,
            })
            .collect();
        let mut events = vec![];
        for (id, _) in &asked {
            if let Some(entry) = one(&mut self.entries, *id) {
                entry.state = State::Dropped;
                events.push(Event::Is(*id));
            }
        }
        let id = self.push(By::Voice, What::Whole(words), State::Now, from);
        events.push(Event::Added(id));
        if !asked.is_empty() {
            self.comes_before(id, &waits);
        }
        (id, asked, events)
    }

    /// The last entry stands in front of these, which wait for it.
    fn comes_before(&mut self, id: Id, others: &[Id]) {
        let at = self.entries.iter().position(|entry| others.contains(&entry.id));
        let Some(at) = at else {
            return;
        };
        let Some(mut entry) = self.entries.pop() else {
            return;
        };
        entry.after.retain(|before| !others.contains(before));
        for other in &mut self.entries {
            if others.contains(&other.id) {
                other.after.push(id);
            }
        }
        self.entries.insert(at, entry);
    }

    /// Its words with these sentences behind them. What was left from before a restart
    /// begins with words that no sentence has.
    pub(super) fn words_with(&self, id: Id, new: &[u64]) -> String {
        let Some(entry) = self.get(id) else {
            return String::new();
        };
        let What::Whole(words) = &entry.what else {
            return String::new();
        };
        let left = words.strip_suffix(&*self.words_from(&entry.from)).unwrap_or_default();
        let is_of_it = |it: &&Sentence| entry.from.contains(&it.number) || new.contains(&it.number);
        let all = self.before.iter().chain(&self.heard).filter(is_of_it);
        all.fold(left.trim_end().to_owned(), |before, sentence| sentence.after(&before))
    }

    /// Whoever has all of these sentences as they said them, and still wants that.
    pub(super) fn has_all(&self, numbers: &[u64]) -> Option<Id> {
        let has_them = |entry: &&Entry| is_whole(entry) && numbers.iter().all(|number| entry.from.contains(number));
        let is_over = |entry: &Entry| matches!(entry.state, State::Done(_) | State::Failed(_));
        let mut all = self.of_this_order().filter(has_them);
        let has_it = all.find(|entry| is_over(entry) || self.is_left(entry))?;
        (!numbers.is_empty()).then_some(has_it.id)
    }

    /// That hand has these sentences from now on. What the Director has made of them, and
    /// nobody is at, would be done twice: it is a part of that.
    pub(super) fn takes_in(&mut self, whole: Id, numbers: &[u64]) -> Vec<Event> {
        let is_of_them = |entry: &Entry| entry.from.iter().all(|number| numbers.contains(number));
        let waits = |entry: &Entry| {
            let has_begun = !entry.ran.is_empty() || self.held.contains(&entry.id);
            matches!(entry.state, State::Now | State::Ready(_)) && !has_begun
        };
        let is_a_part = |entry: &&Entry| entry.by == By::Voice && entry.id != whole && !entry.from.is_empty();
        let parts = self.of_this_order().filter(is_a_part);
        let parts: Vec<Id> = parts
            .filter(|entry| waits(entry) && is_of_them(entry))
            .map(|entry| entry.id)
            .collect();
        let mut events = vec![];
        for part in parts {
            events.push(self.goes_away(part));
            self.is_called(whole, part);
            if let Some(asking) = &mut self.asking {
                let its = asking.called.values_mut().filter(|id| **id == part);
                its.for_each(|id| *id = whole);
            }
        }
        events
    }

    /// Nothing of it is done twice: what waits is dropped, and whoever is at something
    /// leaves it as it is. It is the answer, too, to what a hand asked about something
    /// that they had typed.
    pub(super) fn gives_way(&mut self) -> Vec<Event> {
        let goes = |entry: &&Entry| match entry.by {
            By::Voice => entry.state.is_open() && self.is_of_this_order(entry),
            By::Typed => has_asked(entry),
            By::Program(_) => false,
        };
        let ids: Vec<Id> = self.entries.iter().filter(goes).map(|entry| entry.id).collect();
        let mut events = vec![];
        for id in ids {
            let is_unread = self.news.get(&id) == Some(&News::Changes);
            let is_another = is_unread || self.then.get(&id) == Some(&Then::Changed);
            self.tell(id, News::TakenBack);
            match one(&mut self.entries, id) {
                Some(entry) if matches!(entry.state, State::Taken(_)) => {
                    let then = match is_another {
                        true => Then::StaysHalf,
                        false => Then::Stays,
                    };
                    self.then.insert(id, then);
                }
                Some(entry) if entry.state != State::Undoing => {
                    entry.state = State::Dropped;
                    events.push(Event::Is(id));
                }
                _ => {
                    self.again.remove(&id);
                }
            }
        }
        events
    }

    pub(super) fn adds_whole(&mut self, words: String) -> Id {
        let from = self.heard.iter().map(|sentence| sentence.number).collect();
        self.push(By::Voice, What::Whole(words), State::Now, from)
    }
}

/// One hand does all that they said there.
pub(super) fn is_whole(entry: &Entry) -> bool {
    entry.by == By::Voice && matches!(entry.what, What::Whole(_))
}
