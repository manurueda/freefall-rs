//! What was there before each line, for as long as somebody may want it back. It is
//! in memory only.

use std::marker::PhantomData;

use crate::computer::Computer;
use crate::taken::Taken;

/// Of the lines `L`: the things `O` that they changed, and how each was, `S`.
pub struct Kept<L, O, S> {
    lines: PhantomData<(L, O, S)>,
}

impl<L, O, S> Default for Kept<L, O, S> {
    fn default() -> Kept<L, O, S> {
        Kept { lines: PhantomData }
    }
}

impl<L: Clone + PartialEq, O: Clone + PartialEq, S: Clone + PartialEq> Kept<L, O, S> {
    /// Another line begins.
    pub fn begins(&mut self, _line: L, _computer: &mut impl Computer<One = O, State = S>) {}

    /// The line under way is about to change this one. Whether somebody can say how it
    /// is now: if not, nobody can put it back.
    pub fn changes(&mut self, _one: O, _computer: &mut impl Computer<One = O, State = S>) -> bool {
        false
    }

    /// This was not there before that line, and is now: a window, a tab.
    pub fn came_up(&mut self, _line: &L, _one: O, _computer: &mut impl Computer<One = O, State = S>) {}

    /// The line under way is over, whatever came of it.
    pub fn ends(&mut self, _computer: &mut impl Computer<One = O, State = S>) {}

    /// Nobody asks for anything just now. What the last line did may still be on its
    /// way: it is looked at once more.
    pub fn settles(&mut self, _computer: &mut impl Computer<One = O, State = S>) {}

    /// Nobody wants these back any more.
    pub fn forget(&mut self, _lines: &[L]) {}

    /// What these lines did goes back, from the last change to the first. The answer
    /// has one for each thing that they changed.
    pub fn take_back(&mut self, _lines: &[L], _computer: &mut impl Computer<One = O, State = S>) -> Vec<Taken<L>> {
        vec![]
    }
}
