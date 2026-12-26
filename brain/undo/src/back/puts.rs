//! Puts one thing after the other, and looks at what came of it.

#[cfg(test)]
mod tests;

use crate::computer::{Computer, Look};
use crate::taken::{Became, Stays};

use super::goal::{Goal, WAITS};

/// Of one thing. Two that move each other would go on for ever.
const MOST: u8 = 2;

pub(super) struct Puts<'a, C> {
    pub computer: &'a mut C,
    /// How many. Each of them can have moved another thing: a tab that closes shows the
    /// one beside it.
    pub done: usize,
    is_stopped: bool,
}

impl<'a, C: Computer> Puts<'a, C> {
    pub fn new(computer: &'a mut C) -> Puts<'a, C> {
        Puts {
            computer,
            done: 0,
            is_stopped: false,
        }
    }

    /// It is put, unless it is as it should be. One that has had its turn is put once
    /// more only if it was right and has moved since.
    pub fn turn<L>(&mut self, goal: &mut Goal<L, C::One, C::State>) {
        let (is_first, was_right) = (goal.became == WAITS, goal.became == Became::Back);
        let was_tried = goal.puts > 0 && goal.became != Became::Stuck(Stays::Unseen);
        let is_open = goal.is_said && (is_first || was_right || was_tried);
        if !is_open {
            return;
        }
        let (was, touches) = (goal.now.clone(), goal.looked.1);
        if goal.looked != (self.done, self.computer.touches()) {
            if is_first && self.stops() {
                return;
            }
            self.look(goal);
        }
        let is_touched = goal.looked.1 != touches;
        goal.became = match () {
            () if goal.is_right() => Became::Back,
            () if !is_first && !was_right => goal.became,
            () if goal.now == Look::Silent => Became::Stuck(Stays::Unseen),
            () if goal.now == Look::Gone => Became::Stuck(Stays::IsGone),
            () if self.stops() => WAITS,
            // The user is at the computer just now. What has moved may be theirs, and what closes would take
            // with it what they are writing there. It can be asked for once more.
            () if is_touched && (goal.now != was || goal.before == Look::Gone) => {
                self.is_stopped = true;
                WAITS
            }
            () if goal.puts == MOST => Became::Stuck(Stays::DidNotWork),
            () => self.put(goal),
        };
    }

    fn put<L>(&mut self, goal: &mut Goal<L, C::One, C::State>) -> Became {
        let answer = self.computer.put(&goal.one, &goal.before);
        self.done += 1;
        goal.puts += 1;
        self.look(goal);
        self.is_stopped |= answer == Err(Stays::Stopped);
        match answer {
            Err(Stays::Unseen) => Became::Stuck(Stays::Unseen),
            _ if goal.is_right() => Became::Back,
            Err(why) => Became::Stuck(why),
            Ok(()) if goal.now == Look::Silent => Became::Stuck(Stays::Unseen),
            Ok(()) => Became::Stuck(Stays::DidNotWork),
        }
    }

    fn look<L>(&mut self, goal: &mut Goal<L, C::One, C::State>) {
        // Asked before the look: what the user does meanwhile is seen the next time.
        goal.looked = (self.done, self.computer.touches());
        goal.now = self.computer.look(&goal.one);
    }

    /// Whoever has stopped it once has stopped all that is left.
    fn stops(&mut self) -> bool {
        self.is_stopped = self.is_stopped || !self.computer.goes_on();
        self.is_stopped
    }
}
