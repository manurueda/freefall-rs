//! What the tests of the sentences share: a dice, a speech model that never writes
//! the same twice, and somebody who puts together again what is told.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::mem::replace;

use dardo_kernel::Sentence;
use dardo_text::text::{capital, lower};

use crate::ears::Heard;

/// What people say in the tests. A sentence is over after those with a full stop.
pub const WORDS: [&str; 14] = [
    "open", "the", "mail.", "find", "a", "bill.", "Ana", "5", "and", "to", "train", "note.", "read", "stop.",
];

/// It falls the same way each time.
pub struct Dice(Cell<u64>);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(Cell::new(seed))
    }

    pub fn roll(&self, below: u64) -> u64 {
        let last = self.0.get();
        let next = last
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0.set(next);
        (next >> 33) % below
    }

    pub fn one_of<T: Copy>(&self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }
}

/// `words` as a speech model writes them down: with other marks each time, and now
/// and then with another word, with one more or with one less.
pub fn written(words: &[&str], dice: &Dice) -> String {
    let (mut text, mut begins) = (String::new(), true);
    for &word in words {
        let heard = match dice.roll(40) {
            0 => dice.one_of(&WORDS),
            1 => "of course",
            2 if !text.is_empty() => continue,
            _ => word,
        };
        let bare = heard.trim_end_matches('.');
        let is_capital = begins && dice.roll(8) > 0;
        text += &if is_capital { capital(bare) } else { bare.to_owned() };
        begins = match bare == heard {
            true => dice.roll(12) == 0,
            false => dice.roll(8) > 0,
        };
        text += match (begins, dice.roll(12)) {
            (true, 0) => "? ",
            (true, 1) => "! ",
            (true, _) => ". ",
            (false, 0) => ", ",
            (false, 1) => " - ",
            (false, _) => " ",
        };
    }
    // Whatever it hears, it ends it with a full stop.
    format!("{}.", text.trim_end_matches(|c: char| !c.is_alphanumeric()))
}

/// What is the same in two hearings: the letters and digits of each word.
pub fn bare(text: &str) -> Vec<String> {
    let letters = |word: &str| lower(word).chars().filter(|c| c.is_alphanumeric()).collect();
    let words = text.split_whitespace().map(letters);
    words.filter(|word: &String| !word.is_empty()).collect()
}

/// What is told, in short. "1?: Open the mail." may change, and "3 for [1, 2]"
/// says that those were never said.
pub fn shown(heard: &Heard) -> String {
    match heard {
        Heard::Talking => "talking".into(),
        Heard::Paused(Ok(words)) => format!("paused: {words}"),
        Heard::Paused(Err(problem)) => format!("paused: {}", problem.reason()),
        Heard::Done => "done".into(),
        Heard::Stands(number) => format!("{number} stands"),
        Heard::Sentence(one) => {
            let mut shown = one.number.to_string();
            if one.may_change {
                shown += "?";
            }
            if !one.replaces.is_empty() {
                shown += &format!(" for {:?}", one.replaces);
            }
            if let Some(between) = &one.goes_on {
                shown += &format!(" +{between:?}");
            }
            if !one.words.is_empty() {
                shown += &format!(": {}", one.words);
            }
            shown
        }
    }
}

/// Whoever is told the sentences of a whole session, and holds everybody to what
/// was agreed on.
#[derive(Default)]
pub struct Listener {
    number: u64,
    /// Of what they say in one go. Nobody replaced these.
    told: BTreeMap<u64, Sentence>,
}

impl Listener {
    pub fn hears(&mut self, heard: &Heard) {
        match heard {
            Heard::Sentence(one) => {
                self.number += 1;
                assert_eq!(one.number, self.number, "no number is left out");
                assert!(one.began <= one.ended, "{one:?}");
                for old in &one.replaces {
                    assert!(self.told.remove(old).is_some(), "{old} is not there to be replaced");
                }
                self.told.insert(one.number, one.clone());
            }
            Heard::Stands(number) => {
                let one = self.told.get_mut(number).expect("it was told, and nobody replaced it");
                assert!(replace(&mut one.may_change, false), "{number} stands already");
            }
            Heard::Talking | Heard::Paused(_) | Heard::Done => {}
        }
    }

    /// What they say next has nothing to do with it.
    pub fn begins_anew(&mut self) {
        self.told.clear();
    }

    /// All that was told, as one text.
    pub fn text(&self) -> String {
        let mut told: Vec<&Sentence> = self.told.values().collect();
        told.sort_by_key(|one| one.began);
        told.iter().fold(String::new(), |before, one| one.after(&before))
    }
}
