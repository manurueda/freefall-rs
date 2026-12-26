//! What somebody says, sentence by sentence, while they go on talking.

use dardo_text::sentences::{ENDS, needs_no_space};
use tokio::time::Instant;

/// One of them, or what they said of it until they paused. What was told stays:
/// the rest of a sentence that had only seemed to be over comes as a piece of
/// its own, and only words that were heard wrong are replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    /// Goes up through the whole session. None comes twice.
    pub number: u64,
    /// As the speech model wrote them, with their marks: only what was not told
    /// yet, unless it `replaces` something. Empty: what it replaces was never
    /// said.
    pub words: String,
    /// It belongs to the one before, which had only seemed to be over. This
    /// stands between the two in place of its full stop: " " or ", ".
    pub goes_on: Option<String>,
    /// Earlier ones that were heard wrong: this stands in their place.
    pub replaces: Vec<u64>,
    /// Its first sound.
    pub began: Instant,
    /// Its last sound.
    pub ended: Instant,
    /// Nothing came after it yet.
    pub may_change: bool,
}

impl Sentence {
    /// `before` and this as one text.
    pub fn after(&self, before: &str) -> String {
        if before.is_empty() || self.words.is_empty() {
            return format!("{before}{}", self.words);
        }
        if let Some(between) = &self.goes_on {
            return format!("{}{between}{}", before.trim_end_matches(ENDS), self.words);
        }
        let is_wide = before.ends_with(needs_no_space) && self.words.starts_with(needs_no_space);
        format!("{before}{}{}", if is_wide { "" } else { " " }, self.words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(words: &str, goes_on: Option<&str>) -> Sentence {
        Sentence {
            number: 2,
            words: words.into(),
            goes_on: goes_on.map(str::to_owned),
            replaces: vec![],
            began: Instant::now(),
            ended: Instant::now(),
            may_change: true,
        }
    }

    #[test]
    fn two_make_one_text() {
        for (before, goes_on, words, all) in [
            (
                "Open the mail.",
                None,
                "Find the bill.",
                "Open the mail. Find the bill.",
            ),
            (
                "Open the mail.",
                Some(" "),
                "and find the bill.",
                "Open the mail and find the bill.",
            ),
            (
                "The train is late.",
                Some(", "),
                "but it comes.",
                "The train is late, but it comes.",
            ),
            (
                "Can you see it?",
                Some(" "),
                "from there?",
                "Can you see it from there?",
            ),
            (
                "メールを開いて。",
                None,
                "請求書を探して。",
                "メールを開いて。請求書を探して。",
            ),
            ("打开邮件。", Some("，"), "找五月的账单。", "打开邮件，找五月的账单。"),
            ("", Some(" "), "and then stop.", "and then stop."),
            ("Open the mail.", None, "", "Open the mail."),
        ] {
            assert_eq!(sentence(words, goes_on).after(before), all);
        }
    }
}
