//! What they want back, and what comes from elsewhere.

use dardo_undo::{Became, Stays};
use tokio::time::Instant;

use super::{List, News, Then, one};
use crate::entry::{By, Entry, Hold, Id, State, What};
use crate::event::Event;

/// What they want back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    This(Id),
    /// What was under way or had just been done then: when they began to say so.
    Last(Instant),
    /// All of the last order.
    All,
}

impl List {
    /// Something that needs no Director: they typed it, it was done at once, or
    /// another program asks for it.
    pub fn adds(&mut self, by: By, what: What) -> (Id, Vec<Event>) {
        self.begins();
        let id = self.push(by, what, State::Now, vec![]);
        (id, vec![Event::Added(id)])
    }

    pub fn takes_back(&mut self, which: Which) -> Vec<Event> {
        let events = match which {
            Which::This(id) => self.undo(id),
            Which::All => self.undo_the_last_of(|_| true),
            Which::Last(then) => match self.last_begun(then).or_else(|| self.last_waiting()) {
                Some(id) => self.undo(id),
                None => vec![],
            },
        };
        self.settles(events)
    }

    /// They stopped everything. Nothing is put back by itself.
    pub fn stops(&mut self) -> Vec<Event> {
        let mut events = vec![];
        self.stopped.append(&mut self.goes_back);
        for entry in &mut self.entries {
            if let State::Taken(hand) = &entry.state {
                self.stopped.insert(entry.id, *hand);
            }
            if entry.state.is_open() {
                entry.state = State::Dropped;
                events.push(Event::Is(entry.id));
            }
        }
        self.news.clear();
        self.then.clear();
        self.held.clear();
        self.again.clear();
        self.untold.clear();
        self.parts.clear();
        self.trial = None;
        (self.is_lost, self.gave_up) = (false, false);
        self.is_answered();
        self.round_ends();
        self.settles(events)
    }

    /// Nobody can take back any more what was done until that order.
    pub fn forgets(&mut self, order: u32) -> Vec<Event> {
        let mut lines = vec![];
        self.entries.retain(|entry| {
            let stays = entry.order > order || entry.state.is_open() || entry.state == State::Left;
            if !stays {
                lines.extend(&entry.ran);
            }
            stays
        });
        match lines.is_empty() {
            true => vec![],
            false => vec![Event::Forgotten(lines)],
        }
    }

    /// What was left when Dardo ended, in their words. None of it begins by itself.
    pub fn restores(&mut self, left: Vec<String>) -> Vec<Event> {
        let restore = |words| Event::Added(self.push(By::Voice, What::Whole(words), State::Left, vec![]));
        left.into_iter().map(restore).collect()
    }

    /// They want what was left.
    pub fn takes_up(&mut self) -> Vec<Event> {
        if !self.entries.iter().any(|entry| entry.state == State::Left) {
            return vec![];
        }
        self.begins();
        let mut events = vec![];
        for entry in &mut self.entries {
            if entry.state == State::Left {
                (entry.state, entry.is_early, entry.order) = (State::Now, true, self.order);
                events.push(Event::Is(entry.id));
            }
        }
        events
    }

    /// They do not want it: it never begins, or what it did goes back. Without a text
    /// nothing is sent.
    pub(super) fn undo(&mut self, id: Id) -> Vec<Event> {
        self.came_of(id);
        self.comes_off(id);
        self.again.remove(&id);
        let Some(entry) = self.get(id) else {
            return vec![];
        };
        let is_over = match &entry.state {
            State::Undoing => true,
            State::Undone(taken) => !taken.iter().any(|it| it.became == Became::Stuck(Stays::Stopped)),
            State::Dropped => entry.ran.is_empty(),
            _ => false,
        };
        if is_over {
            return vec![];
        }
        self.tell(id, News::TakenBack);
        let mut events = vec![];
        match one(&mut self.entries, id) {
            Some(entry) if matches!(entry.state, State::Taken(_)) => {
                self.then.insert(id, Then::GoesBack);
                events.push(Event::Changed(id));
            }
            Some(entry) => {
                entry.state = match entry.ran.is_empty() {
                    true => State::Dropped,
                    false => State::Undoing,
                };
                events.push(Event::Is(id));
            }
            None => {}
        }
        let sends = |entry: &&Entry| entry.what == What::Send(id) && entry.state.is_open();
        let sends: Vec<Id> = self.entries.iter().filter(sends).map(|entry| entry.id).collect();
        for id in sends {
            events.extend(self.undo(id));
        }
        events
    }

    /// The last one first. What a program asked for is not theirs.
    pub(super) fn undo_the_last_of(&mut self, among: impl Fn(&Entry) -> bool) -> Vec<Event> {
        let theirs = |entry: &&Entry| !matches!(entry.by, By::Program(_)) && among(entry);
        let order = self.entries.iter().filter(theirs).map(|entry| entry.order).max();
        let of_it = |entry: &&Entry| Some(entry.order) == order;
        let all = self.entries.iter().rev().filter(theirs).filter(of_it);
        let ids: Vec<Id> = all.map(|entry| entry.id).collect();
        ids.into_iter().flat_map(|id| self.undo(id)).collect()
    }

    /// Without the writer a text and its sending are done in one go, and their hand
    /// knows only of the text. So what becomes of the sending it hears of that one.
    pub(super) fn comes_off(&mut self, id: Id) {
        let is_taken = |entry: &Entry| matches!(entry.state, State::Taken(_));
        let Some(entry) = self.get(id).filter(|entry| is_taken(entry)) else {
            return;
        };
        let What::Send(text) = entry.what else {
            return;
        };
        if !self.is_the_writers(entry) && self.get(text).is_some_and(is_taken) {
            self.tell(text, News::Changes);
            if let Some(entry) = one(&mut self.entries, id) {
                entry.state = State::Ready(Hold::SaidSo);
            }
        }
    }

    fn last_begun(&self, then: Instant) -> Option<Id> {
        let is_there = |entry: &&Entry| {
            let is_back = matches!(entry.state, State::Undoing | State::Undone(_));
            let is_nothing = entry.state == State::Dropped && entry.ran.is_empty();
            !matches!(entry.by, By::Program(_)) && !is_back && !is_nothing
        };
        let begun = |entry: &Entry| Some((entry.began.filter(|began| *began <= then)?, entry.id));
        let all = self.entries.iter().filter(is_there).filter_map(begun);
        all.max().map(|(_, id)| id)
    }

    fn last_waiting(&self) -> Option<Id> {
        let waits = |entry: &&Entry| matches!(entry.state, State::Now | State::Ready(_)) && entry.by == By::Voice;
        self.of_this_order().filter(waits).last().map(|entry| entry.id)
    }
}
