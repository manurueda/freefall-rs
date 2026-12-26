//! What they say and do, and what the Director makes of it.

use super::*;

/// What the Director answers to.
pub struct Question {
    /// All that they said up to this one, and those that are new to it.
    until: u64,
    new: Vec<u64>,
    finished: bool,
    waits: bool,
    /// It is about words that a hand has, and nothing has come of that yet.
    pub is_of_the_trial: bool,
    /// Nobody needs the answer any more: they stopped everything, all of it went to
    /// one hand, or it is about nothing that they said.
    pub is_moot: bool,
}

impl Life {
    pub fn make_a_sound(&mut self) {
        self.notes("they make a sound".into());
        self.list.talks();
        self.talks = true;
    }

    pub fn say(&mut self) {
        self.list.stands(self.said);
        self.said += 1;
        let all = ["Open the mail.", "No, the notes.", "Send it to Ana.", "One moment."];
        let mut sentence = sentence(self.said, self.dice.one_of(&all));
        // What they said before they had finished stays as it is.
        let last = self.list.heard().last().map(|last| last.number);
        if let Some(last) = last.filter(|last| *last > self.stands)
            && self.dice.roll(8) == 0
        {
            sentence.replaces = vec![last];
            if self.dice.roll(2) == 0 {
                sentence.words.clear();
            }
        }
        self.notes(format!(
            "s{} {:?} for {:?}",
            self.said, sentence.words, sentence.replaces
        ));
        let instead = (!sentence.words.is_empty()).then_some(self.said);
        sentence.replaces.iter().for_each(|gone| self.is_gone(*gone, instead));
        self.list.hears(sentence);
        (self.talks, self.is_held) = (true, false);
        if let Some(question) = &mut self.asked {
            question.finished = false;
        }
    }

    fn is_gone(&mut self, number: u64, instead: Option<u64>) {
        if let Some(question) = &mut self.asked
            && let Some(at) = question.new.iter().position(|new| *new == number)
        {
            question.new.splice(at..=at, instead);
            question.is_moot |= question.new.is_empty();
        }
    }

    /// When nothing else is under way the first hand has an answer to all of it by now,
    /// or nobody has asked it.
    pub fn finish(&mut self) -> Holds {
        if !self.talks {
            return Ok(());
        }
        let is_new = |sentence: &Sentence| sentence.number > self.finished;
        // Else they only made a sound, or said nothing after all.
        let has_words = self.list.heard().iter().any(is_new);
        let is_free = self.hands[0].1.iter().all(|has| self.is_on_trial(has.id));
        if is_free && has_words && self.list.may_go_whole() && self.dice.roll(5) > 0 {
            return self.goes_whole();
        }
        self.notes("they have finished".into());
        self.have_finished();
        let events = self.list.finishes();
        self.settles(&events);
        Ok(())
    }

    /// Nobody needs what the Director says to words that a hand has.
    pub fn have_finished(&mut self) {
        (self.talks, self.finished, self.stands) = (false, self.said, self.said);
        if let Some(question) = &mut self.asked {
            question.is_moot |= question.is_of_the_trial;
        }
    }

    pub fn stop(&mut self) {
        self.notes("stop".into());
        let events = self.list.stops();
        self.nobody_wants(&events);
        self.all_is_over();
        // A hand says a moment later that it has let go, or begins anew.
        if self.dice.roll(2) == 0 {
            self.notes("the hands begin anew".into());
            self.hands.iter_mut().for_each(|(_, has)| has.clear());
        }
    }

    /// Whoever talked with them is gone. Now and then they want the rest of it at once.
    pub fn leave(&mut self) {
        self.notes("nobody talks with them any more".into());
        self.list.leaves();
        self.all_is_over();
        if self.dice.roll(2) == 0 {
            self.notes("they want what was left".into());
            let events = self.list.takes_up();
            events.iter().filter_map(speaks_of).for_each(|id| {
                self.unwanted.remove(&id);
            });
        }
    }

    fn all_is_over(&mut self) {
        self.have_finished();
        self.on_trial = None;
        (self.answered, self.is_held) = (self.said, false);
        if let Some(question) = &mut self.asked {
            question.is_moot = true;
        }
    }

    pub fn take_back(&mut self) {
        let which = match self.dice.roll(3) {
            0 => Which::All,
            1 => Which::Last(self.now - Duration::from_millis(300)),
            _ => Which::This(self.any()),
        };
        self.notes(format!("take back {which:?}"));
        let events = self.list.takes_back(which);
        self.are_other_ones(&events);
        self.nobody_wants(&events);
        self.settles(&events);
    }

    /// The last one was the answer to what waited for them.
    pub fn leave_out(&mut self) {
        self.notes(format!("s{} is for nobody", self.said));
        self.is_gone(self.said, None);
        let events = self.list.leaves_out(self.said);
        self.are_other_ones(&events);
        self.settles(&events);
    }
}

/// What the Director does.
impl Life {
    pub fn directs(&mut self) -> Holds {
        let Some(mut question) = self.asked.take() else {
            return self.asks();
        };
        match self.dice.roll(10) {
            0..7 => {
                let line = self.line();
                self.notes(format!("{line:?}"));
                question.waits |= line == Line::Wait;
                self.tells(line, &question)?;
                self.asked = Some(question);
            }
            7 => {
                self.notes("the Director is lost".into());
                let before = self.list.entries().to_vec();
                let events = self.list.lost();
                let is_same = events.is_empty() && self.list.entries() == before;
                self.holds(!question.is_moot || is_same, "nobody waited for that")?;
                self.settles(&events);
            }
            _ => self.answers(&question),
        }
        Ok(())
    }

    fn tells(&mut self, line: Line, question: &Question) -> Holds {
        let begins = match &line {
            Line::Now(_, Step::Do(step)) => matches!(allows("", step), Early::Yes(_)),
            Line::Find(..) | Line::Text(..) => true,
            _ => false,
        };
        // Of what one hand does they may want only the rest.
        let is_a_part = |number: &Id| self.wholes().any(|it| it.also.len() > 1 && it.also.contains(number));
        let is_undo = match &line {
            Line::Undo(number) => !is_a_part(number),
            line => *line == Line::UndoAll,
        };
        let before = self.list.entries().to_vec();
        let events = self.list.tells(line, allows);
        if question.is_moot || question.is_of_the_trial {
            let also = |entries: &[Entry]| -> Vec<Entry> {
                let without = entries.iter().cloned().map(|entry| Entry { also: vec![], ..entry });
                without.collect()
            };
            let is_same = events.is_empty() && also(self.list.entries()) == also(&before);
            self.holds(is_same, "a line about words that a hand has changes something")?;
            self.holds(
                !question.is_moot || self.list.entries() == before,
                "nobody needs that line",
            )?;
            if begins && !question.is_moot {
                self.on_trial = None;
            }
            return Ok(());
        }
        self.are_other_ones(&events);
        if is_undo {
            self.nobody_wants(&events);
        } else {
            let wanted: Vec<Id> = events.iter().filter_map(speaks_of).collect();
            self.unwanted.retain(|id| !wanted.contains(id));
        }
        Ok(())
    }

    /// As long as nothing has begun it is asked only about what is on trial, and never
    /// twice about the same.
    fn asks(&mut self) -> Holds {
        let may_go_whole = self.list.may_go_whole();
        let Some(asked) = self.list.asks() else {
            return Ok(());
        };
        let (entries, sentences) = self.list.told();
        let on_trial = self.on_trial.as_ref().map(|trial| trial.id).filter(|_| self.talks);
        let from = match on_trial.and_then(|id| self.list.get(id)) {
            Some(entry) => entry.from.clone(),
            None => {
                let has_it = |number: &u64| self.wholes().any(|whole| whole.from.contains(number));
                let numbers = self.list.heard().iter().map(|sentence| sentence.number);
                numbers.filter(|number| !has_it(number)).collect()
            }
        };
        let new: Vec<u64> = from.into_iter().filter(|number| *number > self.answered).collect();
        self.notes(format!("{asked:?} about {new:?}"));
        self.holds(asked.finished != self.talks, "it hears that they have finished")?;
        let is_needed = asked.finished || on_trial.is_some() && !new.is_empty() || !may_go_whole;
        self.holds(is_needed, "nobody has to ask it")?;
        let is_again = new.iter().any(|number| self.has_answered.contains(number));
        self.holds(!is_again, "it is asked twice")?;
        let last = sentences.last().map_or(0, |last| last.number);
        let is_told = |id: Id| entries.iter().any(|entry| entry.id == id) || new.iter().any(|new| *new > last);
        self.holds(!on_trial.is_some_and(is_told), "it sees what is on trial")?;
        self.asked = Some(Question {
            until: if on_trial.is_some() { last } else { self.said },
            new,
            finished: asked.finished,
            waits: false,
            is_of_the_trial: on_trial.is_some(),
            is_moot: false,
        });
        Ok(())
    }

    fn answers(&mut self, question: &Question) {
        self.notes("it has answered".into());
        if !question.is_moot {
            self.answered = self.answered.max(question.until);
            // What was put in place of a sentence meanwhile it hears once more.
            let new = question.new.iter().filter(|number| **number <= question.until);
            self.has_answered.extend(new);
            self.is_held = question.finished && question.waits;
        }
        let events = self.list.answered();
        self.settles(&events);
    }

    /// To all that it is asked. What a hand asked them they do not want any more.
    pub fn director_answers(&mut self) -> Holds {
        for _ in 0..6 {
            let Some(question) = self.asked.take() else {
                self.asks()?;
                continue;
            };
            let asks = self.list.entries().iter().filter(|entry| has_asked(entry));
            let asks: Vec<Id> = asks.map(|entry| entry.id).collect();
            for id in asks {
                self.notes(format!("Undo({id})"));
                self.tells(Line::Undo(id), &question)?;
            }
            self.answers(&question);
        }
        Ok(())
    }

    /// Most of them make sense.
    fn line(&mut self) -> Line {
        let numbers = self
            .list
            .entries()
            .iter()
            .flat_map(|entry| entry.also.iter().chain([&entry.id]));
        let numbers: Vec<Id> = numbers.copied().collect();
        let highest = numbers.iter().max().copied().unwrap_or(0);
        let number = match self.dice.roll(8) {
            0..4 if !numbers.is_empty() => self.dice.one_of(&numbers),
            0..7 => highest + 1,
            _ => 99,
        };
        let all = [
            "open the mail",
            "open the notes",
            "delete the last one",
            "play some jazz",
        ];
        let step = step(self.dice.one_of(&all));
        let is_text = |entry: &&Entry| matches!(entry.what, What::Text { .. });
        let text = self.list.entries().iter().rev().find(is_text);
        let text = text.map_or(number, |entry| entry.id);
        let asks = String::from("when does it close");
        match self.dice.roll(20) {
            0..5 => Line::Now(number, step),
            5..7 => Line::Ready(number, step),
            7..9 => Line::Text(number, self.dice.one_of(&["Ana", "here"]).into()),
            9 => Line::Add(text, Part::Words("I come.".into())),
            10 => Line::Add(text, Part::Said(self.said)),
            11..13 => Line::Ready(highest + 1, Step::Send(text)),
            13 => Line::Now(number, Step::Answer(asks)),
            14 => Line::Find(
                number,
                Quest {
                    asks,
                    within: Within::Web,
                },
            ),
            15..17 => Line::Change(number, step),
            17 => Line::Undo(number),
            18 if self.dice.roll(3) == 0 => Line::UndoAll,
            18 => Line::Done,
            _ => Line::Wait,
        }
    }
}
