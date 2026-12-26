//! What a screen shows of the list. Only words and numbers: how it looks is not
//! said here.

use dardo_undo::Taken;

use crate::entry::{Entry, Hold, Id, State, What};
use crate::list::List;

/// One entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub id: Id,
    pub words: String,
    pub how: How,
    pub is_added: bool,
    /// It happens behind their windows.
    pub is_behind: bool,
    /// Of a text, until now.
    pub letters: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    Waits,
    ForTheEnd(Hold),
    UnderWay,
    LooksUp,
    Asks(String),
    Done,
    Failed(String),
    Dropped,
    GoesBack,
    WentBack(Vec<Taken>),
    FromBefore,
}

/// Where they are in all of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// The one under way, or the next one.
    pub present: Option<Id>,
    /// Its number among those that count, from 1. After the last one it is that of
    /// the last.
    pub nth: usize,
    /// So many count: what nobody wants any more does not, and a text and its
    /// sending are one.
    pub of: usize,
    /// What ended last.
    pub ended: Option<Id>,
}

/// They named it, so it comes to the front. This is the only place that says so.
pub fn is_named(what: &What) -> bool {
    !matches!(what, What::Find(_))
}

impl List {
    /// Those of the order now, as they said them, and what is not over yet of
    /// others.
    pub fn shown(&self) -> Vec<Shown> {
        self.on_show().map(|entry| self.show(entry)).collect()
    }

    pub fn standing(&self) -> Standing {
        let all: Vec<&Entry> = self.on_show().filter(|entry| counts(entry)).collect();
        let at = |is: fn(&State) -> bool| all.iter().position(|entry| is(&entry.state));
        let present = at(|state| matches!(state, State::Taken(_) | State::Undoing)).or_else(|| at(State::is_open));
        Standing {
            present: present.map(|at| all[at].id),
            nth: present.map_or(all.len(), |at| at + 1),
            of: all.len(),
            ended: self.last_ended(),
        }
    }

    fn on_show(&self) -> impl Iterator<Item = &Entry> {
        let is_over = |entry: &&Entry| !entry.state.is_open() && entry.state != State::Left;
        self.entries()
            .iter()
            .filter(move |entry| self.is_of_this_order(entry) || !is_over(entry))
    }

    fn show(&self, entry: &Entry) -> Shown {
        let (words, letters) = match &entry.what {
            What::Whole(words) | What::Do(words) | What::Answer(words) => (words.clone(), 0),
            What::Find(quest) => (quest.asks.clone(), 0),
            What::Text { to, text } => (to.clone(), text.whole().chars().count()),
            What::Send(text) => (self.to(*text), 0),
        };
        Shown {
            id: entry.id,
            words,
            how: how(entry),
            is_added: entry.is_added,
            is_behind: !is_named(&entry.what),
            letters,
        }
    }

    /// Where that text goes.
    fn to(&self, text: Id) -> String {
        match self.get(text).map(|entry| &entry.what) {
            Some(What::Text { to, .. }) => to.clone(),
            _ => String::new(),
        }
    }
}

fn how(entry: &Entry) -> How {
    match &entry.state {
        State::Now | State::Taken(_) if matches!(entry.what, What::Find(_)) => How::LooksUp,
        State::Now => How::Waits,
        State::Ready(hold) => How::ForTheEnd(*hold),
        State::Taken(_) => How::UnderWay,
        State::Asks(question) => How::Asks(question.clone()),
        State::Done(_) => How::Done,
        State::Failed(why) => How::Failed(why.clone()),
        State::Dropped => How::Dropped,
        State::Undoing => How::GoesBack,
        State::Undone(taken) => How::WentBack(taken.clone()),
        State::Left => How::FromBefore,
    }
}

fn counts(entry: &Entry) -> bool {
    let is_wanted = !matches!(entry.state, State::Dropped | State::Undone(_));
    is_wanted && !matches!(entry.what, What::Find(_) | What::Send(_))
}
