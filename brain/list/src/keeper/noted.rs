//! What those who count hear of the list: numbers and names of the code, and no
//! word of anybody.

use std::collections::BTreeSet;

use dardo_kernel::Sentence;
use dardo_kernel::noted::Noted;
use dardo_lines::LineId;
use dardo_undo::{Became, Taken};

use crate::entry::{Entry, Hold, Id, State, What};
use crate::event::Event;
use crate::list::List;

pub fn sentence(sentence: &Sentence) -> Noted {
    Noted::Sentence {
        number: sentence.number,
        letters: sentence.words.chars().count() as u32,
        began: sentence.began,
        ended: sentence.ended,
        goes_on: sentence.goes_on.is_some(),
        replaces: sentence.replaces.len() as u32,
    }
}

/// What has just happened to the list. An event says only that an entry is in
/// another state, so of several about the same one the last counts.
pub fn events(list: &List, events: &[Event]) -> Vec<Noted> {
    let mut noted = vec![];
    for (at, event) in events.iter().enumerate() {
        match event {
            Event::Added(id) | Event::Is(id) => {
                let is_same = |later: &Event| matches!(later, Event::Added(it) | Event::Is(it) if it == id);
                let is_last = !events[at + 1..].iter().any(is_same);
                let entry = list.get(*id).filter(|_| is_last);
                noted.extend(entry.into_iter().flat_map(is_now));
            }
            Event::Finished => noted.push(Noted::Finished),
            Event::GoesOn => noted.push(Noted::GoesOn),
            Event::Changed(_) | Event::Ran(..) | Event::Over(_) | Event::Forgotten(_) => {}
        }
    }
    noted
}

fn is_now(entry: &Entry) -> impl Iterator<Item = Noted> {
    let id = entry.id;
    let state = Noted::Entry {
        id,
        state: entry.state.name(),
        from: entry.from.iter().max().copied(),
    };
    let more = match (&entry.state, &entry.what) {
        (State::Ready(hold), _) => Some(Noted::Held { id, why: why(*hold) }),
        (State::Done(_), What::Send(text)) => Some(Noted::Sent(*text)),
        (State::Undone(taken), _) => Some(undone(id, taken)),
        _ => None,
    };
    [Some(state), more].into_iter().flatten()
}

fn why(hold: Hold) -> &'static str {
    match hold {
        Hold::SaidSo => "said_so",
        Hold::Gate(why) => why.as_str(),
        Hold::Front => "front",
    }
}

/// A line that has changed two things is one, and stuck when one of them is.
fn undone(id: Id, taken: &[Taken]) -> Noted {
    let lines = |is_stuck: bool| -> BTreeSet<LineId> {
        let these = taken
            .iter()
            .filter(|it| matches!(it.became, Became::Stuck(_)) == is_stuck);
        these.flat_map(|it| &it.lines).copied().collect()
    };
    let (back, stuck) = (lines(false), lines(true));
    Noted::Undone {
        id,
        back: back.difference(&stuck).count() as u32,
        stuck: stuck.len() as u32,
    }
}
