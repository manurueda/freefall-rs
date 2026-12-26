//! What one part of an address is: a number, a language, the title of a text, a place on the page. It is one of these
//! only when nobody can read something else in it, and what is none of them is nothing that anybody here knows.

use dardo_lines::links::decoded;
use dardo_text::Language;

use super::words::acts;

/// What stands between the slashes, with each code as what it stands for. A slash at the end does not matter. `None`:
/// a part is empty, or a site may read it in another way than this does.
pub(super) fn of(path: &str) -> Option<Vec<String>> {
    if path.is_empty() {
        return Some(vec![]);
    }
    path.strip_suffix('/').unwrap_or(path).split('/').map(plain).collect()
}

fn plain(part: &str) -> Option<String> {
    // In an address such a sign means something, and in a code it does not. Not every site keeps the two apart.
    let hides_a_sign = |rest: &str| {
        let sign = rest.get(..2).and_then(|code| u8::from_str_radix(code, 16).ok());
        sign.is_none_or(|sign| sign.is_ascii_control() || br"/\?#&=%;@:".contains(&sign))
    };
    let is_plain = !part.is_empty() && !part.split('%').skip(1).any(hides_a_sign);
    decoded(part).filter(|part| is_plain && is_of_letters(part))
}

/// Of a text whose codes stood for bytes that are no letter it is false.
pub(super) fn is_of_letters(decoded: &str) -> bool {
    !decoded.contains(char::REPLACEMENT_CHARACTER)
}

pub(super) fn is_number(part: &str, longest: usize) -> bool {
    (1..=longest).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
}

/// `es`, `en-us`, `pt_BR`.
pub(super) fn is_language(part: &str) -> bool {
    let is_code = |code: &str| code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic());
    let mut codes = part.splitn(2, ['-', '_']);
    let is_known = codes
        .next()
        .is_some_and(|code| is_code(code) && Language::of(code).is_some());
    is_known && codes.next().is_none_or(is_code)
}

/// `the-night-trains-of-europe.html`: who calls a page so has written something to read. No word in it acts, and none
/// may be a key or the number of something.
pub(super) fn is_title(part: &str) -> bool {
    let title = part
        .strip_suffix(".html")
        .or_else(|| part.strip_suffix(".htm"))
        .unwrap_or(part);
    let between = if title.contains('_') { '_' } else { '-' };
    let words: Vec<&str> = title.split(between).collect();
    let has_a_digit = |word: &str| word.bytes().any(|b| b.is_ascii_digit());
    let is_word = |word: &str| {
        let longest = if has_a_digit(word) { 8 } else { 24 };
        (1..=longest).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    title.len() <= 160
        && words.len() >= 4
        && words.iter().all(|word| is_word(word))
        && words.iter().filter(|word| !has_a_digit(word)).count() >= 3
        && !acts(&words.join(" "))
}

/// `#early-history`. `#/…` and `#!…` are ways inside of a program that is on the page.
pub(super) fn is_place(fragment: &str) -> bool {
    let is_sign = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    (1..=60).contains(&fragment.len()) && fragment.bytes().all(is_sign) && !acts(&in_words(fragment))
}

/// "add To Cart" of "addToCart", and "log out" of "log-out".
fn in_words(place: &str) -> String {
    let mut words = String::new();
    for c in place.chars() {
        let is_letter = c.is_ascii_alphanumeric();
        let begins = c.is_ascii_uppercase() && !words.ends_with(|before: char| before.is_ascii_uppercase());
        if (begins || !is_letter) && !words.ends_with(' ') {
            words.push(' ');
        }
        if is_letter {
            words.push(c);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_the_parts_that_every_site_reads_in_it() {
        for (path, parts) in [
            ("", Some(vec![])),
            ("docs", Some(vec!["docs"])),
            ("docs/a+b/", Some(vec!["docs", "a+b"])),
            ("%64ocs/M%C3%A1laga%20x", Some(vec!["docs", "Málaga x"])),
            ("a@b;c=d&e:f", Some(vec!["a@b;c=d&e:f"])),
            ("/", None),
            ("docs//a", None),
            ("docs//", None),
            ("a%2Fb", None),
            ("a%2fb", None),
            ("a%5Cb", None),
            ("a%3Fb", None),
            ("a%23b", None),
            ("a%26b", None),
            ("a%3Db", None),
            ("a%25b", None),
            ("a%3Bb", None),
            ("a%40b", None),
            ("a%3Ab", None),
            ("a%0Ab", None),
            ("a%7Fb", None),
            ("a%FFb", None),
            ("a%C3", None),
            ("a%4", None),
            ("a%é", None),
            ("a%+1", None),
        ] {
            let read = of(path);
            let read: Option<Vec<&str>> = read.as_ref().map(|read| read.iter().map(String::as_str).collect());
            assert_eq!(read, parts, "{path}");
        }
    }

    #[test]
    fn a_language_is_one_that_is_known_with_a_country_or_without() {
        for part in ["es", "en-us", "en-US", "pt_BR", "ja", "ca"] {
            assert!(is_language(part), "{part}");
        }
        for part in [
            "", "e", "xx", "go", "eng", "es-", "es-419", "es-e1", "es-es-es", "english", "en.php",
        ] {
            assert!(!is_language(part), "{part}");
        }
    }

    #[test]
    fn a_title_is_written_to_be_read() {
        for part in [
            "the-night-trains-of-europe",
            "ten_soups_for_cold_evenings.html",
            "12-26-the-train-is-back",
            "la-mia-vecchia-stazione-20261226.htm",
        ] {
            assert!(is_title(part), "{part}");
        }
        for part in [
            "",
            "----",
            "the-night-trains",
            "the-night-trains-of-",
            "the night trains of europe",
            "the-night-trains-of-León",
            "the-night-trains-Of-europe",
            "the-night_trains-of-europe",
            "the-night-trains-of-europe.html.html",
            "the-night-trains-of-europe.pdf",
            "12-26-2026-old-trains",
            "the-night-train-8f3a2b9c1",
            "the-night-train-123456789",
            "the-way-to-pay-for-a-train",
        ] {
            assert!(!is_title(part), "{part}");
        }
    }

    #[test]
    fn a_place_is_a_name_in_which_nothing_acts() {
        for place in [
            "timetable",
            "Early_history",
            "L10-L20",
            "2026",
            "the-log-of-a-train",
            "aTitleInWords",
        ] {
            assert!(is_place(place), "{place}");
        }
        for place in [
            "",
            "/trains",
            "!trains",
            "a=b",
            "a.b",
            "a%20b",
            "año",
            "logout",
            "LogOut",
            "LOGOUT",
            "log-out",
            "Log--Out",
            "log_Out",
            "signOut",
            "addToCart",
            "step2Delete",
            "my-DELETE",
        ] {
            assert!(!is_place(place), "{place}");
        }
    }
}
