//! What one thing goes back to: what was there before these lines, as long as nobody
//! else was at it since.

use crate::computer::{Computer, Look};
use crate::due::{Due, due};
use crate::kept::{Change, Kept, Line};
use crate::taken::{Became, Stays, Taken, Thing};

/// It has not had its turn. Whoever stops it before that leaves it so.
pub(super) const WAITS: Became = Became::Stuck(Stays::Stopped);

/// A thing that these lines were at, and what becomes of it.
pub(super) struct Goal<L, O, S> {
    pub one: O,
    pub what: Thing,
    /// `None`: it goes in its turn.
    pub last: Option<u8>,
    /// Those that changed it, in their order.
    pub lines: Vec<L>,
    /// So it has to be again.
    pub before: Look<S>,
    pub now: Look<S>,
    /// How many things had been put when it was looked at, and how often the user had
    /// touched the computer.
    pub looked: (usize, u32),
    /// How often it was put itself.
    pub puts: u8,
    pub became: Became,
    /// Of a field, once the rest is back: something of these lines is still in it.
    pub stays: Option<Became>,
    /// The user was at it, after one of the lines or between two of them.
    pub is_theirs: bool,
    /// Nobody hears of what these lines did not change, nor of what a line that stays
    /// was at after them.
    pub is_said: bool,
}

/// A line, and what it did to the thing in question.
type At<'a, L, O, S> = (&'a Line<L, O, S>, &'a Change<O, S>);

impl<L, O, S: PartialEq> Goal<L, O, S> {
    pub fn is_right(&self) -> bool {
        self.now.is(&self.before)
    }

    pub fn taken(self) -> Taken<L> {
        let became = match self.became {
            Became::Back => self.stays.unwrap_or(Became::Back),
            became => became,
        };
        Taken {
            lines: self.lines,
            what: self.what,
            became,
        }
    }
}

impl<L: Clone + PartialEq, O: Clone + PartialEq, S: Clone + PartialEq> Kept<L, O, S> {
    /// What becomes of this thing, as far as it alone can say so. `found`: how it was
    /// when the last of these lines came to it.
    pub(super) fn goal(
        &mut self,
        one: O,
        found: &Look<S>,
        lines: &[L],
        computer: &mut impl Computer<One = O, State = S>,
    ) -> Goal<L, O, S> {
        let is_ours = |line: &Line<L, O, S>| lines.contains(&line.id);
        let touches = computer.touches();
        // A line that stays was at it after them. As that one left it, it stays, and nobody has to ask how it is.
        let is_held = self.last_at(&one).is_some_and(|line| !is_ours(line));
        let now = (!is_held).then(|| self.look(&one, computer));
        // Asked once more, as a look takes a moment.
        let has_touched = Some(computer.touches());
        let is_touched = self.last_at(&one).is_some_and(|line| line.touches != has_touched);

        let all = self.lines.iter().filter_map(|line| Some((line, line.change_of(&one)?)));
        let all: Vec<At<L, O, S>> = all.collect();
        let has_changed = |(line, change): &At<L, O, S>| is_ours(line) && !change.has_left(&change.before);
        // The user was at it where one found something else than the one before it had left, and they had touched the
        // computer in between.
        let was_between = all.windows(2).any(|two| {
            let ((line, change), (next, found)) = (two[0], two[1]);
            !change.has_left(&found.before) && line.touches != next.touches
        });

        // Runs of these lines without the user in between. One that stays stands alone, also when it left all as it
        // was: it may need it so.
        let runs = all
            .chunk_by(|(line, change), (next, found)| is_ours(line) && is_ours(next) && change.has_left(&found.before));
        let runs: Vec<&[At<L, O, S>]> = runs.collect();
        // The last run that changed it goes back in one move. If others came after it the user was there before them,
        // and what is there now is theirs, also when it looks the same again.
        let is_idle = |run: &&&[At<L, O, S>]| is_ours(run[0].0) && !run.iter().any(has_changed);
        let idle = runs.iter().rev().take_while(is_idle).count();
        let runs = &runs[..runs.len() - idle];
        let goes = runs.last().copied().filter(|run| is_ours(run[0].0)).unwrap_or_default();
        let before = goes.first().map_or(found, |(_, change)| &change.before);
        let left = goes
            .last()
            .map_or(Some(found), |(_, change)| change.left.as_ref().filter(|_| idle == 0));
        let goes_back = !goes.is_empty() && !left.is_some_and(|left| left.is(before));

        // Each text is built on the one before it: what else these lines wrote is still in it.
        let what = computer.thing(&one);
        let rest = &runs[..runs.len() - usize::from(!goes.is_empty())];
        let is_in_it = what == Thing::Field && rest.iter().any(|run| run.iter().any(has_changed));
        let stays = rest.last().filter(|_| is_in_it).map(|last| match is_ours(last[0].0) {
            // It does not go with the others, as the user wrote in between.
            true => Became::Yours,
            false => Became::Stuck(Stays::DidNotWork),
        });

        let due = now.as_ref().map(|now| due(&Some(before), &left, &Some(now)));
        let looks = [Some(before), left, now.as_ref()];
        let became = match due {
            _ if !goes_back => stays.unwrap_or(Became::Back),
            _ if looks.contains(&Some(&Look::Silent)) => Became::Stuck(Stays::Unseen),
            _ if now == Some(Look::Gone) && *before != Look::Gone => Became::Stuck(Stays::IsGone),
            Some(Due::Theirs) => Became::Yours,
            _ => WAITS,
        };
        // Of silence nobody knows.
        let is_neither = |now: &Look<S>| !now.is(before) && !left.is_some_and(|left| left.is(now));
        let is_theirs = was_between || is_touched && now.as_ref().is_some_and(is_neither);
        let ours = all.iter().filter(|at| has_changed(at));
        Goal {
            what,
            last: computer.comes_last(&one),
            lines: ours.map(|(line, _)| line.id.clone()).collect(),
            before: before.clone(),
            looked: (0, touches),
            puts: 0,
            became,
            stays,
            is_theirs: is_theirs && now != Some(Look::Gone),
            is_said: goes_back || stays.is_some(),
            now: now.unwrap_or(Look::Silent),
            one,
        }
    }

    /// Nothing of what these lines did to it is kept. Whoever was at it next takes over how
    /// they had found it, so that it goes back to the right state one day. The answer is
    /// what nobody took over.
    pub(super) fn take_out(&mut self, one: &O, lines: &[L]) -> Option<Change<O, S>> {
        let mut gone: Option<Change<O, S>> = None;
        for line in &mut self.lines {
            let Some(at) = line.changes.iter().position(|change| change.one == *one) else {
                continue;
            };
            // Unless the user was at it between the two: that one found their state.
            if let Some(gone) = gone.take().filter(|gone| gone.has_left(&line.changes[at].before)) {
                line.changes[at].before = gone.before;
            }
            if lines.contains(&line.id) {
                gone = Some(line.changes.remove(at));
            }
        }
        gone
    }
}
