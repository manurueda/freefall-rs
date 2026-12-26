//! Plays a model that looks things up, by a script for each question.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::pending;
use std::rc::Rc;
use std::time::Duration;

use dardo_protocol::brain::Tokens;
use futures_util::future::LocalBoxFuture;
use tokio::time::sleep;

use crate::lookup::{Back, Lookup, Rules, Use};
use crate::model::ModelError;

/// What it does next on the way to its answer.
#[derive(Debug, Clone)]
pub enum Move {
    /// It asks the rules. On a yes it tells them what came of it, on a no it goes on.
    Wants(Use, Back),
    Waits(Duration),
    /// All that it took until now, not only what is new.
    Uses(Tokens),
    /// The end, with its last words.
    Says(String),
    /// The end, without an answer.
    Fails(ModelError),
}

/// A model that looks things up as its script says. Several questions run at once and in
/// any order, so each has its moves by its words. One whose moves have no end waits until
/// it is dropped, and so does one without any.
#[derive(Default)]
pub struct ScriptedLookup {
    scripts: HashMap<String, Vec<Move>>,
    /// The questions, in the order in which they came.
    pub asked: RefCell<Vec<String>>,
    /// Each use that it asked for, with what it was told.
    pub wanted: RefCell<Vec<(Use, Result<(), String>)>>,
    /// How many questions it works on now. One that was dropped is none of them.
    pub at_work: Cell<usize>,
    pub most_at_once: Cell<usize>,
}

impl ScriptedLookup {
    /// A question that comes again is played again, from its first move.
    pub fn new<'a>(scripts: impl IntoIterator<Item = (&'a str, Vec<Move>)>) -> Rc<ScriptedLookup> {
        let scripts = scripts
            .into_iter()
            .map(|(question, moves)| (question.to_owned(), moves));
        Rc::new(ScriptedLookup {
            scripts: scripts.collect(),
            ..ScriptedLookup::default()
        })
    }

    fn begins(&self, question: &str) -> AtWork<'_> {
        self.asked.borrow_mut().push(question.into());
        self.at_work.set(self.at_work.get() + 1);
        self.most_at_once.set(self.most_at_once.get().max(self.at_work.get()));
        AtWork(&self.at_work)
    }
}

/// A question counts until this is dropped: one that is stopped runs no more code of its
/// own that could say so.
struct AtWork<'a>(&'a Cell<usize>);

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

impl Lookup for ScriptedLookup {
    fn ask<'a>(
        &'a self,
        question: &'a str,
        rules: &'a mut dyn Rules,
        used: &'a Cell<Tokens>,
    ) -> LocalBoxFuture<'a, Result<String, ModelError>> {
        Box::pin(async move {
            let _at_work = self.begins(question);
            for next in self.scripts.get(question).cloned().unwrap_or_default() {
                match next {
                    Move::Wants(wants, back) => {
                        let told = rules.may(&wants);
                        if told.is_ok() {
                            rules.came(&back);
                        }
                        self.wanted.borrow_mut().push((wants, told));
                    }
                    Move::Waits(time) => sleep(time).await,
                    Move::Uses(tokens) => used.set(tokens),
                    Move::Says(answer) => return Ok(answer),
                    Move::Fails(error) => return Err(error),
                }
            }
            pending().await
        })
    }
}

#[cfg(test)]
mod tests {
    use futures_util::future::{FutureExt, join3};
    use tokio::time::{Instant, timeout};

    use super::*;

    const MUSEUM: &str = "When does the museum close?";
    const FERRY: &str = "When does the last ferry leave?";
    const NO_SEARCH: &str = "Read the page of the museum.";

    /// Lets it read and not search, and keeps what came.
    #[derive(Default)]
    struct OnlyPages(Vec<Back>);

    impl Rules for OnlyPages {
        fn may(&mut self, wants: &Use) -> Result<(), String> {
            match wants {
                Use::Search(_) => Err(NO_SEARCH.to_owned()),
                Use::Page(_) => Ok(()),
            }
        }

        fn came(&mut self, back: &Back) {
            self.0.push(back.clone());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_rules_hear_what_came_after_a_yes_and_nothing_after_a_no() {
        let address = "https://museum.example/hours".to_owned();
        let (search, page) = (Use::Search("museum hours".into()), Use::Page(address.clone()));
        let list = Back {
            found: vec![address],
            text: "Hours and prices".into(),
        };
        let hours = Back {
            text: "The museum closes at six.".into(),
            ..Back::default()
        };
        let lookup = ScriptedLookup::new([(
            MUSEUM,
            vec![
                Move::Wants(search.clone(), list),
                Move::Wants(page.clone(), hours.clone()),
                Move::Says("At six.".into()),
            ],
        )]);
        let mut rules = OnlyPages::default();
        let said = lookup.ask(MUSEUM, &mut rules, &Cell::default()).await;
        assert_eq!(said, Ok("At six.".into()), "it went on after the no");
        assert_eq!(rules.0, [hours]);
        assert_eq!(
            *lookup.wanted.borrow(),
            [(search, Err(NO_SEARCH.to_owned())), (page, Ok(()))]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn what_it_took_is_known_before_it_ends() {
        let [first, all] = [(2302, 17), (19_965, 858)].map(|(input, output)| Tokens {
            input,
            output,
            ..Tokens::default()
        });
        let lookup = ScriptedLookup::new([(
            FERRY,
            vec![
                Move::Uses(first),
                Move::Waits(Duration::from_secs(4)),
                Move::Uses(all),
                Move::Fails(ModelError::network("reset")),
            ],
        )]);
        let (start, used, mut rules) = (Instant::now(), Cell::default(), OnlyPages::default());
        let mut asks = lookup.ask(FERRY, &mut rules, &used);
        assert_eq!((&mut asks).now_or_never(), None);
        assert_eq!(used.get(), first);
        assert_eq!(asks.await, Err(ModelError::network("reset")));
        assert_eq!((used.get(), start.elapsed()), (all, Duration::from_secs(4)));
    }

    #[tokio::test(start_paused = true)]
    async fn one_without_an_end_waits_until_it_is_dropped_and_is_not_at_work_then() {
        let lookup = ScriptedLookup::new([(MUSEUM, vec![Move::Waits(Duration::from_secs(1))])]);
        // For the ferry there is no script at all.
        for question in [MUSEUM, FERRY] {
            let (used, mut rules) = (Cell::default(), OnlyPages::default());
            let mut asks = lookup.ask(question, &mut rules, &used);
            assert_eq!(lookup.at_work.get(), 0, "nobody waits for it yet: {question}");
            let waits = timeout(Duration::from_secs(3600), &mut asks).await;
            assert!(waits.is_err(), "{question}");
            assert_eq!(lookup.at_work.get(), 1, "{question}");
            drop(asks);
            assert_eq!(lookup.at_work.get(), 0, "{question}");
        }
        assert_eq!(*lookup.asked.borrow(), [MUSEUM, FERRY]);
        assert_eq!(lookup.most_at_once.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn two_are_at_work_at_once_each_with_its_own_script() {
        let after = |seconds, answer: &str| vec![Move::Waits(Duration::from_secs(seconds)), Move::Says(answer.into())];
        let lookup = ScriptedLookup::new([(FERRY, after(1, "At nine.")), (MUSEUM, after(3, "At six."))]);
        let (used, mut one, mut other) = (Cell::default(), OnlyPages::default(), OnlyPages::default());
        let left = async {
            sleep(Duration::from_secs(2)).await;
            lookup.at_work.get()
        };
        let all = join3(
            lookup.ask(MUSEUM, &mut one, &used),
            lookup.ask(FERRY, &mut other, &used),
            left,
        );
        assert_eq!(all.await, (Ok("At six.".into()), Ok("At nine.".into()), 1));
        assert_eq!((lookup.at_work.get(), lookup.most_at_once.get()), (0, 2));
        // One after the other is not at once.
        assert_eq!(lookup.ask(FERRY, &mut one, &used).await, Ok("At nine.".into()));
        assert_eq!((lookup.at_work.get(), lookup.most_at_once.get()), (0, 2));
        assert_eq!(*lookup.asked.borrow(), [MUSEUM, FERRY, FERRY]);
    }
}
