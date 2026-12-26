//! A text that grows while the user still says it, sentence by sentence. Its
//! words are theirs: whoever orders them says which sentence goes where, and
//! copies none.

use dardo_kernel::Sentence;
use dardo_text::tongue::Tongue;

/// Something written, piece by piece.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    /// What they spoke when it was opened.
    tongue: Tongue,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// The sentence that it came from.
    from: u64,
    /// `None`: these are words of its own.
    said: Option<Sentence>,
    words: String,
}

/// The only place where a word of it may come from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    /// All since it was opened, and what opened it.
    pub sentences: Vec<Sentence>,
    pub tongue: Tongue,
    /// Words of their own that Dardo knows how to spell.
    pub names: Vec<String>,
}

/// Why a piece was not taken, for whoever wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsaid {
    /// Nothing of the text came from that sentence.
    NoPiece(u64),
}

impl Unsaid {
    pub fn told(&self) -> String {
        match self {
            Unsaid::NoPiece(number) => format!("nothing in it came from s{number}"),
        }
    }
}

impl Text {
    pub fn new(tongue: Tongue) -> Text {
        Text { tongue, pieces: vec![] }
    }

    /// Somebody wrote it for them.
    pub fn composed(words: String, tongue: Tongue) -> Text {
        let piece = Piece {
            from: 0,
            said: None,
            words,
        };
        Text {
            tongue,
            pieces: vec![piece],
        }
    }

    /// The sentence belongs to it as they said it.
    pub fn add(&mut self, sentence: &Sentence) {
        self.pieces.push(Piece {
            from: sentence.number,
            said: Some(sentence.clone()),
            words: sentence.words.clone(),
        });
    }

    /// The same in other words: a part of a sentence, or put as they asked. It comes
    /// from one of the sentences `from`, or from any when there are none.
    pub fn put(&mut self, from: &[u64], words: &str, _said: &Said) -> Result<(), Unsaid> {
        self.pieces.push(Piece {
            from: from.last().copied().unwrap_or_default(),
            said: None,
            words: words.into(),
        });
        Ok(())
    }

    /// Other words for what came from the sentence `piece`, because of the sentences
    /// `from`. Without any words it is taken out.
    pub fn change(&mut self, piece: u64, words: &str, _from: &[u64], _said: &Said) -> Result<(), Unsaid> {
        let Some(at) = self.pieces.iter().rposition(|it| it.from == piece) else {
            return Err(Unsaid::NoPiece(piece));
        };
        if words.is_empty() {
            self.pieces.remove(at);
        } else {
            (self.pieces[at].said, self.pieces[at].words) = (None, words.into());
        }
        Ok(())
    }

    /// That sentence stands for others that were heard wrong. True: some of its
    /// words were put in another way, and somebody has to say them again.
    pub fn hears(&mut self, sentence: &Sentence) -> bool {
        let mut is_put = false;
        for piece in &mut self.pieces {
            if sentence.replaces.contains(&piece.from) {
                if piece.said.is_some() {
                    piece.from = sentence.number;
                    piece.said = Some(sentence.clone());
                    piece.words.clone_from(&sentence.words);
                } else {
                    is_put = true;
                }
            }
        }
        self.pieces.retain(|piece| !piece.words.is_empty());
        is_put
    }

    /// As it goes out.
    pub fn whole(&self) -> String {
        self.pieces
            .iter()
            .fold(String::new(), |before, piece| match &piece.said {
                Some(sentence) => sentence.after(&before),
                None if before.is_empty() => piece.words.clone(),
                None => format!("{before} {}", piece.words),
            })
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;

    fn sentence(number: u64, words: &str) -> Sentence {
        Sentence {
            number,
            words: words.into(),
            goes_on: None,
            replaces: vec![],
            began: Instant::now(),
            ended: Instant::now(),
            may_change: true,
        }
    }

    #[test]
    fn it_grows_with_each_sentence_and_changes_where_they_say() {
        let mut text = Text::new(Tongue::ENGLISH);
        let said = Said::default();
        text.add(&sentence(2, "The train is late."));
        text.add(&Sentence {
            goes_on: Some(", ".into()),
            ..sentence(3, "but I come.")
        });
        text.put(&[4], "See you at nine.", &said).unwrap();
        assert_eq!(text.whole(), "The train is late, but I come. See you at nine.");

        text.change(4, "See you at ten.", &[5], &said).unwrap();
        text.change(2, "", &[5], &said).unwrap();
        assert_eq!(text.whole(), "but I come. See you at ten.");
        assert_eq!(text.change(9, "x", &[5], &said), Err(Unsaid::NoPiece(9)));
    }

    #[test]
    fn what_was_heard_wrong_is_mended_and_what_was_put_is_said_again() {
        let mut text = Text::new(Tongue::ENGLISH);
        text.add(&sentence(1, "The rain is late."));
        text.put(&[1, 2], "Wait for me.", &Said::default()).unwrap();
        let right = Sentence {
            replaces: vec![1],
            ..sentence(3, "The train is late.")
        };
        assert!(!text.hears(&right));
        assert_eq!(text.whole(), "The train is late. Wait for me.");
        let again = Sentence {
            replaces: vec![2],
            ..sentence(4, "Wait for us.")
        };
        assert!(text.hears(&again), "those words were not the ones that they said");
        let never = Sentence {
            replaces: vec![3],
            ..sentence(5, "")
        };
        assert!(!text.hears(&never));
        assert_eq!(text.whole(), "Wait for me.");
    }
}
