//! What the list has to say while the hand is at work, and when the work is dropped for it. What is only added stops
//! nothing.

use std::future::pending;
use std::pin::pin;

use dardo_kernel::job::unless;
use dardo_list::{Given, Id, Turn};

use super::Operator;
use super::told::{ANOTHER_WAY, NOT_WANTED, WAITS};
use crate::mind::Mind;

/// The work under way is not to go on.
pub struct Dropped {
    /// Why, as the model hears it of what did not run.
    pub why: &'static str,
    /// What the list gave out in its place.
    pub next: Vec<Given>,
}

enum Heard {
    News(Id, Turn),
    /// To do now, while a command waits.
    Given(Vec<Given>),
}

impl Operator {
    /// `work` goes on to its end, whatever is new on the list. The error: they want what it is for in another way or no
    /// longer, or one of its commands waits and something else comes first.
    pub(super) async fn beside<T>(&self, work: impl Future<Output = T>) -> Result<T, Dropped> {
        let mut work = pin!(work);
        // It is dropped before the work is, also when nobody waits for this any more.
        let _asked = WasAsked(self);
        loop {
            if self.in_hand.is_in_the_way() {
                self.in_hand.lets_go_of_what_waits();
                return Err(Dropped {
                    why: WAITS,
                    next: vec![],
                });
            }
            let changes = self.in_hand.changes();
            let heard = async {
                let next = async {
                    match self.in_hand.is_holding() {
                        true => self.in_hand.next().await,
                        false => pending().await,
                    }
                };
                match unless(self.in_hand.news(), next).await {
                    Err((id, turn)) => Heard::News(id, turn),
                    Ok(next) => Heard::Given(next),
                }
            };
            match unless(changes, unless(heard, work.as_mut())).await {
                // It has something else now, or a command waits.
                Err(()) => {}
                Ok(Ok(done)) => return Ok(done),
                // It had not begun with that one.
                Ok(Err(Heard::News(id, _))) if self.in_hand.leaves(id) => {}
                Ok(Err(Heard::News(_, turn))) => {
                    let why = match turn {
                        Turn::Changes(_) => ANOTHER_WAY,
                        Turn::TakenBack | Turn::Finished => NOT_WANTED,
                    };
                    return Err(Dropped { why, next: vec![] });
                }
                Ok(Err(Heard::Given(next))) => {
                    let goes_on = self.in_hand.lets_go(next);
                    goes_on.map_err(|next| Dropped { why: WAITS, next })?;
                }
            }
        }
    }

    /// The work is dropped by now. The reply is closed, and the list has back what is not done. `next`: what the hand
    /// does in its place.
    pub(super) fn drops(&mut self, mind: &mut Mind, why: &str, next: Vec<Given>) {
        waits_no_longer(mind);
        self.settles(mind);
        mind.break_off(why, self.was_asked.take() && mind.was_acting());
        self.in_hand.gives_back();
        self.in_hand.keeps(next);
    }
}

/// The work was dropped, and these may have been set then.
pub(super) fn waits_no_longer(mind: &Mind) {
    mind.gives_time.set(false);
    mind.thinking.waits(false);
}

/// Looks whether something waits for a yes of theirs, at the last moment when anybody can tell: the question goes with
/// the work that asks it.
struct WasAsked<'a>(&'a Operator);

impl Drop for WasAsked<'_> {
    fn drop(&mut self) {
        self.0.was_asked.set(self.0.desk.question().is_some());
    }
}
