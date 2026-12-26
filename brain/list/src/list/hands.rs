//! What the hands take from the list, and what they say of it.

use dardo_gate::early::Why;
use dardo_lines::LineId;
use dardo_writer::Text;
use tokio::time::Instant;

use super::{List, News, Then, goes_back_first, joined, one};
use crate::entry::{By, Entry, Hand, Hold, Id, State, What};
use crate::event::Event;
use crate::quest::{Finding, Quest};
use crate::shown::is_named;
use crate::work::{Ended, Given, Turn};

impl List {
    /// All that this hand may do now, in the order in which to do it. It has them
    /// from then on. What has to go back comes alone, before everything else.
    pub fn next(&mut self, hand: Hand, now: Instant) -> (Vec<Given>, Vec<Event>) {
        if let Some(given) = self.puts_back(hand) {
            return (vec![given], vec![]);
        }
        let ids = self.free_for(hand);
        let given = ids.iter().filter_map(|id| self.give(*id, &ids)).collect();
        let taken = ids.iter().flat_map(|id| self.takes(*id, hand, now)).collect();
        (given, taken)
    }

    /// Whoever asks for the next one is at nothing: it has let go of what was
    /// stopped, also when it could not say so. True: there was something.
    pub(crate) fn lets_go(&mut self, hand: Hand) -> bool {
        let before = self.stopped.len();
        self.stopped.retain(|_, stopped| *stopped != hand);
        self.stopped.len() < before
    }

    /// This hand has it, whoever else might want it.
    pub fn takes(&mut self, id: Id, hand: Hand, now: Instant) -> Vec<Event> {
        self.held.remove(&id);
        self.news.remove(&id);
        let may = |entry: &&mut Entry| matches!(entry.state, State::Now | State::Ready(_) | State::Left);
        one(&mut self.entries, id).filter(may).map_or(vec![], |entry| {
            entry.state = State::Taken(hand);
            entry.began.get_or_insert(now);
            vec![Event::Is(id)]
        })
    }

    /// What its hand has to know, once.
    pub fn turn(&mut self, id: Id) -> Option<Turn> {
        Some(match self.news.remove(&id)? {
            News::Changes => Turn::Changes(self.as_told(self.get(id)?)),
            News::TakenBack => Turn::TakenBack,
            News::Finished => Turn::Finished,
        })
    }

    /// A line of it has ended. One that was under way when they stopped it can come
    /// after that.
    pub fn did(&mut self, id: Id, line: LineId) -> Vec<Event> {
        let Some(entry) = one(&mut self.entries, id) else {
            return vec![];
        };
        entry.ran.push(line);
        self.came_of(id);
        let mut events = vec![Event::Ran(id, line)];
        let Some(entry) = one(&mut self.entries, id) else {
            return events;
        };
        // They want something else of it by now, and this was not for that.
        let is_another = self.stopped.contains_key(&id) && matches!(entry.state, State::Now | State::Ready(_));
        if is_another && goes_back_first(entry) {
            self.again.insert(id);
            entry.state = State::Undoing;
            events.push(Event::Is(id));
        }
        events
    }

    /// Its hand has it no longer.
    pub fn ends(&mut self, id: Id, how: Ended) -> Vec<Event> {
        if self.stopped.remove(&id).is_some() {
            // They stopped it meanwhile, and from now on another hand may have it.
            return vec![];
        }
        let is_the_writers = self.get(id).is_some_and(|entry| self.is_the_writers(entry));
        let Some(entry) = one(&mut self.entries, id) else {
            return vec![];
        };
        let is_back = entry.state == State::Undoing && self.goes_back.remove(&id).is_some();
        if !is_back && !matches!(entry.state, State::Taken(_)) {
            return vec![];
        }
        // It has not read that yet, so what it says is of the words before.
        let is_late = self.news.remove(&id) == Some(News::Changes);
        let then = self.then.remove(&id).or(is_late.then_some(Then::Changed));
        let begins = begins_again(entry, self.by_gate.get(&id));
        entry.state = match (how.clone(), then) {
            (Ended::Undone(_), _) if is_back && self.again.remove(&id) => {
                entry.ran.clear();
                begins
            }
            (Ended::Undone(taken), _) if is_back => State::Undone(taken),
            // Somebody else puts it back.
            _ if is_back => State::Undoing,
            (_, Some(Then::GoesBack)) if !entry.ran.is_empty() => State::Undoing,
            (_, Some(Then::GoesBack)) => State::Dropped,
            (_, Some(Then::Changed)) if goes_back_first(entry) => {
                self.again.insert(id);
                State::Undoing
            }
            (_, Some(Then::Changed)) => begins,
            (Ended::Done(words), None | Some(Then::Stays)) => State::Done(words),
            (_, Some(Then::Stays | Then::StaysHalf)) => State::Dropped,
            // Half of it may not have been said yet, so it is tried once more.
            (Ended::Failed(_), None) if !self.is_told && entry.by == By::Voice => State::Ready(Hold::SaidSo),
            (Ended::Failed(why), None) => State::Failed(why),
            (Ended::Asks(question), None) => State::Asks(question),
            (Ended::Wrote(words), None) => {
                // Without the writer whoever does it hears of it once more, as it was.
                if self.helpers.writer {
                    entry.what = What::Text {
                        to: "here".into(),
                        text: Text::composed(words, self.tongue),
                    };
                }
                State::Ready(Hold::SaidSo)
            }
            (Ended::Waits(hold), None) => {
                self.held.insert(id);
                State::Ready(hold)
            }
            (Ended::GivesBack | Ended::Undone(_), None) => {
                if is_the_writers {
                    self.by_hand.insert(written_in(entry));
                }
                begins
            }
        };
        if matches!(entry.state, State::Done(_) | State::Failed(_) | State::Undone(_)) {
            self.last_ended = Some(id);
        }
        let is_over = !entry.state.is_open();
        // While they talk they see no answer, and it can still be thrown away. Of what only
        // waits for their last word nothing has gone out.
        let may_go_away = matches!(
            how,
            Ended::Done(_) | Ended::Failed(_) | Ended::Asks(_) | Ended::Waits(_)
        );
        if !(self.talks && may_go_away) {
            self.came_of(id);
        }
        self.is_to_be_told(id);
        let mut events = vec![Event::Is(id)];
        if !is_the_writers {
            // Whoever wrote it sent it, too. As long as it is not written, for whatever
            // reason, its sending only waits for it.
            let is_sent = matches!(how, Ended::Done(_)) || is_over;
            let how = if is_sent { how } else { Ended::GivesBack };
            let went_along = |entry: &&Entry| entry.what == What::Send(id) && matches!(entry.state, State::Taken(_));
            let sends: Vec<Id> = self.entries.iter().filter(went_along).map(|entry| entry.id).collect();
            // Its words are told once.
            let untold = self.untold.clone();
            events.extend(sends.into_iter().flat_map(|send| self.ends(send, how.clone())));
            self.untold = untold;
        }
        self.settles(events)
    }

    /// All that somebody wants to know now, for the scouts.
    pub fn quests(&self) -> Vec<Quest> {
        let wanted = |entry: &Entry| match &entry.what {
            What::Find(quest) if self.is_the_scouts(entry) && entry.state == State::Now => Some(quest.clone()),
            _ => None,
        };
        self.entries.iter().filter_map(wanted).collect()
    }

    /// A scout is back with that. When it is nothing, an Operator looks on the
    /// screen.
    pub fn finds(&mut self, quest: &Quest, finding: Finding) -> Vec<Event> {
        let is_it = |entry: &Entry| entry.state == State::Now && matches!(&entry.what, What::Find(it) if it == quest);
        let ids: Vec<Id> = self
            .entries
            .iter()
            .filter(|entry| is_it(entry))
            .map(|entry| entry.id)
            .collect();
        if matches!(finding, Finding::Nothing(_)) {
            self.by_hand.extend(ids);
            return vec![];
        }
        let mut events = vec![];
        for id in ids {
            if let Some(entry) = one(&mut self.entries, id) {
                entry.state = State::Done(String::new());
                events.push(Event::Is(id));
            }
        }
        if !events.is_empty() {
            self.found.push((quest.clone(), finding));
        }
        self.settles(events)
    }

    /// That text is to go out, and has not yet.
    pub(crate) fn goes_out(&self, text: Id) -> bool {
        let sends = |entry: &Entry| entry.what == What::Send(text) && entry.state.is_open();
        self.entries.iter().any(sends)
    }

    pub(crate) fn last_ended(&self) -> Option<Id> {
        self.last_ended
    }

    /// Whether the writer does it. Otherwise an Operator does, in one go, once all of
    /// it is said.
    pub(super) fn is_the_writers(&self, entry: &Entry) -> bool {
        let is_written = matches!(entry.what, What::Text { .. } | What::Send(_));
        is_written && self.helpers.writer && !self.by_hand.contains(&written_in(entry))
    }

    /// What may not leave this computer by itself they see on the screen, as always.
    fn is_the_scouts(&self, entry: &Entry) -> bool {
        let may_go_out = |quest: &Quest| quest.may_go_out(&self.said());
        let is_free = self.helpers.scouts && !self.by_hand.contains(&entry.id);
        is_free && matches!(&entry.what, What::Find(quest) if may_go_out(quest))
    }

    /// The last thing that goes back and nobody puts back yet. Whoever writes a text
    /// holds its field, and puts that back.
    fn puts_back(&mut self, hand: Hand) -> Option<Given> {
        let is_next = |entry: &&Entry| {
            let has_it = self.goes_back.contains_key(&entry.id) || self.stopped.contains_key(&entry.id);
            entry.state == State::Undoing
                && !has_it
                && match hand {
                    Hand::Writer => self.is_the_writers(entry),
                    Hand::Operator(_) => !self.is_the_writers(entry),
                    Hand::Scout(_) => false,
                }
        };
        let entry = self.entries.iter().rev().find(is_next)?;
        let given = Given {
            undoes: entry.ran.iter().rev().copied().collect(),
            ..self.given(entry)
        };
        self.goes_back.insert(given.id, hand);
        Some(given)
    }

    /// All that this hand may take, in the order in which they said it.
    fn free_for(&self, hand: Hand) -> Vec<Id> {
        let mut later = vec![];
        loop {
            let mut ids = vec![];
            for entry in &self.entries {
                if !later.contains(&entry.id) && self.may_take(entry, hand, &ids) {
                    ids.push(entry.id);
                }
            }
            let too_early = ids.iter().copied().find(|id| self.is_sent_later(*id, &ids));
            match too_early {
                Some(text) => later.push(text),
                None => return ids,
            }
        }
    }

    /// Without the writer whoever writes a text hears that it is to be sent, and sends
    /// it. So it waits until both may be done, or it would go out twice.
    fn is_sent_later(&self, text: Id, with: &[Id]) -> bool {
        let sends = |entry: &Entry| entry.what == What::Send(text) && entry.state.is_open();
        let is_apart = |entry: &Entry| sends(entry) && !self.is_the_writers(entry) && !with.contains(&entry.id);
        self.entries.iter().any(is_apart)
    }

    fn may_take(&self, entry: &Entry, hand: Hand, with: &[Id]) -> bool {
        let is_time = match entry.state {
            _ if self.stopped.contains_key(&entry.id) => false,
            State::Now => self.is_told || !self.is_whole_only(entry),
            State::Ready(_) => self.is_told,
            _ => false,
        };
        entry.by == By::Voice && is_time && self.does(hand, entry) && self.is_free(entry, with)
    }

    /// Nobody may begin with it before they have finished, or before something else has
    /// ended.
    pub(super) fn has_to_wait(&self, entry: &Entry) -> bool {
        match entry.state {
            State::Now => self.is_whole_only(entry) || !self.is_free(entry, &[]),
            State::Ready(_) => true,
            _ => false,
        }
    }

    /// Without the writer a text is written in one go.
    fn is_whole_only(&self, entry: &Entry) -> bool {
        matches!(entry.what, What::Text { .. }) && !self.is_the_writers(entry)
    }

    fn does(&self, hand: Hand, entry: &Entry) -> bool {
        // Only the first Operator talks with them.
        let is_first = hand == Hand::Operator(0);
        match (hand, &entry.what) {
            (Hand::Writer, _) => self.is_the_writers(entry),
            (Hand::Scout(_), _) => false,
            (Hand::Operator(_), What::Do(_)) => true,
            (Hand::Operator(_), What::Find(_)) => !self.is_the_scouts(entry),
            (Hand::Operator(_), What::Text { .. } | What::Send(_)) => is_first && !self.is_the_writers(entry),
            (Hand::Operator(_), What::Whole(_) | What::Answer(_)) => is_first,
        }
    }

    /// Whether nothing before it has to end first, but what the same hand does
    /// `with` it. What may begin early does not wait for what somebody looks up or
    /// writes beside it, nor for what only goes out or is told at the end. It does for
    /// any other step that waits, and for a text that is written where they are now:
    /// "this tab" would be another one after it. Sound leads nowhere, so it waits only
    /// for other sound. A text is written where the steps before it lead, so it waits
    /// for those, and its sending waits for it, also when it is of the order before.
    pub(super) fn is_free(&self, entry: &Entry, with: &[Id]) -> bool {
        let overtakes = entry.state == State::Now && !matches!(entry.what, What::Text { .. });
        let looks_up = matches!(entry.what, What::Find(_));
        let plays = |entry: &Entry| self.plays.contains(&entry.id);
        let text = match &entry.what {
            What::Send(text) => Some(text),
            _ => None,
        };
        let goes_along = text.is_some_and(|text| with.contains(text)) && !self.is_the_writers(entry);
        let before = entry.after.iter().chain(text).filter(|id| !with.contains(id));
        before.filter_map(|id| self.get(*id)).all(|before| {
            let is_beside = matches!(before.what, What::Find(_) | What::Text { .. });
            match before.state {
                _ if before.by != By::Voice || !before.state.is_open() => true,
                // The writer in turn waits for the text that goes out here.
                _ if goes_along && self.is_the_writers(before) => true,
                _ if overtakes && plays(entry) && !plays(before) => true,
                _ if self.is_here(before) => overtakes && looks_up,
                State::Ready(_) => {
                    let is_only_told = matches!(before.what, What::Send(_) | What::Answer(_));
                    overtakes && (looks_up || is_beside || is_only_told)
                }
                _ => overtakes && is_beside,
            }
        })
    }

    /// A text for where they are when they say it, or its sending.
    fn is_here(&self, entry: &Entry) -> bool {
        let text = self.get(written_in(entry)).map(|entry| &entry.what);
        matches!(text, Some(What::Text { to, .. }) if to == "here")
    }

    /// `with`: what the hand gets together with it. `None`: it is done with one of
    /// those.
    fn give(&self, id: Id, with: &[Id]) -> Option<Given> {
        let entry = self.get(id)?;
        let goes_along = matches!(entry.what, What::Send(text) if with.contains(&text)) && !self.is_the_writers(entry);
        (!goes_along).then(|| self.given(entry))
    }

    fn given(&self, entry: &Entry) -> Given {
        let found = entry.after.iter().filter_map(|id| match &self.get(*id)?.what {
            What::Find(quest) => self.found.iter().find(|(asked, _)| asked == quest).cloned(),
            _ => None,
        });
        Given {
            id: entry.id,
            what: self.as_told(entry),
            said: self.said(),
            is_named: is_named(&entry.what),
            found: found.collect(),
            undoes: vec![],
        }
    }

    /// As its hand gets it. An Operator hears of a text in the user's own words:
    /// they say best what is to be written, and where.
    fn as_told(&self, entry: &Entry) -> What {
        let is_written = matches!(entry.what, What::Text { .. } | What::Send(_));
        match is_written && !self.is_the_writers(entry) {
            true => What::Whole(self.words_of(entry)),
            false => entry.what.clone(),
        }
    }

    /// The sentences that it comes from, and for a text those that send it.
    fn words_of(&self, entry: &Entry) -> String {
        let is_wanted = |it: &&Entry| it.what == What::Send(entry.id) && it.state != State::Dropped;
        let sends = self.entries.iter().filter(is_wanted).flat_map(|it| &it.from);
        let from: Vec<u64> = sends.chain(&entry.from).copied().collect();
        self.words_from(&from)
    }

    /// The sentences with these numbers, as one text.
    pub(super) fn words_from(&self, numbers: &[u64]) -> String {
        let all = self.before.iter().chain(&self.heard);
        joined(all.filter(|sentence| numbers.contains(&sentence.number)))
    }
}

/// How far it is when it begins again. `holds`: why the gate lets nobody try its
/// words before the end.
pub(super) fn begins_again(entry: &Entry, holds: Option<&Why>) -> State {
    match holds {
        _ if !entry.is_early => State::Ready(Hold::SaidSo),
        Some(why) => State::Ready(Hold::Gate(*why)),
        None => State::Now,
    }
}

/// The text that it is, or sends.
fn written_in(entry: &Entry) -> Id {
    match entry.what {
        What::Send(text) => text,
        _ => entry.id,
    }
}
