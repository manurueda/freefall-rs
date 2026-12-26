//! What a computer has to tell and to do so that something can be put back.

use crate::taken::{Stays, Thing};

/// What a look at a thing says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look<S> {
    Is(S),
    /// It is not there.
    Gone,
    /// Its app does not say.
    Silent,
}

impl<S: PartialEq> Look<S> {
    /// Whether both say the same. Two that say nothing do not: nobody knows.
    pub(crate) fn is(&self, other: &Look<S>) -> bool {
        *self != Look::Silent && self == other
    }
}

pub trait Computer {
    /// One of its things: this field, that window. Two are equal when they are the
    /// same one.
    type One: Clone + PartialEq;
    /// How a thing is: what is written in it, which tab is on.
    type State: Clone + PartialEq;

    fn thing(&self, one: &Self::One) -> Thing;
    /// It goes when the other one closes: a field in a window that came up.
    fn is_in(&self, one: &Self::One, other: &Self::One) -> bool;
    /// Where the user is: the tab that is on, its window, the app in front. These go
    /// back when all others have, the lowest first. `None`: it goes in its turn.
    fn comes_last(&self, one: &Self::One) -> Option<u8>;
    fn look(&mut self, one: &Self::One) -> Look<Self::State>;
    /// It is to be like that again. [`Look::Gone`]: it was not there, so it closes.
    /// Whether it is so, the next look says.
    fn put(&mut self, one: &Self::One, before: &Look<Self::State>) -> Result<(), Stays>;
    /// Another number once the user has pressed or turned anything.
    fn touches(&self) -> u32;
    /// Nobody has stopped it.
    fn goes_on(&self) -> bool;
}
