//! A thread of Codex: it takes turns, and what Codex says in them is read here. It can
//! write, and hand command lines to the one tool that Dardo may offer it.

use std::borrow::Cow;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use dardo_http::image::DataUrl;
use dardo_kernel::{Frame, ModelError, StreamTiming};
use dardo_text::text::{prefix, strip};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, timeout, timeout_at};

use super::problem::{Asked, problem};
use super::server::{Server, refusal};
use crate::endpoint::count;

pub const TOOL: &str = "dardo_commands";
pub const MAX_LINES: usize = 24;
const MAX_LINE: usize = 2000;
/// How long a turn may take.
const LIMIT: Duration = Duration::from_secs(90);
/// How long one that is interrupted may take to end. A new thread takes no longer to
/// begin.
pub const INTERRUPT_LIMIT: Duration = Duration::from_secs(2);
/// All a turn may consist of. Anything else is a tool Codex should not have.
const ALLOWED: [&str; 5] = ["userMessage", "agentMessage", "reasoning", "plan", "contextCompaction"];

/// Dropped in the middle of a turn, it stops Codex too.
pub struct Thread {
    pub(super) server: Rc<Server>,
    id: String,
    messages: UnboundedReceiver<Value>,
    state: State,
    /// How many it was asked for.
    pub turns: u32,
    /// The one it is in. Empty: Codex has not named it yet.
    turn: String,
    deadline: Instant,
    /// The message that Codex writes in it.
    item: Option<String>,
    /// The calls that were answered: Codex can deliver one again.
    calls: HashSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// It waits for a turn.
    Idle,
    /// It is in one.
    Asked,
    /// It was told to end it.
    Interrupted,
    /// It takes no other turn.
    Failed,
}

/// What came out of a turn.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// The next of what the model writes.
    Text(String),
    /// What it hands to the tool.
    Lines(Vec<String>),
    /// This went wrong, and Codex asks the model again by itself. What it wrote so far is
    /// void, the calls it finished are not.
    Again(ModelError),
    /// The turn is over.
    End,
}

/// The request of a turn.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ask<'a> {
    thread_id: &'a str,
    input: Vec<Input<'a>>,
    #[serde(skip_serializing_if = "str::is_empty")]
    effort: &'a str,
}

/// The screenshots travel inside the message, never as files.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Input<'a> {
    Image { url: DataUrl<'a> },
    Text { text: Cow<'a, str>, text_elements: [(); 0] },
}

impl<'a> Input<'a> {
    /// The pictures first, and then what is said of them.
    pub fn of(images: impl IntoIterator<Item = &'a Rc<Frame>>, text: impl Into<Cow<'a, str>>) -> Vec<Input<'a>> {
        let images = images.into_iter().map(|frame| Input::Image { url: DataUrl(frame) });
        let text = Input::Text {
            text: text.into(),
            text_elements: [],
        };
        images.chain([text]).collect()
    }
}

impl Thread {
    /// `how`: what Codex is told for all its turns.
    pub async fn start(server: Rc<Server>, how: &impl Serialize) -> Result<Thread, ModelError> {
        let started = server.request("thread/start", how).await?;
        let id = started["thread"]["id"].as_str().filter(|id| !id.is_empty());
        let id = id.ok_or_else(|| ModelError::other("Codex thread/start returned no thread id"))?;
        Ok(Thread {
            messages: server.listen(id),
            id: id.to_owned(),
            state: State::Idle,
            turns: 0,
            turn: String::new(),
            deadline: Instant::now(),
            item: None,
            calls: HashSet::new(),
            server,
        })
    }

    /// Whether it can take one more turn, after one whose reply was dropped is brought to
    /// its end. What was asked in that stays in the thread.
    pub async fn ready(&mut self) -> bool {
        if matches!(self.state, State::Asked | State::Interrupted) {
            let _ = timeout(INTERRUPT_LIMIT, self.end()).await;
        }
        self.state == State::Idle && !self.server.has_stopped()
    }

    async fn end(&mut self) -> Result<(), ModelError> {
        let nobody = StreamTiming::start();
        while self.state != State::Idle {
            self.interrupt();
            self.read(Asked::Unknown, &nobody).await?;
        }
        Ok(())
    }

    /// Before Codex has named the turn there is nothing to interrupt.
    fn interrupt(&mut self) {
        if self.state == State::Asked && !self.turn.is_empty() {
            let turn = json!({"threadId": self.id, "turnId": self.turn});
            self.server.request_and_forget("turn/interrupt", &turn);
            self.state = State::Interrupted;
        }
    }

    /// Begins a turn. When nobody reads it to its end, the thread is left in it.
    pub async fn ask(&mut self, input: Vec<Input<'_>>, effort: &str) -> Result<(), ModelError> {
        (self.state, self.turns) = (State::Asked, self.turns + 1);
        (self.turn, self.item) = (String::new(), None);
        self.deadline = Instant::now() + LIMIT;
        let asks = Ask {
            thread_id: &self.id,
            input,
            effort,
        };
        match self.server.request("turn/start", &asks).await {
            Ok(started) => {
                self.turn = started["turn"]["id"].as_str().unwrap_or_default().to_owned();
                Ok(())
            }
            Err(e) => {
                self.state = State::Failed;
                Err(e)
            }
        }
    }

    /// What comes next in its turn. After an error it takes no other one.
    pub async fn next(&mut self, asked: Asked<'_>, timing: &StreamTiming) -> Result<Said, ModelError> {
        let late = |_| {
            Err(ModelError::other(format!(
                "the Codex turn took longer than {} s",
                LIMIT.as_secs()
            )))
        };
        let said = timeout_at(self.deadline, self.said(asked, timing)).await;
        let e = match said.unwrap_or_else(late) {
            Ok(said) => return Ok(said),
            Err(e) => e,
        };
        // It would go on for nobody, on the user's plan.
        self.interrupt();
        self.state = State::Failed;
        Err(self.server.with_the_wait(e).await)
    }

    async fn said(&mut self, asked: Asked<'_>, timing: &StreamTiming) -> Result<Said, ModelError> {
        loop {
            if let Some(said) = self.read(asked, timing).await? {
                return Ok(said);
            }
        }
    }

    /// The next message of Codex. `None`: there is nothing in it for whoever asked.
    async fn read(&mut self, asked: Asked<'_>, timing: &StreamTiming) -> Result<Option<Said>, ModelError> {
        let message = self.messages.recv().await;
        let message = message.ok_or_else(|| self.server.stopped(" mid-turn"))?;
        if message.get("id").is_some() {
            let lines = self.answer(&message)?;
            return Ok((!lines.is_empty()).then_some(Said::Lines(lines)));
        }
        let params = &message["params"];
        Ok(match message["method"].as_str().unwrap_or_default() {
            "turn/started" => {
                self.turn = params["turn"]["id"].as_str().unwrap_or_default().to_owned();
                None
            }
            "item/started" => check_allowed(&params["item"]).map(|()| None)?,
            "item/agentMessage/delta" => self.written(params).map(Said::Text),
            "thread/tokenUsage/updated" => {
                let usage = &params["tokenUsage"]["last"];
                count(&timing.input_tokens, usage, &["inputTokens"]);
                count(&timing.cached_tokens, usage, &["cachedInputTokens"]);
                count(&timing.output_tokens, usage, &["outputTokens"]);
                None
            }
            "error" => {
                let e = problem("Codex error", &params["error"], asked);
                if params["willRetry"] != true {
                    return Err(e);
                }
                self.item = None;
                Some(Said::Again(e))
            }
            "turn/completed" => {
                self.state = State::Idle;
                if params["turn"]["status"] == "failed" {
                    return Err(problem("Codex turn failed", &params["turn"]["error"], asked));
                }
                Some(Said::End)
            }
            _ => None,
        })
    }

    /// The next piece of a message. Another one in the same turn begins on a line of its
    /// own.
    fn written(&mut self, params: &Value) -> Option<String> {
        let text = params["delta"].as_str().filter(|text| !text.is_empty())?;
        let item = params["itemId"].as_str().unwrap_or_default();
        let last = self.item.replace(item.to_owned());
        let is_another = last.is_some_and(|last| last != item);
        Some(if is_another {
            format!("\n{text}")
        } else {
            text.to_owned()
        })
    }

    /// A request from Codex: a call of the one tool, or something it may not
    /// have. The lines to run are those of a call that was not here before.
    fn answer(&mut self, request: &Value) -> Result<Vec<String>, ModelError> {
        let (id, params) = (&request["id"], &request["params"]);
        let method = request["method"].as_str().unwrap_or_default();
        let ours = params["tool"] == TOOL && params["namespace"].as_str().unwrap_or_default().is_empty();
        if method != "item/tool/call" || !ours {
            self.server.send(&match method {
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    json!({"id": id, "result": {"decision": "cancel"}})
                }
                "execCommandApproval" | "applyPatchApproval" => json!({"id": id, "result": {"decision": "abort"}}),
                _ => refusal(id),
            });
            let what = if method.is_empty() { "a tool" } else { method };
            return Err(not_allowed(&format!("asked for {what}")));
        }
        let call = params["callId"].as_str().unwrap_or_default();
        let is_new = call.is_empty() || self.calls.insert(call.to_owned());
        let lines = if is_new { lines(&params["arguments"]) } else { vec![] };
        let text = format!(
            "Dardo received {} line(s). Each one goes through its safety gate; you will see the result in the next \
             screenshot. End your turn now.",
            lines.len()
        );
        let result = json!({"success": true, "contentItems": [{"type": "inputText", "text": text}]});
        self.server.send(&json!({"id": id, "result": result}));
        Ok(lines)
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.interrupt();
        self.server.stop_listening(&self.id);
        // Otherwise Codex keeps all its pictures for as long as it runs.
        let thread = json!({"threadId": self.id});
        self.server.request_and_forget("thread/unsubscribe", &thread);
    }
}

fn check_allowed(item: &Value) -> Result<(), ModelError> {
    let kind = item["type"].as_str().unwrap_or_default();
    if ALLOWED.contains(&kind) || (kind == "dynamicToolCall" && item["tool"] == TOOL) {
        return Ok(());
    }
    Err(not_allowed(&format!("started a {kind} step")))
}

fn not_allowed(what: &str) -> ModelError {
    ModelError::other(format!(
        "Codex {what}, which Dardo does not allow; the step was stopped"
    ))
}

/// The command lines in the tool's arguments: no blank ones, and not too
/// many or too long.
fn lines(arguments: &Value) -> Vec<String> {
    let items = match &arguments["lines"] {
        Value::Array(items) => items.as_slice(),
        one => std::slice::from_ref(one),
    };
    let lines = items
        .iter()
        .filter_map(Value::as_str)
        .flat_map(|text| text.split(['\r', '\n']));
    lines
        .map(strip)
        .filter(|l| !l.is_empty())
        .map(|l| prefix(l, MAX_LINE).to_owned())
        .take(MAX_LINES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cleaned_and_capped() {
        let cases = [
            (
                json!({"lines": ["press cmd+t", " ", 3, "a\nb", "  wait 10  "]}),
                vec!["press cmd+t", "a", "b", "wait 10"],
            ),
            (json!({"lines": "done \"x\""}), vec!["done \"x\""]),
            (json!({"nope": 1}), vec![]),
            (json!(null), vec![]),
        ];
        for (arguments, expected) in cases {
            assert_eq!(lines(&arguments), expected);
        }
        assert_eq!(lines(&json!({"lines": vec!["wait 1"; 100]})).len(), MAX_LINES);
        assert_eq!(lines(&json!({"lines": ["x".repeat(5000)]}))[0].len(), MAX_LINE);
    }
}
