//! What the hands do, the scouts, and those who type or are other programs.

use super::*;

/// What a hand has.
pub struct Has {
    pub id: Id,
    /// As far as the hand knows: it may be another one by now.
    what: Option<What>,
    puts_back: bool,
}

impl Life {
    pub fn works(&mut self, at: usize) -> Holds {
        let has = self.hands[at].1.len();
        if has == 0 {
            return self.begins(at);
        }
        let nth = self.dice.roll(has);
        match self.dice.roll(8) {
            0..2 => self.does_a_line(at, nth),
            2..4 => self.reads(at, nth),
            _ => {
                let how = self.how(at, nth);
                self.ends(at, nth, how);
            }
        }
        Ok(())
    }

    /// All that there is, and each to its end.
    pub fn hands_do_all(&mut self) -> Holds {
        for at in 0..2 {
            if self.hands[at].1.is_empty() {
                self.begins(at)?;
            }
            while let Some(has) = self.hands[at].1.first() {
                let how = match (self.list.turn(has.id), has.puts_back) {
                    (Some(Turn::Changes(_) | Turn::TakenBack), _) => Ended::GivesBack,
                    (_, true) => Ended::Undone(vec![]),
                    (_, false) => done(),
                };
                self.ends(at, 0, how);
            }
        }
        self.does_what_is_typed();
        self.scouts_come_back();
        Ok(())
    }

    fn begins(&mut self, at: usize) -> Holds {
        let waits = |entry: &&Entry| match (&entry.state, &entry.what) {
            (State::Ready(_), _) | (_, What::Send(_) | What::Answer(_)) => true,
            (_, What::Do(words)) => !entry.is_early || matches!(allows("", words), Early::Waits(_)),
            (_, What::Text { .. }) => !self.list.is_the_writers(entry),
            _ => !entry.is_early,
        };
        let waited: Vec<Id> = self.list.entries().iter().filter(waits).map(|entry| entry.id).collect();
        let hand = self.hands[at].0;
        self.list.lets_go(hand);
        let had_open = self.list.has_open();
        let (all, _) = self.list.next(hand, self.now);
        for given in all {
            let Given { id, what, undoes, .. } = given;
            // What goes back can be of a program.
            self.holds(had_open || !undoes.is_empty(), "it was over, and something begins")?;
            self.notes(format!("{hand:?} has {id}: {what:?} {undoes:?}"));
            let mut has = self.hands.iter().flat_map(|(_, has)| has);
            self.holds(!has.any(|has| has.id == id), "two hands have it")?;
            if undoes.is_empty() {
                let is_early = !waited.contains(&id);
                self.holds(is_early || self.may_go_out(), "it goes out before its time")?;
                self.holds(!self.unwanted.contains(&id), "it begins, and nobody wants it")?;
                self.holds(what != What::Whole(String::new()), "it has no words")?;
                let waits = |entry: &Entry| entry.what == What::Send(id) && matches!(entry.state, State::Ready(_));
                let is_sent_apart = hand != Hand::Writer && self.list.entries().iter().any(waits);
                self.holds(!is_sent_apart, "a text comes without its sending")?;
                self.holds(!self.is_unwritten(at, id), "it is sent before it is written")?;
            }
            self.takes(at, id, !undoes.is_empty());
        }
        Ok(())
    }

    /// It sends a text that is not over, and that this hand does not have as well.
    fn is_unwritten(&self, at: usize, id: Id) -> bool {
        let Some(What::Send(text)) = self.list.get(id).map(|entry| &entry.what) else {
            return false;
        };
        let is_open = self.list.get(*text).is_some_and(|text| text.state.is_open());
        is_open && !self.hands[at].1.iter().any(|has| has.id == *text)
    }

    pub fn takes(&mut self, at: usize, id: Id, puts_back: bool) {
        let what = self.list.get(id).map(|entry| entry.what.clone());
        self.hands[at].1.push(Has { id, what, puts_back });
    }

    fn does_a_line(&mut self, at: usize, nth: usize) {
        let Has { id, what, puts_back } = &self.hands[at].1[nth];
        if !puts_back {
            let id = *id;
            self.last_line += 1;
            self.ran_for.insert(self.last_line, what.clone());
            self.list.did(id, self.last_line);
            self.notes(format!("line {} for {id}", self.last_line));
            self.comes_of(id);
        }
    }

    /// Now and then a hand goes on with what it is now. Mostly it gives it back.
    fn reads(&mut self, at: usize, nth: usize) {
        let id = self.hands[at].1[nth].id;
        let Some(turn) = self.list.turn(id) else {
            return;
        };
        self.notes(format!("{id}: {turn:?}"));
        self.hands[at].1[nth].what = self.list.get(id).map(|entry| entry.what.clone());
        if turn != Turn::Finished && self.dice.roll(3) > 0 {
            self.ends(at, nth, Ended::GivesBack);
        }
    }

    fn how(&mut self, at: usize, nth: usize) -> Ended {
        let (roll, has) = (self.dice.roll(12), &self.hands[at].1[nth]);
        if has.puts_back {
            return match roll {
                0..3 => Ended::GivesBack,
                _ => Ended::Undone(vec![]),
            };
        }
        let can_wait = !self.list.has_finished(has.id);
        let is_theirs = self.list.get(has.id).is_some_and(|entry| entry.by == By::Voice);
        match roll {
            0 => Ended::GivesBack,
            1 => Ended::Failed("it is gone".into()),
            2 if is_theirs => Ended::Asks("Which one?".into()),
            3 | 4 if can_wait => Ended::Waits(Hold::Gate(Why::Sends)),
            // The writer has all its words from them.
            5 if can_wait && self.hands[at].0 != Hand::Writer => Ended::Wrote("I am sorry.".into()),
            _ => done(),
        }
    }

    fn ends(&mut self, at: usize, nth: usize, how: Ended) {
        let has = self.hands[at].1.remove(nth);
        self.notes(format!("{}: {how:?}", has.id));
        if let (Ended::Asks(_), Some(entry)) = (&how, self.list.get(has.id)) {
            self.ran_for.extend(entry.ran.iter().map(|line| (*line, None)));
        }
        // While they talk they see no answer, so it can still go away, and so can what only
        // waits.
        let may_go_away = matches!(
            how,
            Ended::Done(_) | Ended::Failed(_) | Ended::Asks(_) | Ended::Waits(_)
        );
        if !self.talks || !may_go_away {
            self.comes_of(has.id);
        }
        let events = self.list.ends(has.id, how);
        self.settles(&events);
    }

    pub fn others(&mut self) {
        match self.dice.roll(3) {
            0 => {
                let by = match self.dice.roll(2) {
                    0 => By::Typed,
                    _ => By::Program("Notes".into()),
                };
                let (id, _) = self.list.adds(by, What::Whole("play a song".into()));
                self.notes(format!("somebody else wants {id}"));
                self.does_what_is_typed();
            }
            1 => self.scouts_come_back(),
            _ if self.said > self.answered => self.leave_out(),
            _ => {}
        }
    }

    /// It goes to an Operator that has nothing.
    fn does_what_is_typed(&mut self) {
        let is_free = |entry: &&Entry| entry.by != By::Voice && entry.state == State::Now;
        let free = self.list.entries().iter().find(is_free).map(|entry| entry.id);
        let is_idle = |(hand, has): &(Hand, Vec<Has>)| *hand != Hand::Writer && has.is_empty();
        if let (Some(id), Some(at)) = (free, self.hands.iter().position(is_idle)) {
            let hand = self.hands[at].0;
            self.notes(format!("{hand:?} takes {id}"));
            self.list.takes(id, hand, self.now);
            self.takes(at, id, false);
        }
    }

    fn scouts_come_back(&mut self) {
        for quest in self.list.quests() {
            let finding = match self.dice.roll(2) {
                0 => Finding::Nothing("no page has it".into()),
                _ => Finding::Answer(Material::of_a_page("At nine.", None).unwrap()),
            };
            self.notes(format!("a scout is back: {finding:?}"));
            let events = self.list.finds(&quest, finding);
            self.are_other_ones(&events);
            self.settles(&events);
        }
    }
}
