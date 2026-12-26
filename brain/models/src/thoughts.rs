//! Takes the thoughts out of a reply. Some servers leave them in it, between
//! `<think>` and `</think>`, before what the model writes for others.

const BEGIN: &str = "<think>";
const END: &str = "</think>";

/// Of a reply that comes in pieces.
#[derive(Debug, Default)]
pub struct Thoughts {
    at: At,
    /// What came and is not decided: it may be the beginning of one of the two.
    held: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum At {
    /// Nothing is written yet.
    #[default]
    Start,
    Inside,
    /// From here on everything is for others.
    After,
}

impl Thoughts {
    /// What of the reply so far is for others and was not handed on yet.
    pub fn without(&mut self, piece: &str) -> String {
        if self.at == At::After {
            return piece.into();
        }
        self.held += piece;
        if self.at == At::Start {
            let text = self.held.trim_start();
            if let Some(thought) = text.strip_prefix(BEGIN) {
                self.held = thought.into();
                self.at = At::Inside;
            } else if BEGIN.starts_with(text) {
                return String::new();
            } else {
                self.at = At::After;
                return self.rest();
            }
        }
        if let Some((_, text)) = self.held.split_once(END) {
            self.held = text.into();
            self.at = At::After;
            return self.rest();
        }
        // The end may come in two pieces.
        let keep = (0..END.len()).rev().find(|&n| self.held.ends_with(&END[..n]));
        self.held = END[..keep.unwrap_or_default()].into();
        String::new()
    }

    /// What was held when the reply ended.
    pub fn rest(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        if self.at == At::Inside { String::new() } else { held }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pieces: &[&str]) -> String {
        let mut thoughts = Thoughts::default();
        let mut text: String = pieces.iter().map(|piece| thoughts.without(piece)).collect();
        text += &thoughts.rest();
        text
    }

    #[test]
    fn a_thought_before_the_reply_is_left_out_however_it_is_cut() {
        let reply = "\n<think>\nclick 1 2 </ or </thin? No.\n</think>\n\nwait 1\n";
        assert_eq!(read(&[reply]), "\n\nwait 1\n");
        let letters: Vec<String> = reply.chars().map(String::from).collect();
        let letters: Vec<&str> = letters.iter().map(String::as_str).collect();
        assert_eq!(read(&letters), "\n\nwait 1\n");
        assert_eq!(read(&["<think>", "</think>", "ok"]), "ok");
        // It thought until there was no room left.
        assert_eq!(read(&["<think>I would click 1 2"]), "");
    }

    #[test]
    fn every_other_reply_is_handed_on_as_it_comes() {
        let mut thoughts = Thoughts::default();
        for piece in ["cli", "ck 1 2\n", "say \"<think>\"", "</think>"] {
            assert_eq!(thoughts.without(piece), piece);
        }
        // What looks like the beginning of a thought and is none.
        assert_eq!(read(&["  <", "th", "ing>"]), "  <thing>");
        assert_eq!(read(&[" <thi"]), " <thi");
        assert_eq!(read(&["", " ", ""]), " ");
    }
}
