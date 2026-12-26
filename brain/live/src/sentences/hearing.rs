//! What a speech model wrote down, word by word: so that two of its texts can be
//! compared, and any words of one can be cut out of it with their marks.

use std::ops::Range;

use dardo_text::sentences::{needs_no_space, sentences};
use dardo_text::tongue::Tongue;
use dardo_text::unicode::casefold;

pub struct Hearing<'a> {
    /// Those with a word in them.
    pub sentences: Vec<&'a str>,
    /// Without what differs between two hearings: capitals and marks.
    pub words: Vec<String>,
    places: Vec<Place>,
}

/// Where a word stands, from its first letter to its last.
struct Place {
    sentence: usize,
    letters: Range<usize>,
}

impl<'a> Hearing<'a> {
    pub fn new(all: &'a str, tongue: Tongue) -> Hearing<'a> {
        let mut hearing = Hearing {
            sentences: vec![],
            words: vec![],
            places: vec![],
        };
        for sentence in sentences(all, tongue) {
            let (before, mut from) = (hearing.words.len(), 0);
            for (at, c) in sentence.char_indices() {
                if c.is_whitespace() || needs_no_space(c) {
                    let next = at + c.len_utf8();
                    hearing.add(sentence, from..at);
                    hearing.add(sentence, at..next);
                    from = next;
                }
            }
            hearing.add(sentence, from..sentence.len());
            if hearing.words.len() > before {
                hearing.sentences.push(sentence);
            }
        }
        hearing
    }

    /// What stands there in the next sentence, if it is a word: something with a
    /// letter or a digit.
    fn add(&mut self, sentence: &str, at: Range<usize>) {
        let is_mark = |c: char| !c.is_alphanumeric();
        let rest = sentence[at.clone()].trim_start_matches(is_mark);
        let letters = rest.trim_end_matches(is_mark);
        if letters.is_empty() {
            return;
        }
        let first = at.end - rest.len();
        let bare = casefold(letters).chars().filter(|c| c.is_alphanumeric()).collect();
        self.words.push(bare);
        self.places.push(Place {
            sentence: self.sentences.len(),
            letters: first..first + letters.len(),
        });
    }

    /// Whether these words stand there.
    pub fn has(&self, words: &[String], at: usize) -> bool {
        self.words[at..].starts_with(words)
    }

    /// `words`, cut where a sentence ends.
    pub fn cut(&self, words: Range<usize>) -> Vec<Range<usize>> {
        let mut from = words.start;
        let pieces = self.places[words].chunk_by(|one, next| one.sentence == next.sentence);
        let piece = |places: &[Place]| {
            let piece = from..from + places.len();
            from = piece.end;
            piece
        };
        pieces.map(piece).collect()
    }

    /// What stands between this word and the one before it in the same sentence.
    fn between(&self, word: usize) -> Option<&'a str> {
        let (before, place) = (self.places.get(word.checked_sub(1)?)?, self.places.get(word)?);
        let sentence = self.sentences[place.sentence];
        (before.sentence == place.sentence).then(|| &sentence[before.letters.end..place.letters.start])
    }

    /// What joins these words to those before them, if they go on with a sentence.
    pub fn goes_on(&self, words: &Range<usize>) -> Option<String> {
        let between = self.between(words.start).filter(|_| !words.is_empty())?;
        Some(between.chars().filter(|c| joins(*c)).collect())
    }

    /// These words of one sentence with their marks. What joins them to the words
    /// beside them is not theirs.
    pub fn text(&self, words: &Range<usize>) -> &'a str {
        let places = &self.places[words.clone()];
        let (Some(first), Some(last)) = (places.first(), places.last()) else {
            return "";
        };
        let sentence = self.sentences[first.sentence];
        let from = self.between(words.start).map_or(0, |between| {
            let own = between.rsplit(joins).next().unwrap_or_default();
            first.letters.start - own.len()
        });
        let to = self.between(words.end).map_or(sentence.len(), |between| {
            let own = between.split(joins).next().unwrap_or_default();
            last.letters.end + own.len()
        });
        &sentence[from..to]
    }

    pub fn letters(&self, words: Range<usize>) -> u32 {
        self.words[words].iter().map(|word| word.chars().count() as u32).sum()
    }
}

/// White space, commas, colons, semicolons and dashes: a sentence goes on after
/// them. Those of Arabic, Chinese and Japanese are at the end.
fn joins(c: char) -> bool {
    let is_dash = matches!(c, '-' | '\u{2010}'..='\u{2015}' | '－');
    is_dash || c.is_whitespace() || ",:;\u{60C}\u{61B}、，：；".contains(c)
}
