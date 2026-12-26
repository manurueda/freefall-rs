//! What was there before each line, for as long as somebody may want it back. It is
//! in memory only.

use crate::computer::{Computer, Look};

/// Of the lines `L`: the things `O` that they changed, and how each was, `S`.
pub struct Kept<L, O, S> {
    /// In the order in which they began. Each until it is forgotten, also when it was
    /// taken back: a page that it opened may only come up after that.
    pub(crate) lines: Vec<Line<L, O, S>>,
}

pub(crate) struct Line<L, O, S> {
    pub id: L,
    /// [`Computer::touches`] when it ended. `None`: it is under way.
    pub touches: Option<u32>,
    /// One for each thing. What came up late is among them, too: whatever a later line
    /// did to it came after that.
    pub changes: Vec<Change<O, S>>,
}

pub(crate) struct Change<O, S> {
    pub one: O,
    pub before: Look<S>,
    /// As it was seen last while it was surely the line's doing. `None`: nobody has
    /// looked yet, or the user was quicker, and what is there may be theirs.
    pub left: Option<Look<S>>,
}

impl<L, O: PartialEq, S> Line<L, O, S> {
    pub fn change_of(&self, one: &O) -> Option<&Change<O, S>> {
        self.changes.iter().find(|change| change.one == *one)
    }
}

impl<O, S: PartialEq> Change<O, S> {
    pub fn has_left(&self, look: &Look<S>) -> bool {
        self.left.as_ref().is_some_and(|left| left.is(look))
    }
}

impl<L, O, S> Default for Kept<L, O, S> {
    fn default() -> Kept<L, O, S> {
        Kept { lines: vec![] }
    }
}

impl<L: Clone + PartialEq, O: Clone + PartialEq, S: Clone + PartialEq> Kept<L, O, S> {
    /// Another line begins.
    pub fn begins(&mut self, line: L, computer: &mut impl Computer<One = O, State = S>) {
        // What the one before it did may only be there by now.
        self.ends(computer);
        self.lines.push(Line {
            id: line,
            touches: None,
            changes: vec![],
        });
    }

    /// The line under way is about to change this one. Whether somebody can say how it
    /// is now: if not, nobody can put it back.
    pub fn changes(&mut self, one: O, computer: &mut impl Computer<One = O, State = S>) -> bool {
        let Some(line) = self.under_way() else {
            return false;
        };
        if let Some(known) = line.change_of(&one) {
            return known.before != Look::Silent;
        }
        let before = self.look(&one, computer);
        let is_told = before != Look::Silent;
        if let Some(line) = self.under_way() {
            line.changes.push(Change {
                one,
                before,
                left: None,
            });
        }
        is_told
    }

    /// This was not there before that line, and is now: a window, a tab.
    pub fn came_up(&mut self, line: &L, one: O, computer: &mut impl Computer<One = O, State = S>) {
        let Some(at) = self.lines.iter().position(|known| known.id == *line) else {
            return;
        };
        if self.lines[at].change_of(&one).is_some() {
            return;
        }
        // A later line can have been at it before anybody knew where it came from.
        let is_untouched = self.lines[at].touches == Some(computer.touches());
        let later = self.lines[at + 1..].iter().find_map(|line| line.change_of(&one));
        let left = later.filter(|_| is_untouched).map(|later| later.before.clone());
        self.lines[at].changes.push(Change {
            one,
            before: Look::Gone,
            left,
        });
        self.looks_again(at, computer);
    }

    /// The line under way is over, whatever came of it.
    pub fn ends(&mut self, computer: &mut impl Computer<One = O, State = S>) {
        // Asked before the looks: what the user does meanwhile is theirs.
        let touches = computer.touches();
        if let Some(line) = self.under_way() {
            line.touches = Some(touches);
        }
        self.settles(computer);
    }

    /// Nobody asks for anything just now. What the last line did may still be on its
    /// way: it is looked at once more.
    pub fn settles(&mut self, computer: &mut impl Computer<One = O, State = S>) {
        if let Some(last) = self.lines.len().checked_sub(1) {
            self.looks_again(last, computer);
        }
    }

    /// Nobody wants these back any more. What they changed stays, so no line before them
    /// can bring back what was there, either.
    pub fn forget(&mut self, lines: &[L]) {
        let mut stays: Vec<O> = vec![];
        for line in self.lines.iter_mut().rev() {
            line.changes.retain(|change| !stays.contains(&change.one));
            if lines.contains(&line.id) {
                let changed = line.changes.iter().filter(|change| !change.has_left(&change.before));
                stays.extend(changed.map(|change| change.one.clone()));
            }
        }
        self.lines.retain(|line| !lines.contains(&line.id));
    }

    /// The last line that was at it, whether it changed it or not.
    pub(crate) fn last_at(&self, one: &O) -> Option<&Line<L, O, S>> {
        self.lines.iter().rev().find(|line| line.change_of(one).is_some())
    }

    /// How it is now. As long as the user has not touched the computer since the last
    /// line that was at it, that one has left it so, however late it shows.
    pub(crate) fn look(&mut self, one: &O, computer: &mut impl Computer<One = O, State = S>) -> Look<S> {
        let look = computer.look(one);
        // Asked after the look: what the user does meanwhile is theirs.
        let touches = Some(computer.touches());
        let last = self.lines.iter_mut().rev().find_map(|line| {
            let ended = line.touches;
            let change = line.changes.iter_mut().find(|change| change.one == *one)?;
            Some((ended, change))
        });
        // An app that is busy just now takes back nothing of what it said before.
        if let Some((ended, change)) = last
            && ended == touches
            && (look != Look::Silent || change.left.is_none())
        {
            change.left = Some(look.clone());
        }
        look
    }

    pub(crate) fn under_way(&mut self) -> Option<&mut Line<L, O, S>> {
        self.lines.last_mut().filter(|line| line.touches.is_none())
    }

    /// At each thing of that line. Not once the user has touched the computer: then no
    /// look says any more what the line did, and each is a question to an app.
    fn looks_again(&mut self, at: usize, computer: &mut impl Computer<One = O, State = S>) {
        let ones: Vec<O> = self.lines[at].changes.iter().map(|change| change.one.clone()).collect();
        for one in ones {
            let touches = Some(computer.touches());
            if self.last_at(&one).is_some_and(|line| line.touches == touches) {
                self.look(&one, computer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::World;

    /// Since the last time.
    fn looks(world: &mut World) -> Vec<&'static str> {
        std::mem::take(&mut world.drawn.looks)
    }

    #[test]
    fn a_thing_is_looked_at_only_when_that_says_something() {
        let mut world = World::of_a_mail();
        world.kept.begins(1, &mut world.drawn);
        assert!(world.kept.changes("to", &mut world.drawn));
        assert_eq!(looks(&mut world), ["to"]);
        world.drawn.is("to", "Ana");
        assert!(world.kept.changes("to", &mut world.drawn));
        assert!(looks(&mut world).is_empty(), "the first look stays");
        world.kept.ends(&mut world.drawn);
        assert_eq!(looks(&mut world), ["to"]);
        world.kept.settles(&mut world.drawn);
        assert_eq!(looks(&mut world), ["to"]);
        world.kept.begins(2, &mut world.drawn);
        assert_eq!(looks(&mut world), ["to"], "of the line that ended last");
        world.kept.changes("subject", &mut world.drawn);
        assert_eq!(looks(&mut world), ["subject"]);
        world.drawn.is("window", "trains");
        world.kept.came_up(&1, "window", &mut world.drawn);
        assert_eq!(looks(&mut world), ["to", "window"], "all of its line");
        world.kept.came_up(&1, "window", &mut world.drawn);
        world.kept.came_up(&2, "subject", &mut world.drawn);
        assert!(looks(&mut world).is_empty(), "their lines know them");
        world.kept.ends(&mut world.drawn);
        assert_eq!(looks(&mut world), ["subject"]);
        world.drawn.touches += 1;
        world.kept.settles(&mut world.drawn);
        world.kept.begins(3, &mut world.drawn);
        assert!(looks(&mut world).is_empty(), "it may be the user's by now");
    }

    #[test]
    fn whoever_does_not_say_how_a_thing_is_cannot_put_it_back() {
        let mut world = World::of_a_mail();
        assert!(!world.kept.changes("to", &mut world.drawn), "no line is under way");
        world.drawn.busy = Some("to");
        world.kept.begins(1, &mut world.drawn);
        assert!(!world.kept.changes("to", &mut world.drawn));
        world.drawn.busy = None;
        assert!(!world.kept.changes("to", &mut world.drawn), "nor afterwards");
    }

    #[test]
    fn an_app_that_is_busy_takes_back_nothing_of_what_it_said() {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        world.drawn.busy = Some("to");
        world.kept.settles(&mut world.drawn);
        world.drawn.busy = None;
        world.drawn.touches += 1;
        assert_eq!(world.take_back(&[1]), ["Field Back [1]"]);
    }

    #[test]
    fn a_line_is_over_when_the_next_one_begins() {
        let mut world = World::of_a_mail();
        world.kept.begins(1, &mut world.drawn);
        world.kept.changes("to", &mut world.drawn);
        world.drawn.is("to", "Ana");
        world.kept.begins(2, &mut world.drawn);
        world.drawn.user("to", "Ana, Bea");
        assert_eq!(world.take_back(&[1]), ["Field Yours [1]"]);
    }

    /// Each look takes a moment, and that is long enough for a letter.
    #[test]
    fn what_the_user_writes_just_before_a_look_is_theirs() {
        // When the line ends, and when somebody looks for what came late.
        for is_late in [false, true] {
            let mut world = World::of_a_mail();
            world.kept.begins(1, &mut world.drawn);
            world.kept.changes("to", &mut world.drawn);
            world.drawn.is("to", "Ana");
            if is_late {
                world.kept.ends(&mut world.drawn);
            }
            world.drawn.hurries = Some(("to", "Ana, Bea".into()));
            world.kept.ends(&mut world.drawn);
            assert_eq!(world.drawn.says("to"), "Ana, Bea");
            assert_eq!(world.take_back(&[1]), ["Field Yours [1]"], "{is_late}");
            assert!(world.drawn.done.is_empty());
        }
    }

    /// They were quicker than the page.
    #[test]
    fn what_comes_up_after_its_line_was_taken_back_can_be_closed() {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        assert_eq!(world.take_back(&[1]), ["Field Back [1]"]);
        world.drawn.is("window", "trains");
        world.kept.came_up(&1, "window", &mut world.drawn);
        assert_eq!(world.take_back(&[1]), ["Opened Back [1]"]);
        assert_eq!(world.drawn.done, ["to: ", "window closes"]);
    }

    #[test]
    fn a_line_that_is_forgotten_leaves_nothing() {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        world.line(2, &[]);
        world.kept.forget(&[1, 2]);
        world.drawn.is("window", "trains");
        world.kept.came_up(&1, "window", &mut world.drawn);
        assert!(world.kept.lines.is_empty());
        assert!(world.take_back(&[1, 2]).is_empty());
        assert_eq!(world.drawn.says("to"), "Ana");
    }

    /// Such as one that has sent something: its field is empty now, and stays so. The
    /// app was in front before it, too.
    #[test]
    fn what_a_forgotten_line_has_changed_stays() {
        let mut world = World::of_a_mail();
        world.drawn.is("to", "Bea");
        world.line(1, &[("app", "mail"), ("to", "Bea, Ana")]);
        world.line(2, &[("app", "mail"), ("to", "")]);
        world.kept.forget(&[2]);
        assert_eq!(world.take_back(&[1]), ["Front Back [1]"]);
        assert_eq!(world.drawn.done, ["app: notes"]);
    }

    /// It goes back at once, and then it is forgotten.
    #[test]
    fn a_line_that_is_refused_before_it_does_anything_holds_nothing() {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        world.kept.begins(2, &mut world.drawn);
        world.kept.changes("to", &mut world.drawn);
        assert!(world.take_back(&[2]).is_empty());
        world.kept.forget(&[2]);
        assert_eq!(world.take_back(&[1]), ["Field Back [1]"]);
    }
}
