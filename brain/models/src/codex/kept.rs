//! ChatGPT as a conversation: one thread of Codex that takes several turns. What was said
//! stays in it, so a turn says only what is new.

use std::rc::Rc;

use async_stream::try_stream;
use dardo_kernel::model::{Space, System};
use dardo_kernel::{Conversation, Frame, ModelError, StreamTiming};
use futures_util::future::LocalBoxFuture;
use futures_util::stream::LocalBoxStream;

use super::ChatGpt;
use super::thread::{Input, Said, Thread};

/// Before the instructions. Codex tells its models of a computer and of files, too.
const PREAMBLE: &str = "You are running inside Dardo through the Codex CLI. You have no tool here. What you write \
                        goes to Dardo as it is, so write only what these instructions ask for.\n\n";

/// The thread is kept until it has taken its share of turns, a turn failed, or its
/// instructions are not the ones it has. Then a new one takes its place.
pub struct KeptChatGpt {
    codex: ChatGpt,
    space: Space,
    system: System,
    share: u32,
    thread: Option<Thread>,
    /// The instructions that it has: it gets them when it starts.
    told: String,
}

impl KeptChatGpt {
    /// `system` says what its instructions are now. `share` is how many turns a thread
    /// takes: each screenshot stays in it.
    pub fn new(codex: ChatGpt, space: Space, system: System, share: u32) -> KeptChatGpt {
        KeptChatGpt {
            codex,
            space,
            system,
            share,
            thread: None,
            told: String::new(),
        }
    }

    async fn start(&self) -> Result<Thread, ModelError> {
        let how = self.codex.thread(PREAMBLE.to_owned() + &self.told, None);
        Thread::start(self.codex.server().await?, &how).await
    }
}

impl Conversation for KeptChatGpt {
    fn name(&self) -> &str {
        &self.codex.name
    }

    fn space(&self) -> Space {
        self.space
    }

    /// Each turn counts against the limits of the plan.
    fn reads_ahead(&self) -> bool {
        false
    }

    fn ready(&mut self) -> LocalBoxFuture<'_, Result<bool, ModelError>> {
        Box::pin(async move {
            let system = (self.system)(self.space);
            if system != self.told {
                (self.thread, self.told) = (None, system);
            }
            if let Some(thread) = &mut self.thread
                && !(thread.ready().await && thread.turns < self.share)
            {
                self.thread = None;
            }
            let turns = match &self.thread {
                Some(thread) => thread.turns,
                None => {
                    let new = self.start().await?;
                    self.thread.insert(new).turns
                }
            };
            Ok(turns == 0)
        })
    }

    fn ask<'a>(
        &'a mut self,
        text: &'a str,
        images: &'a [Rc<Frame>],
        timing: &'a StreamTiming,
    ) -> LocalBoxStream<'a, Result<String, ModelError>> {
        let codex = &self.codex;
        let thread = self.thread.as_mut();
        Box::pin(try_stream! {
            let thread = thread.ok_or_else(|| ModelError::other("the Codex thread has not started"))?;
            thread.ask(Input::of(images, text), &codex.effort).await?;
            timing.mark_headers();
            let mut is_empty = true;
            loop {
                match thread.next(codex.asked(), timing).await? {
                    Said::Text(text) => {
                        is_empty &= text.trim().is_empty();
                        timing.mark_token();
                        yield text;
                    }
                    // What was handed on may be done already, and the two in one would
                    // be other commands.
                    Said::Again(why) if !is_empty => Err(why)?,
                    // It was offered no tool, so there are no lines.
                    Said::Again(_) | Said::Lines(_) => {}
                    Said::End => break,
                }
            }
            if is_empty {
                Err(ModelError::refused(None))?;
            }
            timing.mark_done();
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::cell::RefCell;

    use dardo_providers::Trouble;
    use futures_util::future::join;
    use futures_util::{FutureExt, StreamExt, TryStreamExt};
    use serde_json::json;

    use super::*;
    use crate::codex::tests::{asked, model, sent};
    use crate::codex::thread::INTERRUPT_LIMIT;
    use crate::testing::{Stub, frame, stand_still, until};

    /// It says in which thread it is, and what is asked with "long" goes on until it is
    /// interrupted.
    const ANSWER: &str = r#"chat "$thread"; case "$line" in *long*) interrupted ;; *) finish ;; esac"#;

    fn kept(stub: &Stub, share: u32) -> KeptChatGpt {
        KeptChatGpt::new(model(stub, ""), Space::Pixels, Box::new(|_| "SYS".into()), share)
    }

    async fn ask(kept: &mut KeptChatGpt, text: &str) -> Result<String, ModelError> {
        kept.ask(text, &[], &StreamTiming::start()).try_collect().await
    }

    /// How often it was asked for `method`.
    fn count(stub: &Stub, method: &str) -> usize {
        asked(stub).iter().filter(|asked| *asked == method).count()
    }

    #[tokio::test(flavor = "local")]
    async fn it_is_told_once_who_it_is_and_then_only_what_is_new() {
        let stub = Stub::codex(r#"chat "one "; chat "two"; finish"#);
        let mut kept = kept(&stub, 9);
        assert_eq!((kept.name(), kept.reads_ahead()), ("chatgpt:default", false));
        assert_eq!(kept.ready().await, Ok(true));
        let timing = StreamTiming::start();
        let reply: Vec<_> = kept.ask("go", &[frame(64, 40)], &timing).collect().await;
        assert_eq!(reply, [Ok("one ".into()), Ok("two".into())], "as it is written");
        assert!(timing.headers() <= timing.first_token() && timing.first_token() <= timing.done());

        let thread = sent(&stub, "thread/start");
        assert_eq!(thread["baseInstructions"], PREAMBLE.to_owned() + "SYS");
        assert_eq!(
            (&thread["dynamicTools"], &thread["ephemeral"]),
            (&json!(null), &json!(true))
        );
        let turn = json!({
            "threadId": "thr_1",
            "input": [
                {"type": "image", "url": "data:image/jpeg;base64,/9hqcGVn"},
                {"type": "text", "text": "go", "text_elements": []},
            ],
            "effort": "low",
        });
        assert_eq!(sent(&stub, "turn/start"), turn);

        assert_eq!(kept.ready().await, Ok(false));
        ask(&mut kept, "and on").await.unwrap();
        let last = stub.messages().pop().unwrap()["params"].clone();
        let new = json!([{"type": "text", "text": "and on", "text_elements": []}]);
        assert_eq!((&last["threadId"], &last["input"]), (&json!("thr_1"), &new));
        assert_eq!(count(&stub, "thread/start"), 1);
    }

    #[tokio::test(flavor = "local")]
    async fn a_thread_takes_its_share_of_turns() {
        let stub = Stub::codex(ANSWER);
        let mut kept = kept(&stub, 2);
        for (remembers_nothing, thread) in [(true, "thr_1"), (false, "thr_1"), (true, "thr_2")] {
            assert_eq!(kept.ready().await, Ok(remembers_nothing));
            assert_eq!(ask(&mut kept, "go").await.unwrap(), thread);
        }
        assert_eq!(stub.seen("pids").len(), 1);
    }

    #[tokio::test(flavor = "local")]
    async fn new_instructions_reach_it_before_the_next_turn() {
        let stub = Stub::codex(ANSWER);
        let words = Rc::new(RefCell::new("SYS"));
        let now = words.clone();
        let system = move |_| now.borrow().to_string();
        let mut kept = KeptChatGpt::new(model(&stub, ""), Space::Pixels, Box::new(system), 9);
        for (instructions, remembers_nothing) in [("SYS", true), ("SYS", false), ("NEW", true)] {
            words.replace(instructions);
            assert_eq!(kept.ready().await, Ok(remembers_nothing));
            ask(&mut kept, "go").await.unwrap();
        }
        let threads = stub.messages().into_iter().filter(|m| m["method"] == "thread/start");
        let told: Vec<_> = threads.map(|m| m["params"]["baseInstructions"].clone()).collect();
        assert_eq!(told, ["SYS", "NEW"].map(|system| json!(PREAMBLE.to_owned() + system)));
    }

    #[tokio::test(flavor = "local")]
    async fn a_dropped_reply_is_interrupted_and_remembered() {
        let stub = Stub::codex(ANSWER);
        let mut kept = kept(&stub, 3);
        kept.ready().await.unwrap();
        let timing = StreamTiming::start();
        let first = kept.ask("a long one", &[], &timing).next().await;
        assert_eq!(first, Some(Ok("thr_1".into())));
        // Whoever gets it ready may be cancelled too.
        let _ = kept.ready().now_or_never();
        assert_eq!(kept.ready().await, Ok(false));
        assert_eq!(
            sent(&stub, "turn/interrupt"),
            json!({"threadId": "thr_1", "turnId": "U"})
        );
        // Nobody waited until Codex took this one.
        assert!(kept.ask("a long one", &[], &timing).next().now_or_never().is_none());
        assert_eq!(kept.ready().await, Ok(false));
        assert_eq!(ask(&mut kept, "go").await.unwrap(), "thr_1");
        assert_eq!((count(&stub, "turn/interrupt"), count(&stub, "thread/start")), (2, 1));
        assert_eq!(kept.ready().await, Ok(true), "those turns are of its share");
    }

    #[tokio::test(flavor = "local", start_paused = true)]
    async fn a_thread_that_does_not_end_its_turn_gives_way_to_another() {
        let _clock = stand_still();
        let stub = Stub::codex(r#"chat "$thread"; [ $threads = 1 ] || finish"#);
        let mut kept = kept(&stub, 9);
        kept.ready().await.unwrap();
        kept.ask("go", &[], &StreamTiming::start()).next().await;
        let later = async {
            // The start (5), the thread, the turn.
            stub.wait_seen("messages", 8).await;
            tokio::time::advance(2 * INTERRUPT_LIMIT).await;
        };
        assert_eq!(join(kept.ready(), later).await.0, Ok(true));
        assert_eq!(ask(&mut kept, "go").await.unwrap(), "thr_2");
    }

    #[tokio::test(flavor = "local")]
    async fn what_somebody_has_read_is_not_taken_back() {
        let again = r#"note error '{"willRetry":true,"error":{"message":"it broke off"}}'"#;
        for (turn, expected) in [
            (format!("{again}; chat one; finish"), vec![Ok("one".into())]),
            (
                format!("chat one; {again}; chat one; finish"),
                vec![Ok("one".into()), Err(ModelError::other("Codex error: it broke off"))],
            ),
            (
                "chat ' '; finish".into(),
                vec![Ok(" ".into()), Err(ModelError::refused(None))],
            ),
        ] {
            let stub = Stub::codex(&turn);
            let mut kept = kept(&stub, 9);
            kept.ready().await.unwrap();
            let reply: Vec<_> = kept.ask("go", &[], &StreamTiming::start()).collect().await;
            assert_eq!(reply, expected, "{turn}");
        }
    }

    #[tokio::test(flavor = "local")]
    async fn each_message_of_a_turn_has_lines_of_its_own() {
        let piece = |item: &str, text: &str| {
            format!(r#"note item/agentMessage/delta '{{"itemId":"{item}","delta":"{text}"}}'"#)
        };
        let pieces = [piece("a", "press "), piece("a", "tab"), piece("b", "DONE")];
        let stub = Stub::codex(&(pieces.join("; ") + "; finish"));
        let mut kept = kept(&stub, 9);
        kept.ready().await.unwrap();
        assert_eq!(ask(&mut kept, "go").await.unwrap(), "press tab\nDONE");
    }

    #[tokio::test(flavor = "local")]
    async fn a_plan_that_is_used_up_says_until_when() {
        let full = r#"{"usedPercent":100,"windowDurationMins":300,"resetsAt":'$(($(date +%s) + 7200))'}"#;
        let failed = r#"{"message":"You have hit your usage limit.","codexErrorInfo":"usageLimitExceeded"}"#;
        let failed = format!(r#"note turn/completed '{{"turn":{{"status":"failed","error":{failed}}}}}'"#);
        let stub = Stub::codex(&format!("[ $threads = 1 ] && {failed} || {{ {ANSWER}; }}"));
        stub.set(&format!(
            r#"limits='{{"result":{{"rateLimits":{{"primary":{full}}}}}}}'"#
        ));
        let mut kept = kept(&stub, 9);
        kept.ready().await.unwrap();
        let e = ask(&mut kept, "go").await.unwrap_err();
        assert_eq!(e.to_string(), "Codex turn failed: You have hit your usage limit.");
        let Some(Trouble::NoMore {
            of: "ChatGPT",
            wait: Some(wait),
        }) = e.trouble
        else {
            panic!("{e:?}");
        };
        assert!((7100..=7200).contains(&wait), "{wait}");
        // It is asked anew then.
        assert_eq!(kept.ready().await, Ok(true));
        assert_eq!(ask(&mut kept, "go").await.unwrap(), "thr_2");
    }

    #[tokio::test(flavor = "local")]
    async fn a_codex_that_stopped_is_started_again() {
        let stub = Stub::codex(&format!(
            "[ -e \"$seen/ends\" ] && exit 1; {ANSWER}; wait_for go; exit 1"
        ));
        let mut kept = kept(&stub, 9);
        kept.ready().await.unwrap();
        assert_eq!(ask(&mut kept, "go").await.unwrap(), "thr_1");
        // Between two turns.
        let server = kept.thread.as_ref().unwrap().server.clone();
        stub.tell("go");
        until("it stops", || server.has_stopped()).await;
        assert_eq!(kept.ready().await, Ok(true));
        // In the middle of one.
        stub.tell("ends");
        let e = ask(&mut kept, "go").await.unwrap_err();
        assert_eq!(e.to_string(), "the Codex CLI stopped mid-turn");
        assert_eq!(kept.ready().await, Ok(true));
        assert_eq!(stub.seen("pids").len(), 3);
    }
}
