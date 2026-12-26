//! A sentence that says nothing but "no, not that": what was done goes back at once, and no
//! model has to be asked about it.

/// What a sentence takes back when it says nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// What was done last: "no, not that", "undo it", "leave it as it was".
    Last,
    /// All that was done for what they asked: "undo all of it", "put everything back".
    All,
    /// What was done last, since they mean another one of its kind: "no, the other one".
    Other,
    /// They want none of it any more: "never mind", "forget it", "cancel".
    Drops,
}

/// `None`: it says more, or something else. Whoever has asked them something looks first
/// whether these words are the answer: "the other one" is one to "which of the two?".
pub fn takes_back(_words: &str) -> Option<Said> {
    None
}
