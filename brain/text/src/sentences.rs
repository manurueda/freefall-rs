//! Where one sentence ends and the next begins, in what a speech model wrote
//! down.

pub(crate) mod marks;
mod stops;
#[cfg(test)]
mod tests;

use std::ops::Range;

use self::marks::{asks_in_greek, closes, is_capital, is_digit, is_of_a_word, is_small};
use crate::ending::{Ending, ending};
use crate::text::{is_space, strip};
use crate::tongue::Tongue;
use crate::unicode::is_letter;

/// What ends a sentence, wherever it is written.
pub const ENDS: [char; 9] = ['.', '!', '?', '…', '。', '！', '？', '．', '؟'];

/// Chinese and Japanese signs and their marks: nothing stands between two words
/// of them.
pub fn needs_no_space(c: char) -> bool {
    matches!(
        c,
        '\u{3000}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FF00}'..='\u{FFEF}'
            | '\u{20000}'..='\u{3FFFF}'
    )
}

/// The sentences of `text`, in their order. Between two there is only white
/// space, and nothing is left out.
///
/// In doubt a mark ends nothing: then two come together a little later, which
/// nobody notices. A cut too many makes half a sentence.
pub fn sentences(text: &str, tongue: Tongue) -> Vec<&str> {
    let (mut all, mut from, mut at) = (vec![], 0, 0);
    while let Some(marks) = next_marks(text, at) {
        at = marks.end;
        if is_end(&text[from..at], &text[marks], &text[at..], tongue) {
            all.push(strip(&text[from..at]));
            from = at;
        }
    }
    all.push(strip(&text[from..]));
    all.retain(|sentence| !sentence.is_empty());
    all
}

/// The next marks from `at` on that can end a sentence, with the quotes and the
/// brackets that close behind them.
fn next_marks(text: &str, at: usize) -> Option<Range<usize>> {
    let mut letters = text[at..].char_indices().map(|(i, c)| (at + i, c));
    let (start, first) = letters.find(|&(i, c)| ENDS.contains(&c) || asks_in_greek(&text[..i], c))?;
    let is_wide = needs_no_space(first);
    let behind = &text[start + first.len_utf8()..];
    let rest = behind.trim_start_matches(|c: char| ENDS.contains(&c) || closes(c, is_wide));
    // In French a space stands in front of it: « Oui. »
    let quote = rest.trim_start_matches(is_space).strip_prefix('»');
    let rest = quote
        .filter(|rest| rest.is_empty() || rest.starts_with(is_space))
        .unwrap_or(rest);
    Some(start..text.len() - rest.len())
}

/// Whether `sentence` is over with the `marks` at its end. `rest`: what stands
/// behind them.
fn is_end(sentence: &str, marks: &str, rest: &str, tongue: Tongue) -> bool {
    let Some((at, first)) = rest.char_indices().find(|&(_, c)| is_of_a_word(c)) else {
        return false;
    };
    let said = &sentence[..sentence.len() - marks.len()];
    let (between, next) = rest.split_at(at);
    let first = in_dutch(between, next).unwrap_or(first);
    let is_wide = marks.contains(needs_no_space);
    let is_closed = marks.ends_with(|c: char| closes(c, is_wide));
    match () {
        // Of several marks the last one counts: "Open it. …"
        () if between.contains(ENDS) => false,
        // "3.5", "example.com"
        () if !is_wide && !between.starts_with(is_space) => false,
        // 「はい。」と: only a capital shows that nothing more belongs to a quote.
        () if is_closed && (is_wide || !is_capital(first)) => false,
        // The models begin every sentence with a capital.
        () if !is_wide && is_small(first) && has_capitals(said) => false,
        // "３．５"
        () if marks == "．" && said.ends_with(is_digit) && is_digit(first) => false,
        () if marks == "." && stops::goes_on(said, next, tongue) => false,
        () => ending(sentence, tongue) != Ending::GoesOn,
    }
}

/// Behind a word that is cut short the next one has the capital of the
/// sentence: "'t Is", "'s Avonds".
fn in_dutch(between: &str, next: &str) -> Option<char> {
    let mut letters = next.chars();
    letters.next().filter(|_| between.ends_with(['\'', '’']))?;
    letters.next().filter(|&c| is_space(c))?;
    letters.find(|&c| is_of_a_word(c))
}

/// Where its script has none, a small letter in the next sentence says nothing.
fn has_capitals(said: &str) -> bool {
    let last = said.chars().rev().find(|&c| is_letter(c));
    last.is_none_or(|c| is_capital(c) || is_small(c))
}
