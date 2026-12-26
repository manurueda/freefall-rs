//! What the model has heard of an order, and the words in which it hears what to do next.
//!
//! It gets one part after another while the user still talks, so each note says again whether they do. All of these words
//! were tried with a real model on invented orders. Whoever changes one tries them again.

use dardo_list::Id;
use dardo_text::sentences::{ENDS, needs_no_space};

use crate::in_hand::numbered;

/// Of the commands behind one that has to wait, and of that one.
pub const WAITS: &str = "not run: it waits until they have finished";
/// Of what was dropped, because they changed it or do not want it.
pub const ANOTHER_WAY: &str = "not run: they want it another way";
pub const NOT_WANTED: &str = "not run: they no longer want it";
/// Nobody could cut the rest of the order into parts any more.
pub const ALL_OF_IT: &str = "They have finished. All that they said is yours now: do what of it is not done yet.";

const TALK: &str = "They are still talking";
const FINISHED: &str = "They have finished";
/// What stands between two pieces of what somebody says, beside the [`ENDS`] of a sentence.
const BETWEEN: [char; 9] = [',', ';', ':', '，', '、', '；', '：', '،', '؛'];

#[derive(Debug, Clone, Default)]
pub struct Told {
    /// The order that they are in. `None`: nobody has said which.
    order: Option<u32>,
    /// All that they said in it until the model heard of it last.
    said: String,
    parts: Vec<Part>,
}

/// Something that it knows of, or that was done without it.
#[derive(Debug, Clone)]
struct Part {
    id: Id,
    /// As it was then.
    words: String,
    /// The order in which it was told to do it. `None`: it was not.
    asked_in: Option<u32>,
}

impl Told {
    /// What comes now is of that `order`. One of an order before can come back in this one, for they want it in another
    /// way. `is_known`: that part can still come back.
    pub fn turns_to(&mut self, order: u32, is_known: impl Fn(Id) -> bool) {
        if self.order.is_some_and(|last| last < order) {
            self.said.clear();
        }
        self.order = self.order.max(Some(order));
        self.parts.retain(|part| is_known(part.id));
    }

    /// Somebody else has told it so much of what they said in the order that they are in.
    pub fn knows(&mut self, said: &str) {
        (self.order, self.said) = (None, said.to_owned());
    }

    /// What is new to it of all that they `said`. From now on it knows that.
    pub fn hears(&mut self, said: &str) -> String {
        // Else a word was heard wrong, and the model reads all of it as it is now.
        let new = rest_of(said, &self.said).unwrap_or(said).to_owned();
        self.said = said.to_owned();
        new
    }

    /// The same of `words` that it is to do as a whole. They are all that they `said`, or only the sentences that one
    /// thing comes from. `None`: it knows nothing of them, so they are a question of their own. Else some of it may be
    /// done, or it was at this one before.
    pub fn hears_whole(&mut self, id: Id, words: &str, said: &str) -> Option<String> {
        let comes_again = self.words_of(id) == Some(words);
        self.did(id, words);
        if comes_again {
            return Some(self.hears(said));
        }
        let is_all = words == said || rest_of(words, &self.said).is_some();
        if !self.said.is_empty() && is_all {
            return Some(self.hears(words));
        }
        if let Some(rest) = rest_of(said, &self.said)
            && rest.starts_with(words)
        {
            // They come right after what it knows.
            self.said = said[..said.len() - rest.len() + words.len()].to_owned();
        }
        None
    }

    /// What that part was when it was done last.
    pub fn words_of(&self, id: Id) -> Option<&str> {
        self.parts.iter().find(|part| part.id == id).map(|part| &*part.words)
    }

    /// That one is done now, and it was told no part for it: it needs no model, or all their words are the question.
    pub fn did(&mut self, id: Id, words: &str) {
        self.knows_of(id, words, None);
    }

    /// What it hears of these parts, which are all that it is to do now. From now on it knows them.
    pub fn note(&mut self, parts: &[(Id, String)], have_finished: bool) -> String {
        let is_first = !self
            .parts
            .iter()
            .any(|part| part.asked_in.is_some() && part.asked_in == self.order);
        let asked = |id: Id| self.parts.iter().find(|part| part.id == id && part.asked_in.is_some());
        let note = match parts {
            [(id, now)] => one(now, asked(*id).map(|part| &*part.words), is_first, have_finished),
            _ => several(parts, have_finished),
        };
        for (id, words) in parts {
            self.knows_of(*id, words, self.order);
        }
        note
    }

    fn knows_of(&mut self, id: Id, words: &str, asked_in: Option<u32>) {
        let at = self.parts.iter().position(|part| part.id == id);
        let before = at.and_then(|at| self.parts.remove(at).asked_in);
        self.parts.push(Part {
            id,
            words: words.to_owned(),
            asked_in: asked_in.or(before),
        });
    }
}

/// Of one part as it is `now`. `before`: the words in which the model was told to do it. `is_first`: it was told to do
/// none in this order.
fn one(now: &str, before: Option<&str>, is_first: bool, have_finished: bool) -> String {
    let they = if have_finished { FINISHED } else { TALK };
    match before.map(|before| (before, rest_of(now, before))) {
        Some((before, None)) => format!("{they}. Instead of \"{before}\" they want: \"{now}\""),
        Some((before, Some(more))) if !more.is_empty() => format!("{they}, and add to \"{before}\": \"{more}\""),
        None if is_first && !have_finished => format!(
            "{TALK}, and what they want comes to you part by part. Do only this part now, to its end: \"{now}\". What \
             sends, pays, deletes or closes something waits until they have finished: stop right before it. Until then \
             no words to them and no plan, only commands, and DONE alone, or DONE and the answer if they ask for one."
        ),
        _ => format!("{they}. Your next part: \"{now}\""),
    }
}

fn several(parts: &[(Id, String)], have_finished: bool) -> String {
    let (all, first) = (numbered(parts), parts.first().map_or(0, |(id, _)| *id));
    let tick = format!("After the last command of a part cross it off by its number: tick {first}.");
    match have_finished {
        true => format!(
            "{FINISHED}. Do what is left, in this order, all in one reply: {all}. {tick} Write no plan: they see one."
        ),
        false => format!("{TALK}. Your next parts, in this order, all in one reply: {all}. {tick}"),
    }
}

/// What the model hears of a part that was put back, or of which not `all` could be.
pub fn is_back(part: &str, all: bool) -> String {
    let what = match all {
        true => "it back as it was.",
        false => "back what it could. Look at the screen.",
    };
    format!("\"{part}\" is not wanted any more, and Dardo has put {what}")
}

/// What stands behind `before` in `now`. `None`: `now` does not begin with it, or goes on in the middle of a word. A
/// sentence that had only seemed to be over loses its full stop.
fn rest_of<'a>(now: &'a str, before: &str) -> Option<&'a str> {
    if before.is_empty() {
        return Some(now);
    }
    let before = before.trim_end_matches(ENDS);
    let rest = now.strip_prefix(before)?;
    let is_of_a_word = |c: char| c.is_alphanumeric() && !needs_no_space(c);
    let is_cut = before.ends_with(is_of_a_word) && rest.starts_with(is_of_a_word);
    let is_between = |c: char| c.is_whitespace() || ENDS.contains(&c) || BETWEEN.contains(&c);
    (!is_cut).then(|| rest.trim_start_matches(is_between))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: Id, words: &str) -> (Id, String) {
        (id, words.into())
    }

    /// Letter by letter as the words were tried.
    #[test]
    fn each_note_is_for_what_the_model_knows_and_whether_they_still_talk() {
        const FIRST: &str = "They are still talking, and what they want comes to you part by part. Do only this part \
                             now, to its end: \"open the mail\". What sends, pays, deletes or closes something waits \
                             until they have finished: stop right before it. Until then no words to them and no plan, \
                             only commands, and DONE alone, or DONE and the answer if they ask for one.";
        let mail = || vec![part(1, "open the mail")];
        for (knows, parts, talking, finished) in [
            (
                vec![],
                mail(),
                FIRST,
                "They have finished. Your next part: \"open the mail\"",
            ),
            (
                vec![part(1, "open the notes")],
                vec![part(2, "find the bill")],
                "They are still talking. Your next part: \"find the bill\"",
                "They have finished. Your next part: \"find the bill\"",
            ),
            // It was dropped, and nothing of it has changed.
            (
                mail(),
                mail(),
                "They are still talking. Your next part: \"open the mail\"",
                "They have finished. Your next part: \"open the mail\"",
            ),
            (
                mail(),
                vec![part(1, "open the mail, and find the bill")],
                "They are still talking, and add to \"open the mail\": \"and find the bill\"",
                "They have finished, and add to \"open the mail\": \"and find the bill\"",
            ),
            (
                mail(),
                vec![part(1, "open the mailbox")],
                "They are still talking. Instead of \"open the mail\" they want: \"open the mailbox\"",
                "They have finished. Instead of \"open the mail\" they want: \"open the mailbox\"",
            ),
            (
                mail(),
                vec![part(1, "open the notes")],
                "They are still talking. Instead of \"open the mail\" they want: \"open the notes\"",
                "They have finished. Instead of \"open the mail\" they want: \"open the notes\"",
            ),
            // Among several a part stands only as it is now.
            (
                mail(),
                vec![part(1, "open the notes"), part(4, "find the bill")],
                "They are still talking. Your next parts, in this order, all in one reply: 1. \"open the notes\" 4. \
                 \"find the bill\". After the last command of a part cross it off by its number: tick 1.",
                "They have finished. Do what is left, in this order, all in one reply: 1. \"open the notes\" 4. \"find \
                 the bill\". After the last command of a part cross it off by its number: tick 1. Write no plan: they \
                 see one.",
            ),
        ] {
            for (have_finished, note) in [(false, talking), (true, finished)] {
                let mut told = Told::default();
                told.turns_to(1, |_| true);
                if !knows.is_empty() {
                    told.note(&knows, false);
                }
                assert_eq!(told.note(&parts, have_finished), note);
                for (id, words) in &parts {
                    assert_eq!(told.words_of(*id), Some(&**words), "it knows it now");
                }
            }
        }
        assert_eq!(
            [true, false].map(|all| is_back("open the mail", all)),
            [
                "\"open the mail\" is not wanted any more, and Dardo has put it back as it was.",
                "\"open the mail\" is not wanted any more, and Dardo has put back what it could. Look at the screen."
            ]
        );
    }

    #[test]
    fn of_what_they_said_it_hears_only_what_is_new() {
        for (knows, said, new) in [
            ("", "Open the mail.", "Open the mail."),
            ("", "… and open the mail.", "… and open the mail."),
            ("Open the mail.", "Open the mail. Find the bill.", "Find the bill."),
            (
                "Open the mail.",
                "Open the mail and find the bill.",
                "and find the bill.",
            ),
            ("Open the mail", "Open the mail. ¿Y la factura?", "¿Y la factura?"),
            ("Open the mail.", "Open the mail.", ""),
            ("メールを開いて", "メールを開いて請求書を探して。", "請求書を探して。"),
            // Some of it was heard wrong.
            (
                "Open the male.",
                "Open the mail. Find the bill.",
                "Open the mail. Find the bill.",
            ),
            (
                "Open the mail",
                "Open the mailbox. Find it.",
                "Open the mailbox. Find it.",
            ),
        ] {
            let mut told = Told::default();
            told.knows(knows);
            assert_eq!(told.hears(said), new, "{knows}");
            assert_eq!(told.hears(said), "", "it knows that now");
        }
    }

    /// Without it whatever is done would be done again, and with it all the others would.
    #[test]
    fn what_goes_to_it_as_a_whole_is_all_of_it_or_a_question_of_its_own() {
        const ALL: &str = "Open the mail. Write to Ana. Close it.";
        for (knows, words, new, then) in [
            ("", ALL, None, ""),
            ("Open the mail.", ALL, Some("Write to Ana. Close it."), ""),
            ("Open the male.", ALL, Some(ALL), ""),
            (ALL, ALL, Some(""), ""),
            // Only the sentences of a text are.
            ("Open the mail.", "Write to Ana.", None, "Close it."),
            (ALL, "Write to Ana.", None, ""),
            ("Open the mail. Write", "Write to Ana.", None, "to Ana. Close it."),
            // The rest of them is another part.
            (
                "Open the mail.",
                "Open the mail. Write to Ana.",
                Some("Write to Ana."),
                "Close it.",
            ),
        ] {
            let mut told = Told::default();
            told.knows(knows);
            assert_eq!(told.hears_whole(1, words, ALL).as_deref(), new, "{knows}: {words}");
            assert_eq!(told.hears(ALL), then, "{knows}: {words}");
            // It was broken off, and comes again as it was. Another one of the same words is new.
            let more = format!("{ALL} Now.");
            assert_eq!(told.hears_whole(1, words, &more).as_deref(), Some("Now."));
            assert_eq!(told.hears_whole(2, "Write to Ana.", &more), None);
        }
    }

    #[test]
    fn another_order_is_new_to_it() {
        const SAID: &str = "Open the mail.";
        let mut told = Told::default();
        told.turns_to(1, |_| true);
        told.did(1, "open the notes");
        let first = told.note(&[part(2, "open the mail")], false);
        assert!(
            first.contains("part by part"),
            "nobody had told it to do the one before: {first}"
        );
        assert_eq!((told.hears(SAID), told.hears(SAID)), (SAID.into(), "".into()));
        // That one can still go back.
        told.turns_to(2, |_| true);
        assert_eq!(told.words_of(2), Some("open the mail"));
        assert_eq!(told.hears(SAID), SAID, "they say it once more");
        assert!(told.note(&[part(3, "open the mail")], false).contains("part by part"));
        // And come again in this order, in another way.
        told.turns_to(1, |_| true);
        assert_eq!(told.hears(SAID), "");
        told.turns_to(2, |id| id > 2);
        assert_eq!((told.hears(SAID), told.words_of(2)), ("".into(), None));
        // Whoever asked it before has told it the first words.
        told.knows("Open the notes.");
        told.turns_to(3, |_| false);
        assert_eq!(told.hears("Open the notes. Write."), "Write.");
    }
}
