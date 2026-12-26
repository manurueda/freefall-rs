//! What a line of the Director means. Nobody guesses here: a line that is none of
//! those that its instructions teach means nothing, and it is asked to say it again.

use dardo_lines::{is_quote, said};
use dardo_list::{Id, Line, Part, Quest, Step, Within};
use dardo_text::text::{digit_value, is_space, lstrip, strip};

/// All that one line, already cut, stands for on the list: in this order, and one
/// right behind the other. Empty: nobody can read it. Only the words that the
/// instructions teach are English: what they want done stands in their own language.
pub fn read(line: &str) -> Vec<Line> {
    meant(bare(line)).unwrap_or_default()
}

fn meant(line: &str) -> Option<Vec<Line>> {
    for (word, meant) in [("WAIT", Line::Wait), ("DONE", Line::Done)] {
        if let Some(rest) = line.strip_prefix(word) {
            return is_over(rest).then(|| vec![meant]);
        }
    }
    let (kind, rest) = first_word(line);
    let (number, rest) = first_word(rest);
    if (kind, unmarked(number), rest) == ("UNDO", "ALL", "") {
        return Some(vec![Line::UndoAll]);
    }
    let id = entry(number)?;
    let one = match kind {
        "NOW" => Line::Now(id, step(rest)?),
        "READY" => Line::Ready(id, step(rest)?),
        "FIND" => Line::Find(id, quest(rest)?),
        "TEXT" => Line::Text(id, place(rest)?),
        "ADD" => return added(id, rest),
        "CHANGE" => change(id, rest)?,
        "UNDO" if rest.is_empty() => Line::Undo(id),
        _ => return None,
    };
    Some(vec![one])
}

/// Without what a model puts around a line.
pub(crate) fn bare(line: &str) -> &str {
    let is_around = |c: char| is_space(c) || c == '`';
    let line = line.trim_matches(is_around);
    line.strip_prefix("- ").unwrap_or(line).trim_matches(is_around)
}

/// Its words stand in quotes, so they may go on in the next line. In any other line
/// a quote means nothing.
pub(crate) fn has_quoted_words(line: &str) -> bool {
    let (_, rest) = first_word(bare(line));
    let (number, words) = first_word(rest);
    let (first, rest) = first_word(words);
    let comes_before = within(first).is_some() || sentence(first).is_some();
    entry(number).is_some() && (words.starts_with(is_quote) || comes_before && rest.starts_with(is_quote))
}

/// Where somebody looks, as a line says it.
pub(crate) const fn spelled(within: Within) -> &'static str {
    match within {
        Within::Web => "web",
        Within::Open => "open",
        Within::Files => "files",
    }
}

fn within(word: &str) -> Option<Within> {
    let all = [Within::Web, Within::Open, Within::Files];
    all.into_iter().find(|within| spelled(*within) == word)
}

/// Of WAIT and DONE only the word counts. After a mark a model may say why.
fn is_over(rest: &str) -> bool {
    let next = lstrip(rest).chars().next();
    next.is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

fn step(words: &str) -> Option<Step> {
    let words = whole(words)?;
    if let Some(question) = words.strip_prefix("answer:") {
        return whole(question).map(Step::Answer);
    }
    // "Send 3 mails to the team" is something to do.
    let (first, rest) = first_word(&words);
    let sends = entry(rest).filter(|_| first == "send");
    Some(sends.map_or(Step::Do(words), Step::Send))
}

/// `web "when does the museum close"`.
fn quest(words: &str) -> Option<Quest> {
    let (place, question) = first_word(words);
    Some(Quest {
        within: within(place)?,
        asks: quoted(question)?,
    })
}

/// `to Ana`.
fn place(words: &str) -> Option<String> {
    let (to, whom) = first_word(words);
    whole(whom).filter(|_| to == "to")
}

/// `s4`, `"words"`, or `s4 "words"`: that sentence, put in these words. It goes in as
/// they said it and gets its words right behind. So a later line about that sentence
/// finds them, and nobody has to learn another kind of line.
fn added(id: Id, words: &str) -> Option<Vec<Line>> {
    let (first, rest) = first_word(words);
    let Some(number) = sentence(first) else {
        return quoted(words).map(|words| vec![Line::Add(id, Part::Words(words))]);
    };
    let as_said = Line::Add(id, Part::Said(number));
    if rest.is_empty() {
        return Some(vec![as_said]);
    }
    quoted(rest).map(|words| vec![as_said, Line::Mend(id, number, words)])
}

/// The list takes a TEXT and a FIND with a number that it knows for a change.
fn change(id: Id, words: &str) -> Option<Line> {
    let (first, rest) = first_word(words);
    if first == "to" {
        return place(words).map(|whom| Line::Text(id, whom));
    }
    if let Some(number) = sentence(first) {
        // Without any words it is taken out.
        return in_quotes(rest).map(|words| Line::Mend(id, number, words));
    }
    // "Open the notes" is a step.
    if within(first).is_some() && is_quoted(rest) {
        return quest(words).map(|quest| Line::Find(id, quest));
    }
    step(words).map(|step| Line::Change(id, step))
}

/// Words that need no quotes. A model may put some around all of them.
fn whole(words: &str) -> Option<String> {
    let words = strip(words);
    if is_quoted(words) {
        return quoted(words);
    }
    // One that opens and does not close: there the line was cut off.
    let last = words.rfind(is_quote);
    let is_cut_off = last.is_some_and(|at| words[..at].chars().next_back().is_none_or(is_space));
    (!is_cut_off && !words.is_empty()).then(|| words.to_owned())
}

/// Words that need quotes. A break alone is something: they want a new line.
fn quoted(words: &str) -> Option<String> {
    in_quotes(words).filter(|words| words.chars().any(|c| c != ' '))
}

fn is_quoted(words: &str) -> bool {
    let rest = words.strip_prefix(is_quote);
    rest.is_some_and(|rest| rest.ends_with(is_quote))
}

/// All between the first quote and the last one, also with others in it. `None`:
/// it was cut off.
fn in_quotes(words: &str) -> Option<String> {
    let inner = words.strip_prefix(is_quote)?.strip_suffix(is_quote)?;
    // After a `\` the last one is a part of the words.
    let escapes = inner.chars().rev().take_while(|c| *c == '\\').count();
    if escapes % 2 == 1 {
        return None;
    }
    said(&format!("\"{inner}\"")).ok()
}

/// `s4`.
fn sentence(word: &str) -> Option<u64> {
    number(word.strip_prefix('s')?)
}

/// The number of an entry.
fn entry(word: &str) -> Option<Id> {
    number(unmarked(word))?.try_into().ok()
}

/// `1.` and `1:` are 1.
fn unmarked(number: &str) -> &str {
    number.strip_suffix(['.', ':']).unwrap_or(number)
}

/// In the digits of any script: a model that writes Arabic may take its own.
fn number(word: &str) -> Option<u64> {
    let more = |number: u64, c| number.checked_mul(10)?.checked_add(digit_value(c)?.into());
    word.chars().try_fold(0, more).filter(|_| !word.is_empty())
}

/// The first word, and all that comes after it.
fn first_word(words: &str) -> (&str, &str) {
    let (first, rest) = words.split_once(is_space).unwrap_or((words, ""));
    (first, lstrip(rest))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::INSTRUCTIONS;

    fn to_do(words: &str) -> Step {
        Step::Do(words.into())
    }

    fn answer(question: &str) -> Step {
        Step::Answer(question.into())
    }

    fn find(id: Id, within: Within, asks: &str) -> Line {
        Line::Find(
            id,
            Quest {
                asks: asks.into(),
                within,
            },
        )
    }

    fn add(id: Id, words: &str) -> Line {
        Line::Add(id, Part::Words(words.into()))
    }

    /// Each of them is one on the list, too.
    fn all_read(lines: impl IntoIterator<Item = (&'static str, Line)>) {
        for (line, meant) in lines {
            assert_eq!(read(line), [meant], "{line}");
        }
    }

    #[test]
    fn each_kind_of_line_is_read_as_it_is_meant() {
        all_read([
            ("NOW 1 open the mail", Line::Now(1, to_do("open the mail"))),
            (
                "READY 4 delete the old notes",
                Line::Ready(4, to_do("delete the old notes")),
            ),
            ("READY 4 send 3", Line::Ready(4, Step::Send(3))),
            (
                "READY 4 send 3 mails to the team",
                Line::Ready(4, to_do("send 3 mails to the team")),
            ),
            ("READY 4 send it to Ana", Line::Ready(4, to_do("send it to Ana"))),
            // The list lets it wait all the same.
            ("NOW 4 send 3", Line::Now(4, Step::Send(3))),
            (
                "READY 5 answer: which train is quicker?",
                Line::Ready(5, answer("which train is quicker?")),
            ),
            ("READY 5 answer the mail", Line::Ready(5, to_do("answer the mail"))),
            (
                "FIND 2 web \"when does the museum close\"",
                find(2, Within::Web, "when does the museum close"),
            ),
            (
                "FIND 2 open \"which tab has the timetable\"",
                find(2, Within::Open, "which tab has the timetable"),
            ),
            (
                "FIND 2 files \"where is the packing list\"",
                find(2, Within::Files, "where is the packing list"),
            ),
            ("TEXT 3 to Ana", Line::Text(3, "Ana".into())),
            ("TEXT 3 to here", Line::Text(3, "here".into())),
            (
                "TEXT 3 to the tab of the shop",
                Line::Text(3, "the tab of the shop".into()),
            ),
            ("ADD 3 s4", Line::Add(3, Part::Said(4))),
            ("ADD 3 \"I arrive at five.\"", add(3, "I arrive at five.")),
            (
                "CHANGE 1 open the mail of May",
                Line::Change(1, to_do("open the mail of May")),
            ),
            ("CHANGE 4 send 3", Line::Change(4, Step::Send(3))),
            (
                "CHANGE 5 answer: which bus is quicker?",
                Line::Change(5, answer("which bus is quicker?")),
            ),
            ("CHANGE 3 to Tom", Line::Text(3, "Tom".into())),
            (
                "CHANGE 2 web \"when does the zoo close\"",
                find(2, Within::Web, "when does the zoo close"),
            ),
            (
                "CHANGE 2 files \"where is the old list\"",
                find(2, Within::Files, "where is the old list"),
            ),
            (
                "CHANGE 3 s2 \"I arrive at six.\"",
                Line::Mend(3, 2, "I arrive at six.".into()),
            ),
            ("CHANGE 3 s2 \"\"", Line::Mend(3, 2, String::new())),
            ("UNDO 1", Line::Undo(1)),
            ("UNDO ALL", Line::UndoAll),
            ("WAIT", Line::Wait),
            ("DONE", Line::Done),
        ]);
    }

    #[test]
    fn what_they_want_stands_in_any_language() {
        all_read([
            (
                "NOW 1 abre el correo y busca la última factura",
                Line::Now(1, to_do("abre el correo y busca la última factura")),
            ),
            (
                "READY 5 answer: ¿qué planta aguanta mejor la sombra?",
                Line::Ready(5, answer("¿qué planta aguanta mejor la sombra?")),
            ),
            (
                "NOW 1 öffne „Notizen“ und geh zur letzten",
                Line::Now(1, to_do("öffne „Notizen“ und geh zur letzten")),
            ),
            ("NOW 1 „Notizen“ öffnen", Line::Now(1, to_do("„Notizen“ öffnen"))),
            (
                "FIND 2 web „Wann fährt der letzte Zug nach Bern?“",
                find(2, Within::Web, "Wann fährt der letzte Zug nach Bern?"),
            ),
            (
                "READY 4 σβήσε τις παλιές σημειώσεις",
                Line::Ready(4, to_do("σβήσε τις παλιές σημειώσεις")),
            ),
            ("TEXT 3 to την Άννα", Line::Text(3, "την Άννα".into())),
            ("NOW ١ افتح التقويم", Line::Now(1, to_do("افتح التقويم"))),
            ("READY ٤ send ٣", Line::Ready(4, Step::Send(3))),
            ("ADD ٣ s١٢", Line::Add(3, Part::Said(12))),
            ("NOW 1 カレンダーを開いて", Line::Now(1, to_do("カレンダーを開いて"))),
            ("ADD 3 \"五時に着きます。\"", add(3, "五時に着きます。")),
            ("CHANGE 1 打开五月的日历", Line::Change(1, to_do("打开五月的日历"))),
            ("CHANGE 3 s2 \"我六点到。\"", Line::Mend(3, 2, "我六点到。".into())),
        ]);
    }

    #[test]
    fn a_sentence_put_in_other_words_goes_in_first_and_gets_its_words_then() {
        for (line, words) in [
            ("ADD 3 s4 \"I am late.\"", "I am late."),
            ("ADD 3 s4 \"\\nTwo towels\"", "\nTwo towels"),
            (
                "ADD 3 s4 \"She says \"maybe\" to that.\"",
                "She says \"maybe\" to that.",
            ),
            (
                "ADD 3 s4 \"Trae \\\"El faro\\\" y\\nuna manta.\"",
                "Trae \"El faro\" y\nuna manta.",
            ),
            ("ADD 3 s4 „Bring „Der Garten“ mit.“", "Bring „Der Garten“ mit."),
            ("ADD ٣ s٤ \"أنا متأخر.\"", "أنا متأخر."),
            (
                "ADD 3 s4 \"「駅」で待って。\\n五時に着く。\"",
                "「駅」で待って。\n五時に着く。",
            ),
            // They want a new line.
            ("ADD 3 s4 \"\\n\"", "\n"),
            // In the words a number is only a word.
            ("- `ADD 3. s4 \"s5 is a train.\"`", "s5 is a train."),
        ] {
            let both = [Line::Add(3, Part::Said(4)), Line::Mend(3, 4, words.into())];
            assert_eq!(read(line), both, "{line}");
        }
    }

    #[test]
    fn what_a_model_puts_around_a_line_does_not_count() {
        let mail = || Line::Now(1, to_do("open the mail"));
        all_read([
            ("  NOW 1 open the mail \t", mail()),
            ("`NOW 1 open the mail`", mail()),
            ("- NOW 1 open the mail", mail()),
            ("- `NOW 1 open the mail`", mail()),
            ("NOW 1. open the mail", mail()),
            ("NOW 1: open the mail", mail()),
            ("NOW  1  open the mail", mail()),
            ("READY 4 send 3.", Line::Ready(4, Step::Send(3))),
            ("UNDO 1.", Line::Undo(1)),
            ("UNDO ALL.", Line::UndoAll),
            ("```WAIT```", Line::Wait),
            ("WAIT: half a sentence", Line::Wait),
            ("WAIT…", Line::Wait),
            ("DONE.", Line::Done),
            ("DONE (praise)", Line::Done),
            ("DONE, nothing follows", Line::Done),
        ]);
    }

    #[test]
    fn a_text_is_all_between_the_first_quote_and_the_last() {
        all_read([
            ("ADD 1 \"say \"hi\" to her\"", add(1, "say \"hi\" to her")),
            ("ADD 1 \"“Late” is all he said\"", add(1, "“Late” is all he said")),
            ("ADD 1 “I come later.”", add(1, "I come later.")),
            ("ADD 1 „Ich komme später.“", add(1, "Ich komme später.")),
            ("ADD 1 \"\\nTwo towels\"", add(1, "\nTwo towels")),
            // They want a new line.
            ("ADD 1 \"\\n\"", add(1, "\n")),
            ("ADD 1 \"a\\tb \\\"c\\\" d\\\\e\"", add(1, "a\tb \"c\" d\\e")),
            ("ADD 1 \"it ends in \\\\\"", add(1, "it ends in \\")),
            ("`ADD 1 \"I come later.\"`", add(1, "I come later.")),
            // A step needs none, and may have them.
            (
                "CHANGE 1 \"which trains go to Bern on Friday\"",
                Line::Change(1, to_do("which trains go to Bern on Friday")),
            ),
            ("NOW 1 \"open the mail\"", Line::Now(1, to_do("open the mail"))),
            ("READY 4 \"send 3\"", Line::Ready(4, Step::Send(3))),
            ("TEXT 3 to \"Ana\"", Line::Text(3, "Ana".into())),
            ("READY 5 answer: \"is it far?\"", Line::Ready(5, answer("is it far?"))),
            // These are only a part of it.
            (
                "CHANGE 1 open \"Notes\" and the mail",
                Line::Change(1, to_do("open \"Notes\" and the mail")),
            ),
            (
                "NOW 1 buy nails of 5\" tomorrow",
                Line::Now(1, to_do("buy nails of 5\" tomorrow")),
            ),
        ]);
    }

    #[test]
    fn what_is_none_of_the_lines_is_not_guessed() {
        for line in [
            "",
            "```",
            "I have opened the mail.",
            "* NOW 1 open the mail",
            "1. NOW 1 open the mail",
            "NOW",
            "NOW 1",
            "NOW 1.",
            "NOW open the mail",
            "NOW: 1 open the mail",
            "NOW one open the mail",
            "NOW1 open the mail",
            "NOW 1open the mail",
            "NOW -1 open the mail",
            "NOW 4294967296 open the mail",
            "NOW 1 \"\"",
            "NOW 1 \"open the mail",
            "NOW 1 open the \"mail of",
            "Now 1 open the mail",
            "now 1 open the mail",
            "OPEN 1 the mail",
            "GO",
            "GO 4",
            "GO 4 send 3",
            "SEND 3",
            "READY 4",
            "READY send 3",
            "READY 5 answer:",
            "READY 5 answer: \"\"",
            "FIND 2",
            "FIND 2 web",
            "FIND 2 \"when does the museum close\"",
            "FIND 2 web when does the museum close",
            "FIND 2 mail \"when does the museum close\"",
            "FIND 2 web \"\"",
            "FIND 2 web \"when does the museum",
            "TEXT 3",
            "TEXT 3 to",
            "TEXT 3 Ana",
            "TEXT 3 To Ana",
            "TEXT to Ana",
            "TEXT 3 to \"Ana",
            "ADD 3",
            "ADD 3 I arrive at five.",
            "ADD 3 4",
            "ADD 3 s",
            "ADD 3 S4",
            "ADD 3 s4 s5",
            "ADD 3 s4 I am late.",
            "ADD 3 s4 \"\"",
            "ADD 3 s4 \" \"",
            "ADD 3 s4 \"I am",
            "ADD 3 s4 \"I am late.\" s5",
            "ADD 3 s4 s5 \"I am late.\"",
            "ADD 3 s4 to \"I am late.\"",
            "ADD 3 4 \"I am late.\"",
            "ADD 3 s \"I am late.\"",
            "ADD s4 \"I am late.\"",
            "ADD 3 s18446744073709551616",
            "ADD 3 \"\"",
            "ADD 3 \" \"",
            "ADD 3 \"I arrive at",
            "ADD 3 \"she said \\\"",
            "ADD 3 'I arrive at five.'",
            "ADD 3 \"I arrive at five.\" to Ana",
            "ADD 3 then \"I arrive at five.\"",
            "CHANGE 3",
            "CHANGE 3 to",
            "CHANGE 3 s2",
            "CHANGE 3 s2 I arrive at six.",
            "CHANGE 3 s2 \"I arrive",
            "CHANGE 2 web \"\"",
            "CHANGE 2 web \"when does",
            "UNDO",
            "UNDO it",
            "UNDO all",
            "UNDO 1 2",
            "UNDO ALL 3",
            "WAITING",
            "WAIT 3",
            "WAIT for it",
            "Wait.",
            "DONE 3",
            "DONE it",
            "DONE_",
            "Done.",
        ] {
            assert_eq!(read(line), [], "{line}");
        }
    }

    #[test]
    fn only_words_in_quotes_go_on_in_the_next_line() {
        for (line, may) in [
            ("ADD 3 \"Milk", true),
            ("- ADD ٣ „Milch", true),
            ("ADD 3 s4 \"Milk", true),
            ("ADD 3 s4 Milk", false),
            ("CHANGE 3 s2 \"Milk", true),
            ("FIND 2 web \"when does", true),
            ("CHANGE 1 \"which trains", true),
            ("NOW 1 open the \"mail of", false),
            ("Here it is: \"Milk", false),
            ("DONE \"Milk", false),
        ] {
            assert_eq!(has_quoted_words(line), may, "{line}");
        }
    }

    /// The text and this file say the same.
    #[test]
    fn every_kind_of_line_that_the_instructions_teach_can_be_read() {
        let is_taught = |line: &&str| {
            let (first, _) = first_word(line);
            first.len() > 1 && first.chars().all(|c| c.is_ascii_uppercase())
        };
        let mut kinds = BTreeSet::new();
        for line in INSTRUCTIONS.lines().filter(is_taught) {
            let filled = match (line.find('<'), line.find('>')) {
                (Some(from), Some(to)) => format!("{}open the mail{}", &line[..from], &line[to + 1..]),
                _ => line.to_owned(),
            };
            assert!(!read(&filled).is_empty(), "{filled}");
            kinds.insert(first_word(line).0);
        }
        let all = ["ADD", "CHANGE", "DONE", "FIND", "NOW", "READY", "TEXT", "UNDO", "WAIT"];
        assert_eq!(kinds, BTreeSet::from(all));
        assert!(INSTRUCTIONS.contains("UNDO ALL"));
        for within in [Within::Web, Within::Open, Within::Files] {
            assert!(INSTRUCTIONS.contains(&format!("\"{}\"", spelled(within))));
        }
    }
}
