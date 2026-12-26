//! Full stops that end no sentence: they belong to a number, a letter or a short form.

use super::marks::{first_word, is_capital, is_digit, is_small, words};
use crate::Language;
use crate::ending::{Ending, ending};
use crate::text::lower;
use crate::tongue::Tongue;
use crate::unicode::is_letter;

/// In any language. "Meine Frau" can end a sentence, too: then two come together.
const BEFORE_A_NAME: &str = "mr mrs ms dr prof st jr sr sra srta dra dña hr fr frau mme mlle sig dott dhr mevr mw \
                             mt vs ej";
/// Only for whoever speaks this one. Elsewhere sentences end with some of them: "mio" is "mine"
/// in Italian, "al" is "already" in Dutch, and "es" is "it" in German.
const BEFORE_A_NAME_IN: [(Language, &str); 9] = [
    (Language::French, "m ex"),
    // Every noun has a capital here, so the next word does not tell that these go on.
    (Language::German, "bspw bzw ca co evtl exkl ggf inkl mio mrd zzgl"),
    (Language::Italian, "es"),
    (Language::Portuguese, "d ex"),
    (Language::Dutch, "bijv"),
    (Language::Polish, "p ul al pl św ks np tzw"),
    (Language::Greek, "κ κα δρ αγ"),
    (Language::Arabic, "د أ م"),
    (Language::Vietnamese, "tp"),
];
const BEFORE_A_NUMBER: &str = "no nr nº núm num n p pág pag s art vol cap kap chap fig abb tel ext blz str godz \
                               αρ σελ κεφ τηλ ص";
/// In German, "am 3." is the third.
const BEFORE_A_PLACE: &str = "am im ins zum zur vom beim der die das den dem des ein eine einen einem einer bis ab \
                              seit jede jeden jedem jeder jedes";
/// In German and in Polish, which writes them small.
const MONTHS: &str = "januar jänner februar märz april mai juni juli august september oktober november dezember \
                      stycznia lutego marca kwietnia maja czerwca lipca sierpnia września października listopada \
                      grudnia";

/// Whether the sentence goes on behind its full stop. `said`: up to there. `next`: from the
/// next word on.
pub fn goes_on(said: &str, next: &str, tongue: Tongue) -> bool {
    let words = words(said);
    let Some((&word, before)) = words.split_last() else {
        return false;
    };
    // Nothing else stands between the two, as in "C++." and "5 €.".
    said.ends_with(word)
        && (is_a_place(word, before, next, tongue)
            || is_short(word, next, tongue)
            || is_a_letter(said, word, before, next, tongue))
}

/// "1. Milk", "am 3. Mai", "der 2. Stock".
fn is_a_place(word: &str, before: &[&str], next: &str, tongue: Tongue) -> bool {
    let is_number = word.chars().all(|c| is_digit(c) || c == '.');
    let is_german = tongue.other() == Some(Language::German);
    let has_dates = is_german || tongue.other() == Some(Language::Polish);
    let is_behind_an_article = is_german && before.last().is_some_and(|word| is_one_of(BEFORE_A_PLACE, word));
    is_number && (before.is_empty() || is_behind_an_article || has_dates && is_one_of(MONTHS, first_word(next)))
}

/// "Dr. Lang", "No. 5", "p.m.".
fn is_short(word: &str, next: &str, tongue: Tongue) -> bool {
    // "Sig.ra", "Dott.ssa".
    let begins = word.split('.').next().unwrap_or(word);
    let mut theirs = BEFORE_A_NAME_IN
        .iter()
        .filter(|(language, _)| tongue.other() == Some(*language));
    is_one_of(BEFORE_A_NAME, begins)
        || theirs.any(|(_, forms)| is_one_of(forms, begins))
        || next.starts_with(is_digit) && is_one_of(BEFORE_A_NUMBER, word)
        || has_stops_inside(word)
}

/// "p.m", "z.B", "EE.UU", and neither "example.com" nor "v2.0".
fn has_stops_inside(word: &str) -> bool {
    let mut parts = word
        .split('.')
        .map(|part| part.chars().filter(|&c| is_letter(c)).count());
    let begins_short = parts.next().is_some_and(|letters| letters <= 2);
    word.contains('.') && !word.contains(is_digit) && begins_short && parts.all(|letters| letters <= 3)
}

/// "J. K. Morrow", "z. B. Äpfel", and not "plan B. Then".
fn is_a_letter(said: &str, word: &str, before: &[&str], next: &str, tongue: Tongue) -> bool {
    if !stands_alone(word) || !next.starts_with(is_letter) {
        return false;
    }
    let next_word = first_word(next);
    let is_before_another = stands_alone(next_word) && next[next_word.len()..].starts_with('.');
    let is_behind_another = matches!(before, [.., letter, ","] if stands_alone(letter));
    let named = before.iter().rev().find(|word| **word != ",");
    let is_behind_a_name = named.is_some_and(|word| word.contains(is_capital));
    // "Write to J. Smith", and not "with a C.": what has an article is a thing. In Spanish "a" is "to".
    let has_an_article = matches!(before.last(), Some(&("a" | "an" | "the"))) && !tongue.may_be_spanish();
    let is_awaited = || !has_an_article && ending(&said[..said.len() - word.len()], tongue) == Ending::GoesOn;
    is_before_another || is_behind_another || word.contains(is_capital) && (is_behind_a_name || is_awaited())
}

/// One letter, in a script that has capitals. In Korean one sign can be a whole word.
fn stands_alone(word: &str) -> bool {
    word.chars().count() == 1 && word.contains(|c: char| is_capital(c) || is_small(c))
}

fn is_one_of(list: &str, word: &str) -> bool {
    let word = lower(word);
    list.split(' ').any(|one| one == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaks(language: Language) -> Tongue {
        Tongue::first_of(&[language.code().to_owned()])
    }

    #[test]
    fn a_name_comes_behind_a_short_form_in_any_case() {
        let each = |forms: &str, tongue: Tongue| {
            for form in forms.split(' ').flat_map(|form| [form.to_owned(), form.to_uppercase()]) {
                assert!(goes_on(&format!("Kiwi kiwi {form}"), "Kiwi.", tongue), "{form}");
            }
        };
        each(BEFORE_A_NAME, Tongue::UNKNOWN);
        for (language, forms) in BEFORE_A_NAME_IN {
            each(forms, speaks(language));
        }
    }

    /// "No. 5 is broken." is one sentence, and "No. Open the mail." is two.
    #[test]
    fn other_short_forms_go_on_only_with_a_digit() {
        for form in BEFORE_A_NUMBER.split(' ') {
            let said = format!("Kiwi kiwi {form}");
            assert!(goes_on(&said, "5 kiwi.", Tongue::UNKNOWN), "{form}");
            assert!(!goes_on(&said, "Kiwi.", Tongue::UNKNOWN), "{form}");
        }
    }

    #[test]
    fn a_number_goes_on_in_german_and_as_a_date_in_polish() {
        let [german, polish] = [Language::German, Language::Polish].map(speaks);
        for article in BEFORE_A_PLACE.split(' ') {
            let said = format!("Kiwi {article} 3");
            assert!(goes_on(&said, "Kiwi.", german), "{article}");
            assert!(!goes_on(&said, "Kiwi.", polish), "{article}");
        }
        for month in MONTHS.split(' ') {
            let goes_on = |tongue| goes_on("Kiwi kiwi 3", month, tongue);
            assert_eq!(
                [german, polish, Tongue::UNKNOWN].map(goes_on),
                [true, true, false],
                "{month}"
            );
        }
    }
}
