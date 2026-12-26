//! What becomes of a computer until somebody wants something back, as a dice falls, and
//! whose doing that is.

use std::collections::{BTreeMap, BTreeSet};

use crate::taken::Thing;
use crate::testing::{Drawing, GONE, Listens, World};

pub const FIELDS: [&str; 4] = ["to", "subject", "text 1", "text 2"];
pub const WINDOWS: [&str; 2] = ["window 1", "window 2"];
pub const ALL: [&str; 8] = [
    "to", "subject", "text 1", "text 2", "window 1", "window 2", "tab", "app",
];
/// What a story is about. With few things a lot happens to each of them.
const ABOUT: [&[&str]; 3] = [&ALL, &["to"], &["window 1", "text 1", "tab"]];

/// It falls the same way each time.
pub struct Dice(u64);

impl Dice {
    pub fn roll(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % below
    }

    pub fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.roll(of.len())]
    }
}

/// Who made a thing so. What nobody can tell from the doing of the user is theirs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Who {
    /// Also a line that is forgotten.
    Nobody,
    User,
    Line(u8),
}

impl Who {
    fn is_of(self, lines: &[u8]) -> bool {
        matches!(self, Who::Line(line) if lines.contains(&line))
    }
}

pub struct Story {
    pub seed: u64,
    pub dice: Dice,
    pub world: World,
    about: &'static [&'static str],
    /// What really became of each thing, and by whom.
    pub truth: BTreeMap<&'static str, Vec<(Who, String)>>,
    /// Whatever a line was at.
    pub known: BTreeSet<&'static str>,
    /// Whatever has said nothing for a while.
    pub vague: BTreeSet<&'static str>,
    /// Of each line: how often the user had touched the computer when it ended.
    ended: Vec<u32>,
    forgotten: BTreeSet<u8>,
    /// What came late, and how often anything had been looked at before.
    late: Vec<(&'static str, usize)>,
    words: u32,
}

impl Story {
    pub fn new(seed: u64) -> Story {
        let mut dice = Dice(seed);
        let mut some = |name: &'static str, thing: Thing| {
            let is_there = !name.starts_with("window") && !name.starts_with("text");
            let drawing = match is_there {
                true => Drawing::new(name, thing, ""),
                false => Drawing::gone(name, thing),
            };
            // Half of these computers do whatever they are told.
            drawing.that(match seed % 2 {
                0 => Listens::Yes,
                _ => dice.one(&[
                    Listens::Yes,
                    Listens::No,
                    Listens::Asks,
                    Listens::Unseen,
                    Listens::Hushes,
                ]),
            })
        };
        let world = World::new([
            some("to", Thing::Field),
            some("subject", Thing::Field),
            some("window 1", Thing::Opened).moving("tab", "beside 1"),
            some("text 1", Thing::Field).within("window 1"),
            some("window 2", Thing::Opened).moving("tab", "beside 2"),
            some("text 2", Thing::Field).within("window 2"),
            some("tab", Thing::Front).last(0),
            some("app", Thing::Front).last(1).moving("tab", "of the app"),
        ]);
        let truth = ALL.map(|one| (one, vec![(Who::Nobody, world.drawn.says(one).to_owned())]));
        Story {
            seed,
            about: dice.one(&ABOUT),
            dice,
            world,
            truth: truth.into(),
            known: BTreeSet::new(),
            vague: BTreeSet::new(),
            ended: vec![],
            forgotten: BTreeSet::new(),
            late: vec![],
            words: 0,
        }
    }

    pub fn says(&self, one: &str) -> String {
        self.world.drawn.says(one).to_owned()
    }

    /// Such as nobody has written before.
    pub fn new_words(&mut self) -> String {
        self.words += 1;
        format!("words {}", self.words)
    }

    /// It is so now, and that was them.
    pub fn notes(&mut self, who: Who, one: &'static str) {
        let now = self.says(one);
        self.truth.get_mut(one).unwrap().push((who, now));
    }

    /// The lines that are not forgotten.
    pub fn kept(&self) -> Vec<u8> {
        let all = 1..=self.ended.len() as u8;
        all.filter(|line| !self.forgotten.contains(line)).collect()
    }

    /// Whether nobody has touched the computer since that line has ended.
    fn is_untouched_since(&self, line: u8) -> bool {
        let ended = self.ended.get(usize::from(line) - 1);
        ended.is_none_or(|ended| *ended == self.world.drawn.touches)
    }

    pub fn line(&mut self) {
        let line = self.ended.len() as u8 + 1;
        self.world.kept.begins(line, &mut self.world.drawn);
        for _ in 0..=self.dice.roll(3) {
            let one = self.dice.one(self.about);
            if self.says(one) != GONE {
                self.known.insert(one);
                self.world.kept.changes(one, &mut self.world.drawn);
                // Some come to nothing.
                if self.dice.roll(4) > 0 {
                    let words = self.new_words();
                    self.world.drawn.is(one, &words);
                }
                self.notes(Who::Line(line), one);
            } else if WINDOWS.contains(&one) {
                self.opens(line, one);
            }
        }
        self.world.kept.ends(&mut self.world.drawn);
        self.ended.push(self.world.drawn.touches);
    }

    /// Once: a window that they have closed does not come up again.
    fn opens(&mut self, line: u8, window: &'static str) {
        if self.truth[window].len() > 1 {
            return;
        }
        let words = self.new_words();
        self.world.drawn.is(window, &words);
        self.known.insert(window);
        self.world.kept.came_up(&line, window, &mut self.world.drawn);
        let who = match self.is_untouched_since(line) {
            true => Who::Line(line),
            false => Who::User,
        };
        self.notes(who, window);
        let text = window.replace("window", "text");
        let text = FIELDS.into_iter().find(|one| *one == text).unwrap();
        self.world.drawn.is(text, "");
        self.notes(Who::Nobody, text);
    }

    /// A window comes up when its line has ended long ago.
    pub fn opens_late(&mut self) {
        let kept = self.kept();
        if !kept.is_empty() {
            let (line, window) = (self.dice.one(&kept), self.dice.one(&WINDOWS));
            self.opens(line, window);
        }
    }

    /// The last line that was at it is not through yet, as with a list that glides.
    pub fn goes_on(&mut self) {
        let one = self.dice.one(self.about);
        let Some(&(Who::Line(line), _)) = self.truth[one].last() else {
            return;
        };
        if self.says(one) == GONE {
            return;
        }
        let words = self.new_words();
        self.world.drawn.is(one, &words);
        if self.is_untouched_since(line) {
            self.late.push((one, self.world.drawn.looks.len()));
            self.notes(Who::Line(line), one);
        } else {
            self.notes(Who::User, one);
        }
    }

    pub fn settles(&mut self) {
        self.world.kept.settles(&mut self.world.drawn);
    }

    /// The app of one of them says nothing until the next time.
    pub fn hushes(&mut self) {
        let one = self.dice.one(self.about);
        let drawn = &mut self.world.drawn;
        drawn.busy = match drawn.busy {
            Some(_) => None,
            None => Some(one),
        };
        self.vague.extend(drawn.busy);
    }

    /// What came late, and nobody has seen it until now, may be the user's from here on.
    pub fn touches(&mut self) {
        for (one, so_far) in std::mem::take(&mut self.late) {
            if !self.world.drawn.looks[so_far..].contains(&one) {
                self.truth.get_mut(one).unwrap().last_mut().unwrap().0 = Who::User;
            }
        }
        self.world.drawn.touches += 1;
    }

    pub fn user(&mut self) {
        self.touches();
        let one = self.dice.one(self.about);
        let now = self.says(one);
        if now == GONE {
            return;
        }
        if WINDOWS.contains(&one) && self.dice.roll(2) == 0 {
            self.world.drawn.goes(one);
            let text = one.replace("window", "text");
            for gone in ALL.into_iter().filter(|other| *other == one || *other == text) {
                self.notes(Who::User, gone);
            }
            return;
        }
        // By hand it goes back to something from before. Not to what the last line left: nobody could tell that.
        let all = &self.truth[one];
        let last_line = all.iter().rfind(|(who, _)| matches!(who, Who::Line(_)));
        let not_these = [Some(GONE), Some(now.as_str()), last_line.map(|(_, left)| left.as_str())];
        let states = all.iter().map(|(_, state)| state.as_str());
        let from_before = states.filter(|state| !not_these.contains(&Some(state)));
        let from_before: Vec<String> = from_before.map(str::to_owned).collect();
        let state = match from_before.is_empty() || self.dice.roll(3) > 0 {
            true => self.new_words(),
            false => from_before[self.dice.roll(from_before.len())].clone(),
        };
        self.world.drawn.is(one, &state);
        self.notes(Who::User, one);
    }

    /// A line that sends something is forgotten as soon as it is over.
    pub fn sends(&mut self) {
        self.line();
        self.forgets(self.ended.len() as u8);
    }

    pub fn forgets_the_oldest(&mut self) {
        if let Some(oldest) = self.kept().first().copied() {
            self.forgets(oldest);
        }
    }

    fn forgets(&mut self, line: u8) {
        self.forgotten.insert(line);
        self.world.kept.forget(&[line]);
        for (one, all) in &mut self.truth {
            for at in (1..all.len()).rev() {
                if all[at].0 != Who::Line(line) {
                    continue;
                }
                // Where it changed nothing it leaves nothing, unless nobody could see that.
                if all[at].1 == all[at - 1].1 && !self.vague.contains(one) {
                    all.remove(at);
                } else {
                    all[at].0 = Who::Nobody;
                }
            }
        }
    }

    /// The last line at it left it as it was and is forgotten, and at times nobody could see
    /// how it is: that line can count as one that changed it, or not.
    pub fn is_unsure(&self, one: &str) -> bool {
        let last = self.truth[one].last_chunk();
        let has_changed_nothing = last.is_some_and(|[(_, before), (who, now)]| *who == Who::Nobody && before == now);
        has_changed_nothing && self.vague.contains(one)
    }

    /// All who were at it, without those of these lines that left it as it was.
    pub fn at(&self, one: &str, lines: &[u8]) -> Vec<&(Who, String)> {
        let all = &self.truth[one];
        let changed = |at: usize| at == 0 || all[at].1 != all[at - 1].1;
        let counts = (0..all.len()).filter(|at| changed(*at) || !all[*at].0.is_of(lines));
        counts.map(|at| &all[at]).collect()
    }

    /// What is left of it without these lines, and whether one of them came after that.
    pub fn stays(&self, one: &str, lines: &[u8]) -> (&(Who, String), bool) {
        let all = self.at(one, lines);
        let ours = all.iter().rev().take_while(|(who, _)| who.is_of(lines)).count();
        (all[all.len() - 1 - ours], ours > 0)
    }

    /// The same, unless the user was the last: they may have put it back by hand.
    pub fn before(&self, one: &str, lines: &[u8]) -> &str {
        let all = self.at(one, lines).into_iter().rev();
        let all = all.skip_while(|(who, _)| *who == Who::User);
        let mut before = all.skip_while(|(who, _)| who.is_of(lines));
        &before.next().unwrap().1
    }

    /// Whether a line had been at it before the user was. Else nobody can know what in it
    /// is theirs. What was there before a line that is forgotten nobody knows any more.
    pub fn is_seen(&self, one: &str) -> bool {
        let all = self.truth[one].iter().rev().map(|(who, _)| *who);
        let until_them = all.skip_while(|who| *who != Who::User);
        let mut known = until_them.take_while(|who| *who != Who::Nobody);
        known.any(|who| who != Who::User)
    }
}
