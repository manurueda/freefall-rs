//! The real list with its rules, and whoever talks to it: the user, and the Director that writes down what follows.

use std::cell::{Cell, RefCell};

use dardo_gate::early::{Early, Way};
use dardo_kernel::Sentence;
use dardo_kernel::job::wait_until;
use dardo_lines::LineId;
use dardo_list::testing::asks;
use dardo_list::{Did, Ended, Given, Hand, Helpers, Id, Line, List, Step, Turn, Work};
use futures_util::future::LocalBoxFuture;
use tokio::sync::Notify;
use tokio::time::Instant;

/// The Director writes that this may begin.
pub fn now(id: Id, step: &str) -> Line {
    Line::Now(id, Step::Do(step.into()))
}

/// That it waits until they have finished.
pub fn at_the_end(id: Id, step: &str) -> Line {
    Line::Ready(id, Step::Do(step.into()))
}

/// That it is this now.
pub fn change(id: Id, step: &str) -> Line {
    Line::Change(id, Step::Do(step.into()))
}

/// It is done, with these words for them.
pub fn done(id: Id, words: &str) -> (Id, Ended) {
    (id, Ended::Done(words.into()))
}

pub struct Keeper {
    list: RefCell<List>,
    changed: Notify,
    ended: RefCell<Vec<(Id, Ended)>>,
    sentences: Cell<u64>,
    lines: Cell<LineId>,
}

impl Keeper {
    /// There is neither a writer nor a scout.
    pub fn new() -> Keeper {
        Keeper {
            list: RefCell::new(List::new(Helpers::default())),
            changed: Notify::new(),
            ended: RefCell::default(),
            sentences: Cell::default(),
            lines: Cell::default(),
        }
    }

    /// They say one more sentence.
    pub fn hears(&self, words: &str) {
        let number = self.sentences.get() + 1;
        self.sentences.set(number);
        self.changes(|list| {
            list.hears(Sentence {
                number,
                words: words.into(),
                goes_on: None,
                replaces: vec![],
                began: Instant::now(),
                ended: Instant::now(),
                may_change: true,
            });
            // Of one alone nobody asks the Director before more comes.
            list.stands(number);
        });
    }

    /// The same, and the Director writes these lines. All of them may begin, and only what plays something leads nowhere.
    pub fn says(&self, words: &str, lines: impl IntoIterator<Item = Line>) {
        self.hears(words);
        self.changes(|list| {
            // Something has come of the question on trial, or the lines would be about that one.
            let all: Vec<Id> = list.entries().iter().map(|entry| entry.id).collect();
            all.into_iter().for_each(|id| list.came_of(id));
            asks(list).expect("there is something to ask it");
            for line in lines {
                list.tells(line, |_, step| match step.starts_with("play ") {
                    true => Early::Yes(Way::Plays),
                    false => Early::Yes(Way::Opens),
                });
            }
            list.answered();
        });
    }

    pub fn finishes(&self) {
        self.changes(List::finishes);
    }

    pub fn changes<T>(&self, change: impl FnOnce(&mut List) -> T) -> T {
        let done = change(&mut self.list.borrow_mut());
        self.changed.notify_waiters();
        done
    }

    pub fn states(&self) -> Vec<&'static str> {
        let list = self.list.borrow();
        list.entries().iter().map(|entry| entry.state.name()).collect()
    }

    /// How entries ended since somebody asked last, as the hand said it.
    pub fn ended(&self) -> Vec<(Id, Ended)> {
        self.ended.take()
    }

    /// One more line ran for that entry.
    pub fn ran(&self, id: Id) {
        let line = self.lines.get() + 1;
        self.lines.set(line);
        self.did(id, Did { line, on: None });
    }
}

impl Work for Keeper {
    fn next(&self, hand: Hand) -> LocalBoxFuture<'_, Vec<Given>> {
        Box::pin(wait_until(&self.changed, move || {
            let (given, _) = self.list.borrow_mut().next(hand, Instant::now());
            (!given.is_empty()).then_some(given)
        }))
    }

    fn news(&self, id: Id) -> LocalBoxFuture<'_, Turn> {
        Box::pin(wait_until(&self.changed, move || self.list.borrow_mut().turn(id)))
    }

    fn did(&self, id: Id, did: Did) {
        self.changes(|list| list.did(id, did.line));
    }

    fn ends(&self, id: Id, how: Ended) {
        self.ended.borrow_mut().push((id, how.clone()));
        self.changes(|list| list.ends(id, how));
    }

    fn has_finished(&self, id: Id) -> bool {
        self.list.borrow().has_finished(id)
    }

    fn order(&self, id: Id) -> u32 {
        self.list.borrow().get(id).map_or(0, |entry| entry.order)
    }
}
