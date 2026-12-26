//! All that they say goes to one hand, and goes away again when they go on before
//! anything came of it.

use super::*;

/// What somebody who looks on knows of an answer that may still be taken back.
pub struct OnTrial {
    pub id: Id,
    /// The last sentence before the round that it is from.
    round: u64,
    /// What else was there before it.
    before: Vec<Entry>,
    /// Somebody has changed that since.
    pub is_changed: bool,
}

impl Life {
    pub fn is_on_trial(&self, id: Id) -> bool {
        self.on_trial.as_ref().is_some_and(|trial| trial.id == id)
    }

    /// Nobody can take it away any more.
    pub fn comes_of(&mut self, id: Id) {
        self.on_trial.take_if(|trial| trial.id == id);
    }

    /// The hand has begun a line for one of them.
    pub fn begins_a_line(&mut self) {
        let id = self.any();
        self.notes(format!("something comes of {id}"));
        self.list.came_of(id);
        self.comes_of(id);
    }

    /// All that is new. Nothing has come of the answer before, so that goes away first.
    pub fn goes_whole(&mut self) -> Holds {
        if let Some(id) = self.on_trial.as_ref().map(|trial| trial.id) {
            self.not_yet(id)?;
        }
        let (before, round) = (self.list.entries().to_vec(), self.finished);
        let new = self.list.heard().iter().filter(|sentence| sentence.number > round);
        let from: Vec<u64> = new.clone().map(|sentence| sentence.number).collect();
        let words = joined(new);
        self.notes(format!("goes whole: {words}"));
        // One that they were not told yet they do not answer.
        let unseen: Vec<Id> = self.list.untold.iter().map(|(id, _)| *id).collect();
        let given = self.list.goes_whole(words, self.now).0;
        self.have_finished();
        self.takes(0, given.id, false);
        self.on_trial = Some(OnTrial {
            id: given.id,
            round,
            before: before.clone(),
            is_changed: false,
        });

        let is_from = self.list.get(given.id).map(|entry| entry.from.clone());
        self.holds(is_from == Some(from), "it is not what they have just said")?;
        self.holds(given.said == self.list.said(), "it does not know all that they said")?;
        for was in before {
            let is = self.list.get(was.id);
            if has_asked(&was) && !unseen.contains(&was.id) && was.by != By::Program("Notes".into()) {
                self.unwanted.insert(was.id);
                let is_answered = is.is_some_and(|is| is.state == State::Dropped && is.ran == was.ran);
                self.holds(is_answered, "a question is not answered")?;
            } else if was.state.is_open() {
                let is_there = is.is_some_and(|is| (&is.state, &is.what, &is.ran) == (&was.state, &was.what, &was.ran));
                self.holds(is_there, "what was open before is not there any more")?;
            }
        }
        Ok(())
    }

    /// Whoever says so has let go of it.
    pub fn not_yet(&mut self, id: Id) -> Holds {
        let entries = self.list.entries().to_vec();
        if self.is_on_trial(id) {
            self.hands[0].1.retain(|has| has.id != id);
        }
        self.notes(format!("nothing came of {id} yet"));
        let events = self.list.not_yet(id);
        let Some(trial) = self.on_trial.take_if(|trial| trial.id == id) else {
            let is_same = events.is_empty() && self.list.entries() == entries;
            return self.holds(is_same, "what is not on trial goes away");
        };
        self.finished = trial.round;
        self.answered = self.answered.min(trial.round);
        self.has_answered.retain(|number| *number <= trial.round);
        if let Some(question) = &mut self.asked {
            question.is_moot |= question.is_of_the_trial;
        }
        let asks = self.list.entries().iter().filter(|entry| has_asked(entry));
        asks.for_each(|entry| drop(self.unwanted.remove(&entry.id)));

        self.holds(
            events.first() == Some(&Event::Changed(id)),
            "nobody hears that it is gone",
        )?;
        let is_known = self
            .list
            .entries()
            .iter()
            .any(|entry| entry.id == id || entry.after.contains(&id));
        let is_shown = self.list.standing().ended == Some(id) || self.list.turn(id).is_some();
        self.holds(!is_known && !is_shown, "somebody still knows what was on trial")?;
        let theirs = |entries: &[Entry]| -> Vec<Entry> {
            let theirs = entries.iter().filter(|entry| entry.by == By::Voice);
            theirs.cloned().collect()
        };
        let is_as_before = theirs(self.list.entries()) == theirs(&trial.before);
        self.holds(trial.is_changed || is_as_before, "something is left of the trial")
    }
}
