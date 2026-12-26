//! Tells the words of a text from its marks, as speech models write them in the languages that
//! Dardo hears.

use super::{ENDS, needs_no_space};
use crate::tables::LOWERED;
use crate::text::{digit_value, in_ranges, is_space};
use crate::unicode::is_letter;

/// A comma, a colon or a dash: more is to come.
pub const PAUSES: [char; 9] = [',', ':', '-', '–', '—', '،', '、', '，', '：'];

pub fn is_digit(c: char) -> bool {
    digit_value(c).is_some()
}

/// All else is a mark or a space.
pub fn is_of_a_word(c: char) -> bool {
    is_letter(c) || is_digit(c)
}

pub fn is_capital(c: char) -> bool {
    in_ranges(LOWERED, c)
}

/// A letter that has a capital and is none.
pub fn is_small(c: char) -> bool {
    is_letter(c) && c.is_lowercase()
}

/// Whether it closes a quote or a bracket right behind a mark. In German "“" does, and behind
/// a wide mark it opens the next one.
pub fn closes(c: char, is_wide: bool) -> bool {
    "\"'”’»«)]}」』）】》〉］｝".contains(c) || !is_wide && "“‘".contains(c)
}

/// Whether `c` is the question mark of Greek. Behind any other letter it is a semicolon.
pub fn asks_in_greek(before: &str, c: char) -> bool {
    let is_greek = |c: char| is_letter(c) && matches!(c, '\u{370}'..='\u{3FF}' | '\u{1F00}'..='\u{1FFF}');
    let word = before.trim_end_matches(|c: char| closes(c, false));
    matches!(c, ';' | '\u{37E}') && word.ends_with(is_greek)
}

/// The words without the marks around them, and a `,` where marks part two of them. Signs that
/// need no space are one word from mark to mark: nobody sees where one of theirs ends.
pub fn words(text: &str) -> Vec<&str> {
    let parts = |c: char| c == ';' || PAUSES.contains(&c) || ENDS.contains(&c);
    let (mut words, mut rest) = (vec![], text);
    while let Some(at) = rest.find(is_of_a_word) {
        if !words.is_empty() && rest[..at].contains(parts) {
            words.push(",");
        }
        let word = first_word(&rest[at..]);
        words.push(word);
        rest = &rest[at + word.len()..];
    }
    words
}

/// The word that `text` begins with.
pub fn first_word(text: &str) -> &str {
    let is_wide = text.starts_with(needs_no_space);
    let is_over = |c: char| match is_wide {
        true => !needs_no_space(c) || !is_of_a_word(c),
        false => needs_no_space(c) || is_space(c) || matches!(c, '–' | '—' | '…'),
    };
    let end = text.find(is_over).unwrap_or(text.len());
    text[..end].trim_end_matches(|c: char| !is_of_a_word(c))
}
