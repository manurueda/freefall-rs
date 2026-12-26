//! From what was heard until now to what is new of it, sentence by sentence.
//!
//! In each pause the speech model writes down again all that they said in one go,
//! with other marks and capitals, and now and then with another word. A cut that
//! was told stays as long as its words do, whatever stands between them now. So
//! what was heard is compared word by word, by letters and digits alone.

#[cfg(test)]
pub mod testing;

use std::cell::Cell;
use std::ops::Range;
use std::time::Duration;

use dardo_kernel::Sentence;
use dardo_text::ending::{Ending, ending};
use dardo_text::sentences::{needs_no_space, sentences};
use dardo_text::tongue::Tongue;
use dardo_text::unicode::casefold;
use tokio::time::Instant;

use crate::ears::Heard;

/// A sentence of so many words is the same one further on. One word alone can be
/// there by chance.
const ENOUGH: usize = 2;

/// So long before the first sentence something was said that is only heard later.
/// Nobody knows how long.
const A_MOMENT: Duration = Duration::from_millis(100);

/// What was told of what they say in one go.
pub struct Sentences {
    tongue: Tongue,
    /// In the order in which it was said, without what was replaced.
    told: Vec<Told>,
}

struct Told {
    number: u64,
    /// None at all: what it replaced was never said, unless that comes back.
    words: Vec<String>,
    said: Said,
    may_change: bool,
}

/// When something was said.
#[derive(Clone, Copy)]
struct Said {
    began: Instant,
    ended: Instant,
    /// What follows it was said after this moment. It is the last sound of the
    /// last hearing that ended with it.
    until: Instant,
}

/// What a hearing changes, in its order.
pub struct Changes {
    /// More was said after it.
    pub over: Vec<Change>,
    /// Its end, if that was not told yet, and whether the whole sentence can be
    /// over there.
    pub last: Option<(New, Ending)>,
}

pub enum Change {
    New(New),
    /// The one with so many before it stays as it was told.
    Stands(usize),
}

/// A piece that was not told yet.
pub struct New {
    /// So many are before it.
    at: usize,
    /// So many from there on were heard wrong, and it stands in their place.
    instead_of: usize,
    words: Vec<String>,
    text: String,
    goes_on: Option<String>,
    said: Said,
}

/// Some words of a hearing, and what was told in their place.
struct Piece {
    words: Range<usize>,
    told: Range<usize>,
    /// They are the same.
    stays: bool,
}

impl Sentences {
    pub fn new(tongue: Tongue) -> Sentences {
        Sentences { tongue, told: vec![] }
    }

    /// What they say next has nothing to do with what was told.
    pub fn begins_anew(&mut self) {
        self.told.clear();
    }

    /// `all` that they said in one go, and when they talked until then. `None`:
    /// there is no word in it, and it says nothing.
    pub fn hears(&mut self, all: &str, talked: &[Range<Instant>]) -> Option<Changes> {
        let hearing = Hearing::new(all, self.tongue);
        let (sentence, until) = (hearing.sentences.last()?, talked.last()?.end);
        let ending = ending(sentence, self.tongue);
        let pieces = self.compare(&hearing);
        let times = self.times(&pieces, &hearing, talked);
        let (mut over, mut last, mut at) = (vec![], None, 0);
        for (piece, mut said) in pieces.into_iter().zip(times) {
            let is_over = piece.words.end < hearing.words.len();
            if !is_over {
                said.until = until;
            }
            if piece.stays {
                let told = &mut self.told[piece.told.start];
                told.said = said;
                if told.may_change && is_over {
                    over.push(Change::Stands(at));
                }
            } else {
                let new = New {
                    at,
                    instead_of: piece.told.len(),
                    words: hearing.words[piece.words.clone()].to_vec(),
                    text: hearing.text(&piece.words).to_owned(),
                    goes_on: hearing.goes_on(&piece.words),
                    said,
                };
                match is_over {
                    true => over.push(Change::New(new)),
                    false => last = Some((new, ending)),
                }
            }
            at += usize::from(!piece.words.is_empty());
        }
        Some(Changes { over, last })
    }

    /// It is told now, and all that came before it in its hearing was. `count`: so
    /// many sentences were told until now.
    pub fn tells(&mut self, change: Change, may_change: bool, count: &Cell<u64>) -> Heard {
        let New {
            at,
            instead_of,
            words,
            text,
            goes_on,
            said,
        } = match change {
            Change::New(new) => new,
            Change::Stands(at) => {
                let told = &mut self.told[at];
                told.may_change = false;
                let number = told.number;
                if told.words.is_empty() {
                    self.told.remove(at);
                }
                return Heard::Stands(number);
            }
        };
        count.set(count.get() + 1);
        let number = count.get();
        // What was never said has no place, once that is sure.
        let told = (may_change || !words.is_empty()).then_some(Told {
            number,
            words,
            said,
            may_change,
        });
        let replaced = self.told.splice(at..at + instead_of, told);
        Heard::Sentence(Sentence {
            number,
            words: text,
            goes_on,
            replaces: replaced.map(|told| told.number).collect(),
            began: said.began,
            ended: said.ended,
            may_change,
        })
    }

    /// All of the hearing in its order. What was told stays where the words are the
    /// same. What lies between two that stay stands in place of what was told
    /// there, the first for the first.
    fn compare(&self, hearing: &Hearing) -> Vec<Piece> {
        let mut pieces = vec![];
        let (mut told, mut word) = (0, 0);
        while told < self.told.len() || word < hearing.words.len() {
            if let Some(one) = self.told.get(told)
                && hearing.has(&one.words, word)
            {
                let next = word + one.words.len();
                pieces.push(Piece {
                    words: word..next,
                    told: told..told + 1,
                    stays: true,
                });
                (told, word) = (told + 1, next);
                continue;
            }
            let (next, until) = self.next_that_stays(hearing, told, word);
            let (new, mut left) = (hearing.cut(word..until), told..next);
            let count = new.len();
            for (n, words) in new.into_iter().enumerate() {
                let first = self.told[left.clone()].first();
                let stays = first.is_some_and(|one| one.words == hearing.words[words.clone()]);
                // The last one stands for all that are left.
                let is_last = n + 1 == count && !stays;
                let end = if is_last {
                    left.end
                } else {
                    left.end.min(left.start + 1)
                };
                pieces.push(Piece {
                    words,
                    told: left.start..end,
                    stays,
                });
                left.start = end;
            }
            if !left.is_empty() {
                pieces.push(Piece {
                    words: until..until,
                    told: left,
                    stays: false,
                });
            }
            (told, word) = (next, until);
        }
        pieces
    }

    /// The next one from `told` on that the hearing has whole from `word` on, and
    /// where. Without one, all that is left is something else.
    fn next_that_stays(&self, hearing: &Hearing, told: usize, word: usize) -> (usize, usize) {
        let place = |one: &Told| (word..hearing.words.len()).find(|at| hearing.has(&one.words, *at));
        let mut later = (told..self.told.len()).filter(|n| self.told[*n].words.len() >= ENOUGH);
        let next = later.find_map(|n| Some((n, place(&self.told[n])?)));
        next.unwrap_or((self.told.len(), hearing.words.len()))
    }

    /// When each piece was said. What stands in the place of others has their time.
    /// The new ones share the time between two moments that are known, by their
    /// letters.
    fn times(&self, pieces: &[Piece], hearing: &Hearing, talked: &[Range<Instant>]) -> Vec<Said> {
        let known = |piece: &Piece| {
            let told = &self.told[piece.told.clone()];
            let began = told.first()?.said.began;
            Some(Said {
                began,
                ..told.last()?.said
            })
        };
        let mut times: Vec<Said> = vec![];
        for new in pieces.chunk_by(|one, next| one.told.is_empty() && next.told.is_empty()) {
            if let Some(said) = known(&new[0]) {
                times.push(said);
                continue;
            }
            let mut from = match times.last() {
                Some(before) => went_on(talked, before.until),
                None => talked[0].start,
            };
            let next = pieces
                .get(times.len() + new.len())
                .and_then(known)
                .map(|next| next.began);
            let to = next.unwrap_or(talked[talked.len() - 1].end.max(from));
            if next.is_some() && from >= to {
                // Those beside it were told as if nothing was between them. By the
                // moments when they began, it still stands there, and so does what
                // is heard between them later.
                let before = times.last().map_or(to - A_MOMENT, |before| before.began);
                from = before + (to - before) / 2;
            }
            let words = new[0].words.start..new[new.len() - 1].words.end;
            let all = hearing.letters(words.clone());
            let moment = |word: usize| from + (to - from) * hearing.letters(words.start..word) / all;
            times.extend(new.iter().map(|piece| {
                let ended = moment(piece.words.end);
                Said {
                    began: moment(piece.words.start),
                    ended,
                    until: ended,
                }
            }));
        }
        times
    }
}

/// When they went on after that moment. If they talked then, it is the moment
/// itself.
fn went_on(talked: &[Range<Instant>], after: Instant) -> Instant {
    let next = talked.iter().find(|talk| talk.end > after);
    next.map_or(after, |talk| talk.start.max(after))
}

/// What was heard, word by word.
struct Hearing<'a> {
    /// Those with a word in them.
    sentences: Vec<&'a str>,
    /// Without what differs between two hearings: capitals and marks.
    words: Vec<String>,
    places: Vec<Place>,
}

/// Where a word stands, from its first letter to its last.
struct Place {
    sentence: usize,
    letters: Range<usize>,
}

impl<'a> Hearing<'a> {
    fn new(all: &'a str, tongue: Tongue) -> Hearing<'a> {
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
    fn has(&self, words: &[String], at: usize) -> bool {
        self.words[at..].starts_with(words)
    }

    /// `words`, cut where a sentence ends.
    fn cut(&self, words: Range<usize>) -> Vec<Range<usize>> {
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
    fn goes_on(&self, words: &Range<usize>) -> Option<String> {
        let between = self.between(words.start).filter(|_| !words.is_empty())?;
        Some(between.chars().filter(|c| joins(*c)).collect())
    }

    /// These words of one sentence with their marks. What joins them to the words
    /// beside them is not theirs.
    fn text(&self, words: &Range<usize>) -> &'a str {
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

    fn letters(&self, words: Range<usize>) -> u32 {
        self.words[words].iter().map(|word| word.chars().count() as u32).sum()
    }
}

/// White space, commas, colons, semicolons and dashes: a sentence goes on after
/// them.
fn joins(c: char) -> bool {
    let is_mark = matches!(
        c,
        ',' | ':' | ';' | '-' | '\u{2010}'
            ..='\u{2015}'
            // Those of Arabic, and of Chinese and Japanese.
            | '\u{60C}'
            | '\u{61B}'
            | '、'
            | '，'
            | '：'
            | '；'
            | '－'
    );
    is_mark || c.is_whitespace()
}

#[cfg(test)]
mod tests;
