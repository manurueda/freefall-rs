//! What they have not seen yet.

use std::mem::take;

use dardo_undo::Taken;

use super::List;
use crate::entry::{By, Entry, Id, State};

/// How an entry ended while they talked, or when nobody showed it to them.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Done(String),
    Failed(String),
    Asks(String),
    Undone(Vec<Taken>),
}

impl List {
    /// The words with which entries ended, and what went back, in the order of the list
    /// and each once. While they talk there is nothing.
    pub fn untold(&mut self) -> Vec<(Id, Told)> {
        let have_finished = self.is_told || !self.is_open || self.is_held_back();
        if self.talks || !have_finished {
            return vec![];
        }
        let mut untold = take(&mut self.untold);
        // What has gone on since, or back, says something else at its end.
        let still_holds = |(id, words): &(Id, Told)| self.get(*id).is_none_or(|it| told(it).as_ref() == Some(words));
        untold.retain(still_holds);
        untold.sort_by_key(|(id, _)| self.entries.iter().position(|entry| entry.id == *id));
        untold
    }

    /// It has just ended, or asks them something. What a program wants is not theirs.
    pub(super) fn is_to_be_told(&mut self, id: Id) {
        self.untold.retain(|(before, _)| *before != id);
        let told = self
            .get(id)
            .filter(|entry| !matches!(entry.by, By::Program(_)))
            .and_then(told);
        self.untold.extend(told.map(|told| (id, told)));
    }
}

fn told(entry: &Entry) -> Option<Told> {
    let said = |words: &String| (!words.is_empty()).then(|| words.clone());
    match &entry.state {
        State::Done(words) => said(words).map(Told::Done),
        State::Failed(words) => said(words).map(Told::Failed),
        State::Asks(words) => said(words).map(Told::Asks),
        State::Undone(taken) => (!taken.is_empty()).then(|| Told::Undone(taken.clone())),
        _ => None,
    }
}
