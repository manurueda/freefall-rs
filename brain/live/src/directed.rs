//! Asks the Director whenever the list has something for it, mostly while they still talk. What it answers is on the list
//! line by line, and nobody waits for an answer that does not come.

use std::convert::Infallible;
use std::rc::Rc;
use std::time::Duration;

use dardo_director::{Director, Front, Lost, Now};
use dardo_kernel::job::unless;
use dardo_list::{Keeper, Line};
use futures_util::stream::LocalBoxStream;
use futures_util::{FutureExt, StreamExt};

use crate::desk::Desk;

/// Once they have finished, nobody waits longer than this for its next line. All their words go to one hand then, as they
/// do without a list, and that one needs about as long for its own first line.
const ANSWERS_WITHIN: Duration = Duration::from_millis(2500);

/// Asks the Director whenever the list has something for it, for as long as the conversation lives.
pub async fn directs(mut director: Box<dyn Director>, keeper: Rc<Keeper>, desk: Rc<dyn Desk>) -> Infallible {
    warms(&mut *director, &keeper).await;
    loop {
        // What waits already goes out at once: to warm it first would only take longer.
        match unless(keeper.question(), keeper.voice()).await {
            Ok(()) => warms(&mut *director, &keeper).await,
            Err(question) => {
                let _question = UnderWay(&keeper);
                let front = in_front(&*desk);
                let answer = director.hears(Now {
                    front: &front,
                    entries: &question.entries,
                    sentences: &question.sentences,
                    refused: &question.refused,
                    finished: question.finished,
                });
                // They stop everything, or are asked about anew: then the rest of it is for nobody.
                let _ = unless(keeper.needs_no_answer(), passes_on(answer, &keeper)).await;
            }
        }
    }
}

/// Gets it ready for a question that may come soon. One that comes meanwhile waits for that. It can take a minute, when an
/// answer that was dropped has to end first: once they have finished they wait no longer for it than for a line.
async fn warms(director: &mut dyn Director, keeper: &Keeper) {
    let mut warm = director.warm();
    while unless(keeper.silent_for(ANSWERS_WITHIN), &mut warm).await.is_err() {
        if keeper.question().now_or_never().is_some() {
            keeper.lost();
        }
    }
}

/// To the list: each line as soon as it is there, and then that it was the last one.
async fn passes_on(mut answer: LocalBoxStream<'_, Result<Line, Lost>>, keeper: &Keeper) {
    loop {
        match unless(keeper.silent_for(ANSWERS_WITHIN), answer.next()).await {
            Ok(Some(Ok(line))) => keeper.tells(line),
            Ok(None) => return keeper.answered(),
            // It fails, or takes too long.
            Ok(Some(Err(_))) | Err(()) => return,
        }
    }
}

/// What the user has in front of them. Nothing else of their screen is told.
fn in_front(desk: &dyn Desk) -> Front {
    Front {
        app: desk.front_app().unwrap_or_default(),
        // The desk cannot say yet whether what they type goes into a text.
        writes: false,
    }
}

/// A question to the Director. Whatever ends it before the whole answer is there, the list hears that it is lost, or it
/// would wait for good: also when the conversation ends, which it outlives. It takes no notice of that when nobody waits.
struct UnderWay<'a>(&'a Keeper);

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        self.0.lost();
    }
}

#[cfg(test)]
mod tests;
