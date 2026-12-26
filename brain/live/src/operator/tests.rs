mod begun;
mod changing;
mod early;
mod holding;
mod listening;
mod making_room;
mod own_words;
mod several;
mod telling;
mod trial;
mod whole;

use std::time::Duration;

use dardo_gate::early::Why;
use dardo_kernel::ModelError;
use dardo_kernel::testing::Reply as Script;
use dardo_list::{Line, Quest, Within};
use dardo_planner::How;
use dardo_undo::{Stays, Taken, Thing};
use futures_util::future::join;
use tokio::task::LocalSet;
use tokio::time::timeout;

use super::stage::*;
use super::*;
use crate::testing::button;

const LOOK: &str = "[A screenshot of the screen as it is now is attached; it is 320x240 pixels.]";
const KNOWN: &str =
    "[The screen still looks as in the last screenshot, which counts as attached; it is 320x240 pixels.]";

fn says(words: &str) -> News {
    News::Says(words.into())
}

fn held(id: Id, why: Why) -> (Id, Ended) {
    (id, Ended::Waits(Hold::Gate(why)))
}

fn waits_for_the_front(id: Id) -> (Id, Ended) {
    (id, Ended::Waits(Hold::Front))
}

fn given_back(id: Id) -> (Id, Ended) {
    (id, Ended::GivesBack)
}

/// The note of the first part of an order.
fn first_note(part: &str) -> String {
    format!(
        "[Dardo note] They are still talking, and what they want comes to you part by part. Do only this part now, to \
         its end: \"{part}\". What sends, pays, deletes or closes something waits until they have finished: stop right \
         before it. Until then no words to them and no plan, only commands, and DONE alone, or DONE and the answer if \
         they ask for one."
    )
}

/// They were silent for long enough, so these words of theirs count, all as one question.
fn goes_whole(keeper: &Keeper, words: &str) -> Given {
    keeper.changes(|list| list.goes_whole(words.into(), tokio::time::Instant::now()).0)
}

/// It begins to answer after so long.
fn after(wait: Duration, reply: &str) -> Script {
    Script {
        before_first: wait,
        ..Script::from(reply)
    }
}

/// It writes these pieces, one a second.
fn slowly(pieces: &[&str]) -> Script {
    Script {
        deltas: pieces.iter().map(|&piece| piece.into()).collect(),
        between: Duration::from_secs(1),
        ..Script::default()
    }
}
