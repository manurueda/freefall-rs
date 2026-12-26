//! How what a hand has ends, after what became of it. The list hears only the words that they have not seen.

use dardo_list::{Ended, Hold};

use crate::desk::Ordered;
use crate::failure::Failure;
use crate::mind::Answer;

/// How all that a question was about ends.
#[derive(Debug, PartialEq, Eq)]
pub enum Ending {
    /// All of it is done. These words are for them.
    Done(String),
    /// The first part that is left ends so, and those behind it so.
    Not { first: Ended, others: Ended },
}

/// After an order that needed no model. `tells`: whoever ran it tells them what there is to say. `None`: the model has to
/// read it.
pub fn of_order(came: &Ordered, tells: bool) -> Option<Ended> {
    let unseen = came.told().filter(|_| !tells).unwrap_or_default().to_owned();
    match came {
        Ordered::Done(_) | Ordered::Waits { .. } | Ordered::Nothing => Some(Ended::Done(unseen)),
        Ordered::Failed(_) => Some(Ended::Failed(unseen)),
        Ordered::AfterTheEnd(why) => Some(Ended::Waits(Hold::Gate(*why))),
        Ordered::Unknown { .. } => None,
    }
}

/// After an answer of the model, whose words they have seen or not. `problem`: why it did not get there, when nobody has
/// told them that.
pub fn of_answer(answer: Answer, is_seen: bool, problem: Option<&Failure>) -> Ending {
    let unseen = |words: String| if is_seen { String::new() } else { words };
    let failed = Ended::Failed(problem.map_or(String::new(), |problem| problem.what.clone()));
    let (first, others) = match answer {
        Answer::Given(words) => return Ending::Done(unseen(words)),
        Answer::Asked(question) => (Ended::Asks(unseen(question)), Ended::GivesBack),
        Answer::GaveUp(failure) => (Ended::Failed(unseen(failure.what)), Ended::GivesBack),
        // The next one would fail as well.
        Answer::Failed(_) => (failed, Ended::Failed(String::new())),
        Answer::Unfinished(_) | Answer::Stuck | Answer::Blocked(_) => (failed, Ended::GivesBack),
    };
    Ending::Not { first, others }
}

#[cfg(test)]
mod tests {
    use dardo_gate::early::Why;
    use dardo_kernel::ModelError;
    use dardo_planner::Obstacle;

    use super::*;

    #[test]
    fn an_order_ends_with_what_nobody_has_told_them() {
        let failed = |why: &str| Some(Ended::Failed(why.into()));
        let done = |words: &str| Some(Ended::Done(words.into()));
        let waits = Ordered::Waits {
            why: "It is behind.",
            told: "It is open behind this.",
        };
        let unknown = Ordered::Unknown {
            why: "There is none.".into(),
            tried: None,
        };
        let held = Some(Ended::Waits(Hold::Gate(Why::Sends)));
        for (came, unseen, told) in [
            (Ordered::Done("press tab (ok)".into()), done(""), done("")),
            (Ordered::Nothing, done(""), done("")),
            (waits, done("It is open behind this."), done("")),
            (Ordered::Failed("Not now.".into()), failed("Not now."), failed("")),
            (Ordered::AfterTheEnd(Why::Sends), held.clone(), held),
            (unknown, None, None),
        ] {
            assert_eq!(
                [of_order(&came, false), of_order(&came, true)],
                [unseen, told],
                "{came:?}"
            );
        }
    }

    #[test]
    fn an_answer_ends_all_that_it_was_about() {
        let problem = Failure::because("It takes too long.");
        let not = |first, others| Ending::Not { first, others };
        let failed = |why: &str| Ended::Failed(why.into());
        for is_seen in [false, true] {
            let words = |words: &str| if is_seen { String::new() } else { words.to_owned() };
            for (answer, ending) in [
                (Answer::Given("At five.".into()), Ending::Done(words("At five."))),
                (
                    Answer::Asked("Which Ana?".into()),
                    not(Ended::Asks(words("Which Ana?")), Ended::GivesBack),
                ),
                (
                    Answer::GaveUp(Failure::because("No bill.")),
                    not(Ended::Failed(words("No bill.")), Ended::GivesBack),
                ),
                (
                    Answer::Failed(ModelError::other("it is gone")),
                    not(failed("It takes too long."), failed("")),
                ),
                (
                    Answer::Unfinished(9),
                    not(failed("It takes too long."), Ended::GivesBack),
                ),
                (Answer::Stuck, not(failed("It takes too long."), Ended::GivesBack)),
                (
                    Answer::Blocked(Obstacle::NeverComes),
                    not(failed("It takes too long."), Ended::GivesBack),
                ),
            ] {
                assert_eq!(of_answer(answer, is_seen, Some(&problem)), ending);
            }
        }
        assert_eq!(of_answer(Answer::Stuck, true, None), not(failed(""), Ended::GivesBack));
    }
}
