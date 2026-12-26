//! A computer that is only drawn: things by their names, each with its state in
//! words. And some lines at work on it.

use crate::computer::{Computer, Look};
use crate::kept::Kept;
use crate::taken::{Became, Stays, Thing};

/// Said of what is not there.
pub const GONE: &str = "(gone)";

/// What it does when a thing is to be as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listens {
    Yes,
    /// It says yes, and nothing happens.
    No,
    /// Its app asks something first.
    Asks,
    /// It does it, and nobody can see that, as with music.
    Unseen,
    /// It does it, and says nothing after that.
    Hushes,
}

pub struct Drawing {
    name: &'static str,
    thing: Thing,
    /// `None`: it is not there.
    state: Option<String>,
    listens: Listens,
    around: Option<&'static str>,
    last: Option<u8>,
    /// What another one becomes when this one is put.
    moves: Option<(&'static str, &'static str)>,
}

impl Drawing {
    pub fn new(name: &'static str, thing: Thing, state: &str) -> Drawing {
        Drawing {
            name,
            thing,
            state: Some(state.into()),
            listens: Listens::Yes,
            around: None,
            last: None,
            moves: None,
        }
    }

    /// It is not there yet.
    pub fn gone(name: &'static str, thing: Thing) -> Drawing {
        Drawing {
            state: None,
            ..Drawing::new(name, thing, "")
        }
    }

    pub fn within(self, around: &'static str) -> Drawing {
        Drawing {
            around: Some(around),
            ..self
        }
    }

    pub fn last(self, nth: u8) -> Drawing {
        Drawing {
            last: Some(nth),
            ..self
        }
    }

    pub fn that(self, listens: Listens) -> Drawing {
        Drawing { listens, ..self }
    }

    pub fn moving(self, other: &'static str, state: &'static str) -> Drawing {
        Drawing {
            moves: Some((other, state)),
            ..self
        }
    }
}

pub struct Drawn {
    things: Vec<Drawing>,
    pub touches: u32,
    /// This one says nothing just now.
    pub busy: Option<&'static str>,
    /// So many are put, and then somebody stops it.
    pub stops_after: usize,
    /// Just before the next look at this one, the user makes it so.
    pub hurries: Option<(&'static str, String)>,
    /// Once so many are put, the user makes this one be so, if it is still there.
    pub meanwhile: Option<(usize, &'static str, String)>,
    /// Whatever was put, and how.
    pub done: Vec<String>,
    /// Whatever was looked at and has said how it is.
    pub looks: Vec<&'static str>,
}

impl Drawn {
    fn of(&self, one: &str) -> &Drawing {
        self.things.iter().find(|thing| thing.name == one).expect(one)
    }

    /// How it is, also when it does not say so itself.
    pub fn says(&self, one: &str) -> &str {
        self.of(one).state.as_deref().unwrap_or(GONE)
    }

    /// It becomes so by itself, or by a line.
    pub fn is(&mut self, one: &str, state: &str) {
        let it = self.things.iter_mut().find(|thing| thing.name == one);
        it.expect(one).state = Some(state.into());
    }

    /// The user makes it so.
    pub fn user(&mut self, one: &str, state: &str) {
        self.touches += 1;
        self.is(one, state);
    }

    /// It is no longer there, and with it goes what is in it.
    pub fn goes(&mut self, one: &str) {
        let all = self.things.iter();
        let gone = all.filter(|thing| thing.name == one || self.is_within(thing, one));
        let gone: Vec<&str> = gone.map(|thing| thing.name).collect();
        for thing in self.things.iter_mut().filter(|thing| gone.contains(&thing.name)) {
            thing.state = None;
        }
    }

    fn is_within(&self, thing: &Drawing, other: &str) -> bool {
        let around = thing.around.map(|around| self.of(around));
        around.is_some_and(|around| around.name == other || self.is_within(around, other))
    }
}

impl Computer for Drawn {
    type One = &'static str;
    type State = String;

    fn thing(&self, one: &&'static str) -> Thing {
        self.of(one).thing
    }

    fn is_in(&self, one: &&'static str, other: &&'static str) -> bool {
        self.is_within(self.of(one), other)
    }

    fn comes_last(&self, one: &&'static str) -> Option<u8> {
        self.of(one).last
    }

    fn look(&mut self, one: &&'static str) -> Look<String> {
        if let Some((_, state)) = self.hurries.take_if(|(other, _)| *other == *one) {
            self.user(one, &state);
        }
        if self.busy == Some(*one) {
            return Look::Silent;
        }
        self.looks.push(one);
        match &self.of(one).state {
            Some(state) => Look::Is(state.clone()),
            None => Look::Gone,
        }
    }

    fn put(&mut self, one: &&'static str, before: &Look<String>) -> Result<(), Stays> {
        self.done.push(match before {
            Look::Is(state) => format!("{one}: {state}"),
            Look::Gone => format!("{one} closes"),
            Look::Silent => panic!("nobody knows how {one} was"),
        });
        let Drawing { listens, moves, .. } = *self.of(one);
        if !matches!(listens, Listens::No | Listens::Asks) {
            match before {
                Look::Is(state) => self.is(one, state),
                _ => self.goes(one),
            }
            if let Some((other, state)) = moves {
                self.is(other, state);
            }
        }
        let there = self.things.iter().filter(|thing| thing.state.is_some());
        let there: Vec<&str> = there.map(|thing| thing.name).collect();
        let (so_far, meanwhile) = (self.done.len(), &mut self.meanwhile);
        if let Some((_, other, state)) = meanwhile.take_if(|(puts, one, _)| *puts == so_far && there.contains(one)) {
            self.user(other, &state);
        }
        match listens {
            Listens::Asks => Err(Stays::AppAsks),
            Listens::Unseen => Err(Stays::Unseen),
            Listens::Hushes => {
                self.busy = Some(one);
                Ok(())
            }
            Listens::Yes | Listens::No => Ok(()),
        }
    }

    fn touches(&self) -> u32 {
        self.touches
    }

    fn goes_on(&self) -> bool {
        self.done.len() < self.stops_after
    }
}

pub struct World {
    pub kept: Kept<u8, &'static str, String>,
    pub drawn: Drawn,
}

impl World {
    pub fn new(things: impl IntoIterator<Item = Drawing>) -> World {
        World {
            kept: Kept::default(),
            drawn: Drawn {
                things: things.into_iter().collect(),
                touches: 0,
                busy: None,
                stops_after: usize::MAX,
                hurries: None,
                meanwhile: None,
                done: vec![],
                looks: vec![],
            },
        }
    }

    /// One that is being written, a window that is not there yet, and where the user is.
    pub fn of_a_mail() -> World {
        World::new([
            Drawing::new("to", Thing::Field, ""),
            Drawing::new("subject", Thing::Field, ""),
            Drawing::gone("window", Thing::Opened),
            Drawing::gone("text", Thing::Field).within("window"),
            Drawing::new("tab", Thing::Front, "inbox").last(0),
            Drawing::new("app", Thing::Front, "notes").last(1),
        ])
    }

    /// The same, once a first line has opened that window and a second one has written in it.
    pub fn with_a_window(words: &str) -> World {
        let mut world = World::of_a_mail();
        world.line(1, &[("app", "mail"), ("window", "new")]);
        world.drawn.is("text", "");
        world.line(2, &[("text", words)]);
        world
    }

    /// A line from its beginning to its end, which makes each of these be so.
    pub fn line(&mut self, line: u8, does: &[(&'static str, &str)]) {
        self.kept.begins(line, &mut self.drawn);
        for (one, state) in does {
            self.does(line, one, state);
        }
        self.kept.ends(&mut self.drawn);
    }

    /// What was not there comes up.
    pub fn does(&mut self, line: u8, one: &'static str, state: &str) {
        if self.drawn.says(one) == GONE {
            self.drawn.is(one, state);
            self.kept.came_up(&line, one, &mut self.drawn);
        } else {
            self.kept.changes(one, &mut self.drawn);
            self.drawn.is(one, state);
        }
    }

    /// Such as `Field Back [1, 2]` or `Front Stopped [3]`: what became of what, and the
    /// lines that had changed it.
    pub fn take_back(&mut self, lines: &[u8]) -> Vec<String> {
        let taken = self.kept.take_back(lines, &mut self.drawn);
        let words = taken.iter().map(|it| match it.became {
            Became::Stuck(why) => format!("{:?} {why:?} {:?}", it.what, it.lines),
            became => format!("{:?} {became:?} {:?}", it.what, it.lines),
        });
        words.collect()
    }
}
