//! A conversation with a model that keeps nothing of it: all that was said goes
//! with each question.

use std::mem::take;
use std::rc::Rc;

use async_stream::try_stream;
use dardo_kernel::clock::seconds;
use dardo_kernel::model::{Cause, Space, System};
use dardo_kernel::{Conversation, Frame, Message, Model, ModelError, Role, StreamTiming, Turn};
use dardo_text::text::len;
use futures_util::future::LocalBoxFuture;
use futures_util::stream::LocalBoxStream;
use tokio::time::sleep;

/// With so many screenshots in it, it begins anew, and is told what came before in
/// words. Each of them is sent and read again with every question, and some
/// services take no more at once.
const PICTURES: usize = 3;
/// The same of its text, in characters. What it is told when it begins anew has
/// room in it twice.
const LETTERS: usize = 40_000;
/// With a server of the user's, whose models have little room. Some of them drop the
/// oldest words when it is full, and those are what the user wants.
const LETTERS_THERE: usize = 24_000;
/// Of a reply. Some services count all of it against a limit, used or not.
const LONGEST: u32 = 4096;
/// A busy service is asked so often.
const TRIES: u32 = 4;
/// When it wants them to wait for longer, they hear that instead.
const LONGEST_WAIT_S: f64 = 60.0;

pub struct Talk {
    model: Rc<dyn Model>,
    space: Space,
    /// It is on a server of the user's.
    is_theirs: bool,
    system: System,
    /// Its instructions, and what was said after them.
    said: Vec<Message>,
    /// What it has written of its last answer.
    reply: String,
    /// It did not answer to all that was said.
    has_failed: bool,
}

impl Talk {
    /// `system` says what its instructions are now. `is_theirs`: the model is on a
    /// server of the user's.
    pub fn new(model: Rc<dyn Model>, space: Space, is_theirs: bool, system: System) -> Talk {
        Talk {
            model,
            space,
            is_theirs,
            system,
            said: vec![],
            reply: String::new(),
            has_failed: false,
        }
    }

    fn is_full(&self) -> bool {
        let pictures: usize = self.said.iter().map(|message| message.images.len()).sum();
        let letters: usize = self.said.iter().skip(1).map(|message| len(&message.content)).sum();
        let most = if self.is_theirs { LETTERS_THERE } else { LETTERS };
        pictures >= PICTURES || letters > most
    }
}

impl Conversation for Talk {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn space(&self) -> Space {
        self.space
    }

    /// What a server of theirs has read, it still knows when the words come, and it
    /// costs nothing.
    fn reads_ahead(&self) -> bool {
        self.is_theirs
    }

    fn ready(&mut self) -> LocalBoxFuture<'_, Result<bool, ModelError>> {
        Box::pin(async move {
            let reply = take(&mut self.reply);
            if !reply.trim().is_empty() {
                self.said.push(Message::new(Role::Assistant, reply.trim()));
            }
            let system = (self.system)(self.space);
            let is_another = self.said.first().is_none_or(|told| told.content != system);
            let has_failed = take(&mut self.has_failed);
            if is_another || has_failed || self.is_full() {
                self.said = vec![Message::new(Role::System, system)];
            }
            // Whoever asks it gets the problem.
            let _ = self.model.warm().await;
            Ok(self.said.len() == 1)
        })
    }

    fn ask<'a>(
        &'a mut self,
        text: &'a str,
        images: &'a [Rc<Frame>],
        timing: &'a StreamTiming,
    ) -> LocalBoxStream<'a, Result<String, ModelError>> {
        // Nobody waited for the answer to the last one, and many models want to
        // answer to each.
        let unanswered = self.said.last_mut().filter(|last| last.role == Role::User);
        match unanswered {
            Some(last) => {
                last.content += "\n\n";
                last.content += text;
                last.images.extend_from_slice(images);
            }
            None => self.said.push(Message::new(Role::User, text).showing(images)),
        }
        Box::pin(try_stream! {
            let turn = Turn { messages: &self.said, max_tokens: LONGEST, timing };
            for tries in 1.. {
                let mut problem = None;
                for await piece in self.model.stream(turn) {
                    match piece {
                        Ok(piece) => {
                            self.reply += &piece;
                            yield piece;
                        }
                        Err(error) => problem = Some(error),
                    }
                }
                let is_empty = self.reply.trim().is_empty();
                let wait = match &problem {
                    None if !is_empty => break,
                    // Some write nothing now and then, and something the next time.
                    None => (tries == 1 && !timing.truncated.get()).then_some(0.0),
                    Some(error) => wait_for(error, tries).filter(|_| is_empty),
                };
                match wait {
                    Some(wait) => sleep(seconds(wait)).await,
                    None => {
                        self.has_failed = true;
                        Err(problem.unwrap_or_else(|| ModelError::refused(None)))?;
                    }
                }
            }
        })
    }
}

/// In seconds, before the same is asked once more after so many tries. `None`: that
/// would not help, or it would take too long.
fn wait_for(error: &ModelError, tries: u32) -> Option<f64> {
    let wait = error.blip_delay()?;
    match error.cause {
        Cause::Status { retry_after, .. } if tries < TRIES => {
            let longer = wait * f64::from(1_u32 << (tries - 1));
            Some(retry_after.unwrap_or(longer)).filter(|wait| *wait <= LONGEST_WAIT_S)
        }
        // The connection may have been closed while nobody used it.
        Cause::Network if tries == 1 => Some(wait),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use dardo_kernel::testing::{Reply, ScriptedModel};
    use dardo_providers::Trouble;
    use futures_util::{StreamExt, TryStreamExt};
    use tokio::time::Instant;

    use super::*;
    use crate::testing::frame;

    fn talk(model: &Rc<ScriptedModel>) -> Talk {
        Talk::new(model.clone(), Space::Pixels, false, Box::new(|_| "SYS".into()))
    }

    /// Whether it had to be told all, and what it answered.
    async fn ask(talk: &mut Talk, text: &str, pictures: usize) -> (bool, Result<String, ModelError>) {
        let is_new = talk.ready().await.unwrap();
        let images = vec![frame(1, 1); pictures];
        (
            is_new,
            talk.ask(text, &images, &StreamTiming::start()).try_collect().await,
        )
    }

    /// The messages of call `i`: who, what, and how many pictures.
    fn sent(model: &ScriptedModel, i: usize) -> Vec<String> {
        let sent = &model.sent.borrow()[i];
        let messages = sent.messages.iter();
        messages
            .map(|m| format!("{} {} {}", m.role.as_str(), m.content, m.images.len()))
            .collect()
    }

    #[tokio::test]
    async fn all_that_was_said_goes_with_each_question() {
        let model = ScriptedModel::new(["press tab\n", "DONE"]);
        let mut talk = talk(&model);
        assert_eq!(ask(&mut talk, "one", 1).await, (true, Ok("press tab\n".into())));
        assert_eq!(ask(&mut talk, "two", 1).await, (false, Ok("DONE".into())));
        assert_eq!(sent(&model, 0), ["system SYS 0", "user one 1"]);
        assert_eq!(
            sent(&model, 1),
            ["system SYS 0", "user one 1", "assistant press tab 0", "user two 1"]
        );
    }

    #[tokio::test]
    async fn an_answer_stays_as_far_as_somebody_read_it() {
        let long = Reply {
            deltas: vec!["press tab\n".into(), "press space\n".into()],
            ..Reply::default()
        };
        let model = ScriptedModel::new([long, "DONE".into()]);
        let mut talk = talk(&model);
        for (text, pieces) in [("one", 1), ("two", 0)] {
            talk.ready().await.unwrap();
            let timing = StreamTiming::start();
            let read: Vec<_> = talk.ask(text, &[], &timing).take(pieces).collect().await;
            assert_eq!(read.len(), pieces);
        }
        ask(&mut talk, "three", 0).await.1.unwrap();
        let last = [
            "system SYS 0",
            "user one 0",
            "assistant press tab 0",
            "user two\n\nthree 0",
        ];
        assert_eq!(sent(&model, 1), last, "no two of theirs in a row");
    }

    #[tokio::test]
    async fn it_begins_anew_before_it_gets_too_long() {
        let model = ScriptedModel::new(["ok"; 9]);
        let mut talk = talk(&model);
        let mut begins = vec![];
        for (text, pictures) in [("a", 1), ("b", 1), ("c", 0), ("d", 1), ("e", 1), ("f", 0)] {
            begins.push(ask(&mut talk, text, pictures).await.0);
        }
        assert_eq!(begins, [true, false, false, false, true, false], "after three pictures");
        let long = "x".repeat(LETTERS);
        for (text, is_new) in [(&*long, false), ("g", true), ("h", false)] {
            assert_eq!(ask(&mut talk, text, 0).await.0, is_new);
        }
        assert_eq!(sent(&model, 7), ["system SYS 0", "user g 0"]);
    }

    #[tokio::test]
    async fn a_server_of_the_users_has_less_room() {
        for (is_theirs, begins) in [(true, true), (false, false)] {
            let model = ScriptedModel::new(["ok"; 2]);
            let mut talk = Talk::new(model.clone(), Space::Pixels, is_theirs, Box::new(|_| "SYS".into()));
            assert_eq!(talk.reads_ahead(), is_theirs);
            ask(&mut talk, &"x".repeat(LETTERS_THERE), 0).await.1.unwrap();
            assert_eq!(ask(&mut talk, "b", 0).await.0, begins);
        }
    }

    #[tokio::test]
    async fn it_begins_anew_with_other_instructions() {
        let model = ScriptedModel::new(["ok"; 3]);
        let words = Rc::new(Cell::new("one"));
        let told = words.clone();
        let system = move |space| format!("{} {space:?}", told.get());
        let mut talk = Talk::new(model.clone(), Space::Norm1000, true, Box::new(system));
        assert!(ask(&mut talk, "a", 0).await.0 && !ask(&mut talk, "b", 0).await.0);
        words.set("two");
        assert!(ask(&mut talk, "c", 0).await.0);
        assert_eq!(sent(&model, 2), ["system two Norm1000 0", "user c 0"]);
    }

    #[tokio::test]
    async fn after_a_failure_it_has_to_be_told_all() {
        let broken = Reply {
            error: Some(ModelError::network("reset")),
            .."press t".into()
        };
        let model = ScriptedModel::new([broken, "ok".into(), "ok".into()]);
        let mut talk = talk(&model);
        assert_eq!(ask(&mut talk, "a", 0).await.1, Err(ModelError::network("reset")));
        assert_eq!(model.turns(), 1, "a reply that has begun is not asked for twice");
        assert!(ask(&mut talk, "b", 0).await.0 && !ask(&mut talk, "c", 0).await.0);
        assert_eq!(sent(&model, 1), ["system SYS 0", "user b 0"]);
    }

    /// What came of it after these failures, and how long it took.
    async fn after(failures: &[ModelError]) -> (Result<String, ModelError>, f64) {
        let failures = failures.iter().cloned().map(Reply::from);
        let model = ScriptedModel::new(failures.chain(["ok".into()]));
        let start = Instant::now();
        let (_, answer) = ask(&mut talk(&model), "a", 0).await;
        (answer, start.elapsed().as_secs_f64())
    }

    #[tokio::test(start_paused = true)]
    async fn a_busy_service_is_asked_again() {
        let busy = |after| ModelError::status(503, after, "busy");
        let reset = || ModelError::network("reset");
        let no_money = ModelError::status(429, None, "pay").means(Trouble::NoMoney { of: "Groq" });
        for (failures, is_answered, waited) in [
            (vec![busy(None); 3], true, 7.0),
            (vec![busy(None); 4], false, 7.0),
            (vec![busy(Some(30.0)); 2], true, 60.0),
            (vec![busy(Some(90.0))], false, 0.0),
            (vec![reset()], true, 1.0),
            (vec![reset(), reset()], false, 1.0),
            (vec![ModelError::new(Cause::TimedOut, "late")], false, 0.0),
            (vec![ModelError::status(401, None, "no key")], false, 0.0),
            (vec![no_money], false, 0.0),
        ] {
            let last = failures.last().unwrap().clone();
            let (answer, took) = after(&failures).await;
            let expected = if is_answered { Ok("ok".into()) } else { Err(last) };
            assert_eq!((answer, took.round()), (expected, waited), "{failures:?}");
        }
    }

    #[tokio::test]
    async fn one_that_writes_nothing_is_asked_once_more() {
        for (replies, answer) in [
            (["", "ok"], Ok("ok".to_owned())),
            (["", " \n"], Err(ModelError::refused(None))),
        ] {
            let model = ScriptedModel::new(replies);
            let (_, said) = ask(&mut talk(&model), "a", 0).await;
            assert_eq!((said.map(|said| said.trim().to_owned()), model.turns()), (answer, 2));
        }
    }
}
