//! Which scouts are out, for which question, and for how long.
//!
//! One job has all of them. It goes by what is wanted now, and waits until that changes,
//! until one is back, or until the time of one is up that nobody wants any more. So
//! whoever leaves a place is gone before the next one takes it.

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::future::{pending, poll_fn};
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use dardo_kernel::job::unless;
use dardo_kernel::noted::{Answer, Noted, Notes, Who};
use dardo_kernel::{Job, Tokens};
use dardo_list::{Finding, Quest, Scouts};
use futures_util::future::LocalBoxFuture;
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};

/// So many are out at the same time, at most.
const MOST: u8 = 4;
/// So long one stays out that nobody wants any more: with their next words they may want
/// the same again.
const GRACE: Duration = Duration::from_secs(1);
/// So long an answer stays that nobody wants any more: whoever changes their mind twice
/// has it at once.
const KEPT: Duration = Duration::from_secs(5 * 60);

/// Whoever looks one thing up.
pub trait Looks {
    /// What is known without asking anybody. It takes no place, and nobody counts it.
    fn at_once(&self, quest: &Quest) -> Option<Finding>;

    /// Everything else. Dropping the future stops the work, and nothing of it stays. The
    /// error: why it failed. `used` is what it took until now.
    fn look<'a>(&'a self, quest: &'a Quest, used: &'a Cell<Tokens>) -> LocalBoxFuture<'a, Result<Finding, String>>;
}

/// Sends somebody for what is wanted and stops them when it no longer is, by itself.
/// Dropping it stops all of them.
pub struct Pool {
    camp: Rc<Camp>,
    /// Whoever is out is in it, and goes with it.
    _work: Job<Infallible>,
}

impl Pool {
    /// Only inside a `LocalSet`, like each [`Job`].
    pub fn new(looks: Rc<dyn Looks>, notes: Rc<dyn Notes>) -> Pool {
        let camp = Rc::new(Camp {
            looks,
            notes,
            wanted: RefCell::default(),
            known: RefCell::default(),
            stops: Cell::default(),
            asked: Notify::new(),
            news: Notify::new(),
        });
        Pool {
            _work: Job::spawn(camp.clone().work()),
            camp,
        }
    }
}

impl Scouts for Pool {
    fn wants(&self, all: &[Quest]) {
        self.camp.wants(all);
    }

    fn found(&self, quest: &Quest) -> Option<Finding> {
        self.camp.found(quest)
    }

    /// Not for what was known before: that is there as soon as `wants` returns.
    fn changed(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(self.camp.news.notified())
    }
}

/// Where they go out from and come back to.
struct Camp {
    looks: Rc<dyn Looks>,
    notes: Rc<dyn Notes>,
    /// All that somebody wants to know now: each once, in the order in which they go out.
    wanted: RefCell<Vec<Quest>>,
    known: RefCell<Vec<Known>>,
    /// Nobody wanted anything, if only for a moment: whoever was out by then stops,
    /// whatever is wanted now.
    stops: Cell<bool>,
    /// Something else is wanted.
    asked: Notify,
    /// Somebody is back. When nobody listens, whoever does next hears of it.
    news: Notify,
}

/// What came of a question.
struct Known {
    quest: Quest,
    finding: Finding,
    stay: Stay,
}

/// One that is out.
struct Scout {
    number: u8,
    quest: Quest,
    stay: Stay,
    work: LocalBoxFuture<'static, Result<Finding, String>>,
    used: Rc<Cell<Tokens>>,
    /// It is in vain until it is back.
    how: Answer,
    notes: Rc<dyn Notes>,
}

/// So it is told once, however it ends.
impl Drop for Scout {
    fn drop(&mut self) {
        self.notes.note(Noted::Answered {
            who: Who::Scout(self.number),
            how: self.how,
            tokens: Some(self.used.get()),
        });
    }
}

/// How long something stays once nobody wants it.
#[derive(Clone, Copy)]
struct Stay {
    lasts: Duration,
    /// Since when nobody does. `None`: somebody does.
    unwanted: Option<Instant>,
}

impl Stay {
    fn until(self) -> Option<Instant> {
        self.unwanted.map(|since| since + self.lasts)
    }

    fn is_over(self, now: Instant) -> bool {
        self.until().is_some_and(|until| until <= now)
    }

    /// Whether it stays, now that somebody wants it or nobody does. What was over by then
    /// does not come back.
    fn goes_on(&mut self, is_wanted: bool, now: Instant) -> bool {
        let was_over = self.is_over(now);
        self.unwanted = (!is_wanted).then(|| self.unwanted.unwrap_or(now));
        !was_over && !self.is_over(now)
    }
}

impl Camp {
    fn wants(&self, all: &[Quest]) {
        let mut wanted: Vec<Quest> = vec![];
        for quest in all {
            if !wanted.contains(quest) {
                wanted.push(quest.clone());
            }
        }
        let now = Instant::now();
        self.known
            .borrow_mut()
            .retain_mut(|known| known.stay.goes_on(wanted.contains(&known.quest), now));
        let is_new = |quest: &&Quest| !self.wanted.borrow().contains(quest) && self.found(quest).is_none();
        let at_once = |quest: &Quest| {
            Some(Known {
                finding: self.looks.at_once(quest)?,
                quest: quest.clone(),
                // It costs nothing to know it anew, and it may be something else by then.
                stay: Stay {
                    lasts: Duration::ZERO,
                    unwanted: None,
                },
            })
        };
        let known: Vec<Known> = wanted.iter().filter(is_new).filter_map(at_once).collect();
        self.known.borrow_mut().extend(known);
        if wanted.is_empty() {
            self.stops.set(true);
        }
        self.wanted.replace(wanted);
        self.asked.notify_one();
    }

    fn found(&self, quest: &Quest) -> Option<Finding> {
        let (all, now) = (self.known.borrow(), Instant::now());
        let known = all
            .iter()
            .find(|known| known.quest == *quest && !known.stay.is_over(now))?;
        Some(known.finding.clone())
    }

    /// Goes on for as long as the pool is there.
    async fn work(self: Rc<Self>) -> Infallible {
        let mut out = vec![];
        loop {
            self.stops_and_sends(&mut out);
            let until = out.iter().filter_map(|scout: &Scout| scout.stay.until()).min();
            let time_is_up = async {
                match until {
                    Some(until) => sleep_until(until).await,
                    None => pending().await,
                }
            };
            let changes = unless(self.asked.notified(), time_is_up);
            if let Ok((scout, came)) = unless(changes, first_back(&mut out)).await {
                self.takes(scout, came);
            }
        }
    }

    /// Stops whoever is out in vain, and sends whoever there is a place for.
    fn stops_and_sends(&self, out: &mut Vec<Scout>) {
        if self.stops.take() {
            out.clear();
        }
        let now = Instant::now();
        out.retain_mut(|scout| {
            let is_wanted = self.wanted.borrow().contains(&scout.quest);
            scout.stay.goes_on(is_wanted, now)
        });
        while let Some(quest) = self.next_quest(out)
            && let Some(number) = next_number(out)
        {
            out.push(self.send(number, quest));
        }
    }

    /// The first that somebody still has to go out for.
    fn next_quest(&self, out: &[Scout]) -> Option<Quest> {
        let is_open = |quest: &&Quest| self.found(quest).is_none() && out.iter().all(|scout| scout.quest != **quest);
        self.wanted.borrow().iter().find(is_open).cloned()
    }

    fn send(&self, number: u8, quest: Quest) -> Scout {
        self.notes.note(Noted::Asked {
            who: Who::Scout(number),
            sentences: 0,
        });
        let used = Rc::<Cell<Tokens>>::default();
        let work = {
            let (looks, quest, used) = (self.looks.clone(), quest.clone(), used.clone());
            async move { looks.look(&quest, &used).await }
        };
        Scout {
            number,
            quest,
            stay: Stay {
                lasts: GRACE,
                unwanted: None,
            },
            work: Box::pin(work),
            used,
            how: Answer::ThrownAway,
            notes: self.notes.clone(),
        }
    }

    /// One is back.
    fn takes(&self, mut scout: Scout, came: Result<Finding, String>) {
        let (how, lasts) = match &came {
            Ok(Finding::Answer(_) | Finding::Place(_)) => (Answer::Used, KEPT),
            // The next time it is tried again.
            Ok(Finding::Nothing(_)) => (Answer::ThrownAway, Duration::ZERO),
            Err(_) => (Answer::Failed, Duration::ZERO),
        };
        scout.how = how;
        self.known.borrow_mut().push(Known {
            quest: scout.quest.clone(),
            finding: came.unwrap_or_else(Finding::Nothing),
            stay: Stay {
                lasts,
                unwanted: scout.stay.unwanted,
            },
        });
        self.news.notify_one();
    }
}

/// The lowest that is free. When none is, whoever has been out in vain for longest makes
/// room.
fn next_number(out: &mut Vec<Scout>) -> Option<u8> {
    let is_free = |number: &u8| out.iter().all(|scout| scout.number != *number);
    if let Some(free) = (0..MOST).find(is_free) {
        return Some(free);
    }
    let in_vain = out.iter().enumerate();
    let (_, longest) = in_vain.filter_map(|(i, scout)| Some((scout.stay.until()?, i))).min()?;
    Some(out.remove(longest).number)
}

/// Whoever is back first, with what came of it. Nobody ever, while nobody is out. Nothing
/// is lost when this is dropped before that.
async fn first_back(out: &mut Vec<Scout>) -> (Scout, Result<Finding, String>) {
    poll_fn(|cx| {
        let mut all = out.iter_mut().enumerate();
        let back = all.find_map(|(i, scout)| match scout.work.as_mut().poll(cx) {
            Poll::Ready(came) => Some((i, came)),
            Poll::Pending => None,
        });
        match back {
            Some((i, came)) => Poll::Ready((out.remove(i), came)),
            None => Poll::Pending,
        }
    })
    .await
}

#[cfg(test)]
mod tests;
