//! The part of a text that has to change to make it another one. The rest stays,
//! and with it what an editor knows of it: how it looks, and the user's place.

use dardo_text::unicode::{is_letter, without_marks};

/// It makes one sign of the two beside it, such as a family.
const JOINER: char = '\u{200d}';

/// In place of so many units from `start` come these `words`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit<'a> {
    /// In UTF-16 units, as macOS counts.
    pub start: usize,
    pub length: usize,
    pub words: &'a str,
}

/// `None`: they are the same.
pub fn edit<'a>(now: &str, before: &'a str) -> Option<Edit<'a>> {
    if now == before {
        return None;
    }
    let may_begin = |at: &usize| is_between(now, *at) && is_between(before, *at);
    let start = (0..=same(now.chars(), before.chars()))
        .rev()
        .find(may_begin)
        .unwrap_or(0);
    // Of what is left, so that the two ends never overlap.
    let (rest, words) = (&now[start..], &before[start..]);
    let may_end = |end: &usize| is_between(now, now.len() - end) && is_between(before, before.len() - end);
    let end = same(rest.chars().rev(), words.chars().rev());
    let end = (0..=end).rev().find(may_end).unwrap_or(0);
    let units = |text: &str| text.encode_utf16().count();
    Some(Edit {
        start: units(&now[..start]),
        length: units(&rest[..rest.len() - end]),
        words: &words[..words.len() - end],
    })
}

/// How many bytes both have in common from where they begin.
fn same(one: impl Iterator<Item = char>, other: impl Iterator<Item = char>) -> usize {
    let same = one.zip(other).take_while(|(one, other)| one == other);
    same.map(|(sign, _)| sign.len_utf8()).sum()
}

/// Whether a sign ends there, with all that belongs to it.
fn is_between(text: &str, at: usize) -> bool {
    let Some((before, after)) = text.split_at_checked(at) else {
        return false;
    };
    let (Some(last), Some(next)) = (before.chars().next_back(), after.chars().next()) else {
        return true;
    };
    // Two of these letters are a flag, so of three in a row the third begins one.
    let is_of_a_flag = |sign: &char| ('\u{1f1e6}'..='\u{1f1ff}').contains(sign);
    let letters = before.chars().rev().take_while(is_of_a_flag).count();
    let is_in_a_flag = is_of_a_flag(&next) && letters % 2 == 1;
    last != JOINER && !belongs(next) && !is_in_a_flag
}

/// It belongs to the sign before it: an accent, a variation, a joiner.
fn belongs(sign: char) -> bool {
    let is_accent = || without_marks(sign.encode_utf8(&mut [0; 4])).is_empty();
    // A vowel of an Indian script that stands beside its letter. For the tables it is neither mark nor letter.
    let is_vowel_sign = || sign.is_alphabetic() && !sign.is_numeric() && !is_letter(sign);
    match sign {
        _ if sign.is_ascii() => false,
        JOINER | '\u{200c}' => true,
        // The frame of a key, the colours of skin, the letters in the flag of Scotland.
        '\u{20dd}'..='\u{20e4}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}' => true,
        _ => is_accent() || is_vowel_sign(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As an app does it.
    fn done(now: &str, edit: Edit) -> String {
        let mut units: Vec<u16> = now.encode_utf16().collect();
        let after = units.split_off(edit.start);
        units.extend(edit.words.encode_utf16());
        units.extend(&after[edit.length..]);
        String::from_utf16(&units).unwrap()
    }

    fn check(cases: &[(&str, &str, usize, usize, &str)]) {
        for &(now, before, start, length, words) in cases {
            let edit = edit(now, before).unwrap();
            assert_eq!(edit, Edit { start, length, words }, "{now:?} to {before:?}");
            assert_eq!(done(now, edit), before);
        }
    }

    #[test]
    fn only_what_differs_is_written() {
        assert_eq!(edit("Dear Ana", "Dear Ana"), None);
        assert_eq!(edit("", ""), None);
        check(&[
            ("Dear Ana", "Dear", 4, 4, ""),
            ("Dear", "Dear Ana", 4, 0, " Ana"),
            ("", "Ana", 0, 0, "Ana"),
            ("Ana", "", 0, 3, ""),
            ("The train at nine", "The train at ten", 13, 4, "ten"),
            ("one two three", "one 2 three", 4, 3, "2"),
            // The two ends never overlap.
            ("aa", "aaa", 2, 0, "a"),
            ("aaa", "aa", 2, 1, ""),
            ("na na", "na", 2, 3, ""),
            // The picture of a train is two units.
            ("🚆 at nine", "🚆 at ten", 6, 4, "ten"),
            ("nine 🚆", "ten 🚆", 0, 4, "ten"),
        ]);
    }

    #[test]
    fn a_letter_keeps_what_belongs_to_it() {
        check(&[
            ("cafe", "cafe\u{301}", 3, 1, "e\u{301}"),
            ("cafe\u{301}s", "cafes", 3, 2, "e"),
            ("a\u{301}", "e\u{301}", 0, 2, "e\u{301}"),
            // Beside its letter, and below it.
            ("\u{915}\u{940}", "\u{915}\u{93f}", 0, 2, "\u{915}\u{93f}"),
            ("\u{915}\u{941}", "\u{915}", 0, 2, "\u{915}"),
            // Whole signs are cut apart, whatever the script.
            ("二〇", "二一", 1, 1, "一"),
            ("好。", "好！", 1, 1, "！"),
        ]);
    }

    #[test]
    fn an_emoji_and_a_flag_stay_whole() {
        check(&[
            ("👩", "👩\u{200d}🚀", 0, 2, "👩\u{200d}🚀"),
            ("👩\u{200d}🚀", "👩\u{200d}🔬", 0, 5, "👩\u{200d}🔬"),
            ("👨\u{200d}🚀", "👩\u{200d}🚀", 0, 5, "👩\u{200d}🚀"),
            ("❤", "❤\u{fe0f}", 0, 1, "❤\u{fe0f}"),
            ("👍", "👍🏽", 0, 2, "👍🏽"),
            ("👍👍", "👍", 2, 2, ""),
            ("1", "1\u{fe0f}\u{20e3}", 0, 1, "1\u{fe0f}\u{20e3}"),
            ("🇪🇸", "🇪🇪", 0, 4, "🇪🇪"),
            ("🇦🇸", "🇪🇸", 0, 4, "🇪🇸"),
            ("🇪🇸🇫🇷", "🇪🇸🇮🇹", 4, 4, "🇮🇹"),
            ("🇫🇷", "🇪🇸🇫🇷", 0, 0, "🇪🇸"),
        ]);
    }
}
