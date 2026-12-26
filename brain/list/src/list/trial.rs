//! An answer that may still be taken back. They were taken to have finished, all
//! their words went to the first Operator as one question, and now they go on. As long
//! as nothing has come of that, one question with all of it is better than two, and it
//! is as if nobody had asked. What the Director says about those words meanwhile is
//! only whether they stand by themselves.

use std::mem::take;

use dardo_gate::early::Early;
use dardo_writer::Text;

use super::director::add_new;
use super::{List, has_asked, one};
use crate::entry::{By, Entry, Id, State, What};
use crate::event::Event;
use crate::line::Line;

#[derive(Debug)]
pub(super) struct Trial {
    pub(super) id: Id,
    /// The last sentence before the round that it is from.
    pub(super) round: u64,
    /// What hands had asked them. These words are the answer to that.
    pub(super) asked: Vec<(Id, String)>,
}

impl List {
    /// Whether all that they say now can be one question to the first Operator, as
    /// without a list: nothing else of theirs is under way or waits for its turn.
    pub fn may_go_whole(&self) -> bool {
        let is_in_the_way = |entry: &Entry| {
            // Nobody takes what a scout finds: it is there, or not yet.
            let has_begun = entry.began.is_some() || matches!(entry.state, State::Done(_));
            let is_of_this_round = entry.from.iter().any(|number| *number > self.round);
            has_begun && is_of_this_round || entry.state.is_open() && !self.waits_for_an_answer(entry)
        };
        let is_owed = self.asking.as_ref().is_some_and(|asking| {
            let whole = asking.whole.filter(|id| self.is_on_trial(*id));
            whole.is_none()
        });
        // They went on before the Director was even asked about the round before.
        let is_late = self.talks && self.unheard().any(|number| number <= self.round);
        let theirs = |entry: &&Entry| entry.by == By::Voice && !self.is_on_trial(entry.id);
        !is_owed && !is_late && !self.of_this_order().filter(theirs).any(is_in_the_way)
    }

    /// Nothing has come of it yet, and they may have more to say to it.
    pub(crate) fn is_on_trial(&self, id: Id) -> bool {
        self.trial.as_ref().is_some_and(|trial| trial.id == id)
    }

    /// Its hand asked them something, or it stands behind one of those. What they typed
    /// stands behind nothing.
    pub(super) fn waits_for_an_answer(&self, entry: &Entry) -> bool {
        let is_asked = |id: &Id| self.get(*id).is_some_and(has_asked);
        let waits = entry.by == By::Voice && matches!(entry.state, State::Now | State::Ready(_));
        has_asked(entry) || waits && entry.after.iter().any(is_asked) && !self.is_free(entry, &[])
    }

    /// The hand has begun a line for it, or they have seen a word of it. The list hears
    /// of a line only when that has ended.
    pub fn came_of(&mut self, id: Id) {
        if self.is_on_trial(id) {
            self.stands_by_itself();
        }
    }

    /// Nobody throws its answer away any more. What the Director wrote down for its
    /// words is that entry.
    pub(super) fn stands_by_itself(&mut self) {
        let Some(trial) = self.trial.take() else {
            return;
        };
        let parts = take(&mut self.parts);
        if let Some(entry) = one(&mut self.entries, trial.id) {
            add_new(&mut entry.also, parts);
        }
    }

    /// They have finished, and said nothing new since. When it has ended meanwhile, they
    /// hear now what came of it, and what only waited for that goes out.
    pub(super) fn its_end_counts(&mut self) {
        let trial = self.trial.as_ref().and_then(|trial| self.get(trial.id));
        if trial.is_some_and(|entry| !matches!(entry.state, State::Taken(_))) {
            self.stands_by_itself();
        }
    }

    /// They went on before anything came of it: it goes away as if it had never been
    /// there, and its words wait for the next question. Its hand has let go of it.
    pub fn not_yet(&mut self, id: Id) -> Vec<Event> {
        let Some(trial) = self.trial.take_if(|trial| trial.id == id) else {
            return vec![];
        };
        self.asking.take_if(|asking| asking.whole == Some(id));
        // They had not finished after all. Whether they had before it, the entry knows.
        let had_finished = self.get(id).is_some_and(|entry| entry.is_added);
        (self.is_told, self.was_told) = (false, had_finished);
        let mut events = vec![self.goes_away(id)];
        for (asked, question) in trial.asked {
            let its_answer_is_gone = |entry: &&mut Entry| entry.state == State::Dropped;
            if let Some(entry) = one(&mut self.entries, asked).filter(its_answer_is_gone) {
                entry.state = State::Asks(question);
                events.push(Event::Is(asked));
            }
        }
        self.round = trial.round;
        self.answered = self.answered.min(trial.round);
        events
    }

    /// It is as if it had never been there, and nobody can find it any more.
    pub(super) fn goes_away(&mut self, id: Id) -> Event {
        self.entries.retain(|entry| entry.id != id);
        for entry in &mut self.entries {
            entry.after.retain(|before| *before != id);
        }
        self.untold.retain(|(told, _)| *told != id);
        self.last_ended.take_if(|ended| *ended == id);
        self.news.remove(&id);
        self.then.remove(&id);
        self.held.remove(&id);
        Event::Changed(id)
    }

    /// The Director has this number for a part of what that hand does.
    pub(super) fn is_called(&mut self, whole: Id, number: Id) {
        if self.known(number).is_ok() {
            return;
        }
        if let Some(asking) = &mut self.asking {
            asking.called.insert(number, whole);
        }
        // When somebody else got it meanwhile it is another one, as always.
        let is_taken = self.get(number).is_some_and(|entry| entry.id != whole);
        let number = if is_taken { self.highest + 1 } else { number };
        // No entry gets one that stands for something else already.
        self.highest = self.highest.max(number);
        if self.is_on_trial(whole) {
            return add_new(&mut self.parts, vec![number]);
        }
        let was_told = self.asking.as_ref().is_some_and(|asking| asking.told.contains(&whole));
        if let Some(entry) = one(&mut self.entries, whole) {
            // Until now it had only its own one for all of it.
            let its_own = (was_told && entry.also.is_empty()).then_some(whole);
            add_new(&mut entry.also, its_own.into_iter().chain([number]).collect());
        }
    }

    /// A line about words that one hand has already. It makes no entry of its own: its
    /// number is that entry from then on. What may begin at once can stand by itself.
    pub(super) fn is_a_part(&mut self, whole: Id, line: Line, allows: &impl Fn(&str, &str) -> Early) -> Vec<Event> {
        let (number, what) = match line {
            Line::Now(number, step) => (number, Some(step.into())),
            Line::Find(number, quest) => (number, Some(What::Find(quest))),
            Line::Text(number, to) => {
                let text = Text::new(self.tongue);
                (number, Some(What::Text { to, text }))
            }
            Line::Ready(number, _) => (number, None),
            _ => return vec![],
        };
        self.is_called(whole, number);
        if what.is_some_and(|what| self.begins_as(&what, true, allows).0 == State::Now) {
            self.came_of(whole);
        }
        vec![]
    }
}
