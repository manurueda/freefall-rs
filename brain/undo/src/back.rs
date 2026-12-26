//! What some lines did goes back: only what they did, and only what is still as they
//! left it.

mod goal;
mod puts;
#[cfg(test)]
mod random_orders;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;

use crate::computer::{Computer, Look};
use crate::kept::{Change, Kept};
use crate::taken::{Became, Stays, Taken, Thing};

use self::goal::{Goal, WAITS};
use self::puts::Puts;

impl<L: Clone + PartialEq, O: Clone + PartialEq, S: Clone + PartialEq> Kept<L, O, S> {
    /// What these lines did goes back, from the last change to the first. The answer
    /// has one for each thing that they changed.
    pub fn take_back(&mut self, lines: &[L], computer: &mut impl Computer<One = O, State = S>) -> Vec<Taken<L>> {
        let goals = self.put_back(lines, computer);
        goals.into_iter().map(Goal::taken).collect()
    }

    fn put_back(&mut self, lines: &[L], computer: &mut impl Computer<One = O, State = S>) -> Vec<Goal<L, O, S>> {
        // Whoever wants back what the line under way did has broken it off.
        let touches = computer.touches();
        if let Some(line) = self.under_way().filter(|line| lines.contains(&line.id)) {
            line.touches = Some(touches);
        }
        let mut goals = self.goals(lines, computer);
        let mut puts = Puts::new(computer);
        goals.iter_mut().for_each(|goal| puts.turn(goal));
        // One of those that come last may have moved another one, or brought what would not come.
        loop {
            let so_far = puts.done;
            let last = goals.iter_mut().filter(|goal| goal.last.is_some());
            last.for_each(|goal| puts.turn(goal));
            if puts.done == so_far {
                break;
            }
        }
        let computer = puts.computer;

        // What was in something that has closed is gone with it.
        let is_closed = |goal: &&Goal<L, O, S>| goal.before == Look::Gone && goal.now == Look::Gone;
        let closed: Vec<O> = goals.iter().filter(is_closed).map(|goal| goal.one.clone()).collect();
        for goal in &mut goals {
            if closed.iter().any(|closed| computer.is_in(&goal.one, closed)) {
                (goal.became, goal.stays) = (Became::Back, None);
            }
        }
        // What was stopped is kept: when they say it once more, it goes on there. So is what is in it, as they
        // may write in a window until it closes, and then somebody has to see that.
        let waits = goals.iter().filter(|goal| goal.became == WAITS);
        let waits: Vec<O> = waits.map(|goal| goal.one.clone()).collect();
        for goal in &goals {
            let is_part_of = |waits: &O| goal.one == *waits || computer.is_in(&goal.one, waits);
            if !waits.iter().any(is_part_of) {
                self.let_go_of(goal, lines, computer);
            }
        }
        goals.retain(|goal| goal.is_said);
        goals
    }

    fn let_go_of(&mut self, goal: &Goal<L, O, S>, lines: &[L], computer: &impl Computer<One = O, State = S>) {
        let nobody_took_it = self.take_out(&goal.one, lines);
        // It stays open for a line that was at work in it. When that one is taken back, it closes, too.
        let is_used = goal.became == Became::Stuck(Stays::DidNotWork) && goal.puts == 0;
        if let Some(change) = nobody_took_it.filter(|_| is_used) {
            let is_in_it = |change: &Change<O, S>| computer.is_in(&change.one, &goal.one);
            let mut others = self.lines.iter_mut().filter(|line| !lines.contains(&line.id));
            if let Some(line) = others.find(|line| line.changes.iter().any(is_in_it)) {
                line.changes.insert(0, change);
            }
        }
    }

    /// Each thing that these lines were at, in the order in which they have their turns:
    /// from the last change to the first, and then those that come last.
    fn goals(&mut self, lines: &[L], computer: &mut impl Computer<One = O, State = S>) -> Vec<Goal<L, O, S>> {
        // Each thing once, and how the last of these lines found it.
        let mut found: Vec<(O, Look<S>)> = vec![];
        let ours = self.lines.iter().rev().filter(|line| lines.contains(&line.id));
        for change in ours.flat_map(|line| &line.changes) {
            if found.iter().all(|(one, _)| *one != change.one) {
                found.push((change.one.clone(), change.before.clone()));
            }
        }
        let goals = found.into_iter();
        let goals = goals.map(|(one, found)| self.goal(one, &found, lines, computer));
        let mut goals: Vec<Goal<L, O, S>> = goals.collect();
        self.leave_what_is_used(&mut goals, lines, computer);
        goals.sort_by_key(|goal| (goal.last, Reverse(self.place_of(goal))));
        goals
    }

    /// What closes takes with it all that is in it. So a window stays open with words of
    /// the user in it, or when a line that stays was at work there. And nobody takes
    /// the user away from where they are at work.
    fn leave_what_is_used(
        &self,
        goals: &mut [Goal<L, O, S>],
        lines: &[L],
        computer: &impl Computer<One = O, State = S>,
    ) {
        let theirs = goals.iter().filter(|goal| goal.is_theirs);
        let theirs: Vec<O> = theirs.map(|goal| goal.one.clone()).collect();
        let others = self.lines.iter().filter(|line| !lines.contains(&line.id));
        let others: Vec<&O> = others
            .flat_map(|line| &line.changes)
            .map(|change| &change.one)
            .collect();

        let would_move = |goal: &Goal<L, O, S>| goal.became == WAITS && !goal.is_right();
        for goal in goals.iter_mut().filter(|goal| would_move(goal)) {
            let is_in_it = |one: &O| goal.before == Look::Gone && computer.is_in(one, &goal.one);
            if theirs.iter().any(is_in_it) {
                goal.became = Became::Yours;
                goal.is_theirs = true;
            } else if others.iter().any(|one| is_in_it(one)) {
                goal.became = Became::Stuck(Stays::DidNotWork);
            }
        }
        let is_work = |goal: &Goal<L, O, S>| goal.is_theirs && matches!(goal.what, Thing::Opened | Thing::Field);
        if goals.iter().any(is_work) {
            for goal in goals.iter_mut().filter(|goal| goal.last.is_some() && would_move(goal)) {
                goal.became = Became::Yours;
            }
        }
    }

    /// Where these lines were at it last, in the order of all changes.
    fn place_of(&self, goal: &Goal<L, O, S>) -> Option<(usize, usize)> {
        let at = self.lines.iter().position(|line| goal.lines.last() == Some(&line.id))?;
        let nth = self.lines[at]
            .changes
            .iter()
            .position(|change| change.one == goal.one)?;
        Some((at, nth))
    }
}
