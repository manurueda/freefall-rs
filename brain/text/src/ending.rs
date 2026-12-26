//! Whether somebody who pauses can have said all of a sentence.

mod rows;
#[cfg(test)]
mod tests;

use self::rows::{ROWS, Row};
use crate::Language;
use crate::sentences::marks::{PAUSES, asks_in_greek, closes, is_capital, is_digit, is_of_a_word, is_small, words};
use crate::sentences::needs_no_space;
use crate::text::{is_space, lower};
use crate::tongue::Tongue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Its last word needs another one: "open the", "write to Ana and".
    GoesOn,
    /// One word alone. It can be all that they say; mostly it is how something
    /// begins.
    OneWord,
    /// More may belong to it: it ends in a number or in a name.
    MayGoOn,
    /// It can be over.
    Whole,
}

/// `sentence`: with the marks that the model wrote. `tongue`: what they speak.
pub fn ending(sentence: &str, tongue: Tongue) -> Ending {
    let said = sentence.trim_end_matches(|c: char| !is_of_a_word(c));
    let marks = sentence[said.len()..].trim_end_matches(|c: char| is_space(c) || closes(c, false));
    let words = words(said);
    let Some(last) = words.last() else {
        return Ending::GoesOn;
    };
    // Some short texts come all in capitals, and then these say nothing.
    let is_loud = !said.contains(is_small) && words.iter().filter(|word| word.contains(is_capital)).count() > 1;
    let keys: Vec<String> = words.iter().map(|word| key(word, is_loud)).collect();
    let is_in = |ways: fn(&Row) -> &'static [&'static str]| {
        let mut theirs = ROWS.iter().filter(|row| may_be(row.language, tongue));
        theirs.any(|row| ways(row).iter().any(|way| ends_as(&keys, way)))
    };
    let asks = marks.contains(['?', '？', '؟']) || marks.contains(|c: char| asks_in_greek(said, c));
    let is_number = || last.contains(is_digit) || is_in(|row| row.numbers);
    // In German every noun has a capital.
    let is_name = last.contains(is_capital) && !is_loud && tongue.other() != Some(Language::German);
    let trails_off = marks.ends_with('…') || marks.ends_with("...");
    match () {
        () if !asks && marks.ends_with(PAUSES) => Ending::GoesOn,
        () if !asks && is_in(|row| row.goes_on) && !is_in(|row| row.over) => Ending::GoesOn,
        () if is_one_word(said, &words) => Ending::OneWord,
        () if is_name || trails_off || is_number() => Ending::MayGoOn,
        () => Ending::Whole,
    }
}

/// Whether they may speak it.
fn may_be(language: Language, tongue: Tongue) -> bool {
    match tongue.other() {
        Some(other) => language == other,
        None => language == Language::English || language == Language::Spanish && tongue.may_be_spanish(),
    }
}

/// A word as the table has it, also where the model wrote "it’s". One without a
/// small letter stays as it is, unless all of them are so: "a" is an article,
/// and "plan A" and "LA" are names.
fn key(word: &str, is_loud: bool) -> String {
    let word = word.replace('’', "'");
    match is_loud || word.contains(is_small) {
        true => lower(&word),
        false => word,
    }
}

/// Whether the last words are those of a way in the table.
fn ends_as(words: &[String], way: &str) -> bool {
    let mut before = words.iter().rev();
    way.split(' ').rev().all(|one_of| {
        let word = before.next().map_or("^", String::as_str);
        let runs_on = word.ends_with(needs_no_space);
        one_of
            .split('|')
            .any(|one| one == word || runs_on && word.ends_with(one))
    })
}

/// Where words need no space, one or two signs are one.
fn is_one_word(said: &str, words: &[&str]) -> bool {
    match said.contains(|c: char| needs_no_space(c) && is_of_a_word(c)) {
        true => said.chars().filter(|&c| is_of_a_word(c)).count() <= 2,
        false => words.len() == 1,
    }
}
