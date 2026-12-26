//! Ollama's own API. In the one that it shares with others nobody can say how much room
//! a model gets: it has 4,096 tokens on most computers, and what does not fit is
//! left out without a word. What Dardo tells a model is longer than that.

use std::rc::Rc;

use async_stream::try_stream;
use dardo_http::Http;
use dardo_http::image::Base64;
use dardo_kernel::config::{Access, is_loopback_url};
use dardo_kernel::model::Space;
use dardo_kernel::{Config, Frame, Model, ModelError, Role, StreamTiming, Turn};
use dardo_providers::Provider;
use futures_util::Stream;
use futures_util::future::LocalBoxFuture;
use futures_util::stream::LocalBoxStream;
use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::endpoint::{Endpoint, count, shown};
use crate::manners;
use crate::openai_compatible::space_of;
use crate::prompt::written;
use crate::thoughts::Thoughts;

const PORT: u16 = 11434;
/// In tokens: what Dardo tells it, a conversation with three screenshots, and its answer.
/// Each of them takes memory, and many computers have little.
const ROOM: u32 = 16_384;

pub struct Ollama {
    model: String,
    endpoint: Endpoint,
    space: Space,
    /// `None`: as the model does by itself.
    think: Option<Value>,
}

/// Any server at this port of this computer is Ollama, whatever they call it.
pub fn is_at(address: &str) -> bool {
    let port = Url::parse(address).ok().and_then(|url| url.port());
    is_loopback_url(address) && port == Some(PORT)
}

impl Ollama {
    pub fn new(http: &Http, provider: &Provider, model: &str, access: Access<'_>, config: &Config) -> Ollama {
        // That is where the other one is.
        let address = access.address.strip_suffix("/v1").unwrap_or(&access.address).to_owned();
        let access = Access { address, ..access };
        Ollama {
            model: model.into(),
            endpoint: Endpoint::new(http, provider, model, access, "/api/chat"),
            space: space_of(model),
            think: thinking(model, config),
        }
    }

    fn body<'a>(&'a self, messages: Vec<Said<'a>>, max_tokens: u32) -> Body<'a> {
        let thinks = self.think != Some(Value::Bool(false));
        Body {
            model: &self.model,
            messages,
            stream: true,
            think: self.think.as_ref(),
            options: Options {
                num_ctx: ROOM,
                num_predict: max_tokens + if thinks { manners::ROOM } else { 0 },
                temperature: 0.2,
            },
        }
    }

    fn ask<'a>(&'a self, turn: Turn<'a>) -> impl Stream<Item = Result<String, ModelError>> + 'a {
        let timing = turn.timing;
        try_stream! {
            let body = self.body(written(turn.messages, Said::new), turn.max_tokens);
            let mut thoughts = Thoughts::default();
            for await event in self.endpoint.events(&body, timing) {
                let event = event?;
                if let Some(error) = event["error"].as_str() {
                    Err(ModelError::other(format!("{} error: {}", self.endpoint.whose(), shown(error))))?;
                }
                let is_done = event["done"] == true;
                let mut text = thoughts.without(event["message"]["content"].as_str().unwrap_or_default());
                if is_done {
                    text += &thoughts.rest();
                }
                if !text.is_empty() {
                    timing.mark_token();
                    yield text;
                }
                if is_done {
                    ended(&event, timing);
                    return;
                }
            }
            Err(self.endpoint.broke_off(format!("{}: the stream ended too early", self.endpoint.whose())))?;
        }
    }
}

impl Model for Ollama {
    fn name(&self) -> &str {
        self.endpoint.name()
    }

    fn space(&self) -> Space {
        self.space
    }

    /// It reads the model from its disk, unless it did so in the last minutes.
    fn warm(&self) -> LocalBoxFuture<'_, Result<(), ModelError>> {
        Box::pin(async move {
            // With as much room as the requests: otherwise it would read it again for them.
            let nothing = self.body(vec![], 0);
            self.endpoint.answer(&nothing).await.map(drop)
        })
    }

    fn stream<'a>(&'a self, turn: Turn<'a>) -> LocalBoxStream<'a, Result<String, ModelError>> {
        Box::pin(self.endpoint.explained(self.ask(turn)))
    }
}

/// As the user has it in the settings: most would think for seconds before the first
/// command.
fn thinking(model: &str, config: &Config) -> Option<Value> {
    let effort = config.reasoning_effort.trim();
    if !config.ollama_thinks(model) || effort == "none" {
        return Some(false.into());
    }
    (!effort.is_empty()).then(|| effort.into())
}

fn ended(event: &Value, timing: &StreamTiming) {
    timing.truncated.set(event["done_reason"] == "length");
    count(&timing.input_tokens, event, &["prompt_eval_count"]);
    count(&timing.cached_tokens, event, &["prompt_eval_cached_count"]);
    count(&timing.output_tokens, event, &["eval_count"]);
    timing.mark_done();
}

#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    messages: Vec<Said<'a>>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    think: Option<&'a Value>,
    options: Options,
}

#[derive(Serialize)]
struct Options {
    num_ctx: u32,
    num_predict: u32,
    temperature: f64,
}

#[derive(Serialize)]
struct Said<'a> {
    role: &'static str,
    content: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<Base64<'a>>,
}

impl<'a> Said<'a> {
    fn new(role: Role, content: &'a str, images: &'a [Rc<Frame>]) -> Said<'a> {
        Said {
            role: role.as_str(),
            content,
            images: images.iter().map(|frame| Base64(frame)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::config::Think;
    use dardo_providers::Trouble;
    use serde_json::json;

    use super::*;
    use crate::testing::{counted, frame, lines, made, reply_to, sent, text_of};

    fn text(text: &str) -> Value {
        json!({"message": {"role": "assistant", "content": text}, "done": false})
    }

    fn done() -> Value {
        json!({"message": {"role": "assistant", "content": ""}, "done": true, "done_reason": "stop"})
    }

    fn at(server: &StubServer) -> Rc<dyn Model> {
        made("ollama:qwen3-vl:4b", server.url("/v1"), &[])
    }

    #[tokio::test]
    async fn a_screenshot_goes_with_room_for_all_that_was_said() {
        let last = json!({"message": {"content": ""}, "done": true, "done_reason": "length",
                          "prompt_eval_count": 7, "eval_count": 2});
        let server = StubServer::start([lines(&[text("click 1 "), text("2\n"), last])]);
        let (model, timing) = (at(&server), StreamTiming::start());
        assert_eq!((model.name(), model.space()), ("ollama:qwen3-vl:4b", Space::Norm1000));
        let pieces = reply_to(&*model, "go", &[frame(4, 2)], &timing).await.unwrap();
        assert_eq!(pieces, ["click 1 ", "2\n"]);
        assert_eq!(counted(&timing), (Some(7), None, Some(2)));
        assert!(timing.truncated.get() && timing.first_token().is_some() && timing.done().is_some());
        let request = &server.requests()[0];
        assert_eq!(request.path, "/api/chat");
        assert_eq!(
            request.json(),
            json!({
                "model": "qwen3-vl:4b",
                "messages": [
                    {"role": "system", "content": "SYS"},
                    {"role": "user", "content": "go", "images": ["/9hqcGVn"]},
                ],
                "stream": true,
                "think": false,
                "options": {"num_ctx": 16384, "num_predict": 800, "temperature": 0.2},
            })
        );
    }

    #[tokio::test]
    async fn it_is_loaded_with_the_room_that_the_requests_have() {
        let loaded = json!({"message": {"content": ""}, "done": true, "done_reason": "load"});
        let server = StubServer::start([Answer::ok(loaded.to_string())]);
        at(&server).warm().await.unwrap();
        let asked = &sent(&server)[0];
        assert_eq!(
            (&asked["messages"], &asked["options"]["num_ctx"]),
            (&json!([]), &json!(16384))
        );
        assert!(at(&StubServer::start([])).warm().await.is_err());
    }

    #[tokio::test]
    async fn what_it_thinks_is_no_part_of_the_reply() {
        let thinks = json!({"message": {"content": "", "thinking": "hm"}, "done": false});
        for pieces in [
            [thinks, text("ok"), done()],
            [text("<think>hm"), text("</think>ok"), done()],
        ] {
            let server = StubServer::start([lines(&pieces)]);
            assert_eq!(text_of(&*at(&server), &[]).await, "ok");
        }
    }

    #[tokio::test]
    async fn an_error_in_the_reply_and_an_early_end_are_none() {
        let full = json!({"error": "an error was encountered while running the model"});
        for (events, says) in [
            (
                vec![text("cl"), full],
                "Ollama error: an error was encountered while running the model",
            ),
            (vec![text("cl")], "Ollama: the stream ended too early"),
        ] {
            let server = StubServer::start([lines(&events)]);
            let e = reply_to(&*at(&server), "go", &[], &StreamTiming::start())
                .await
                .unwrap_err();
            assert_eq!(e.to_string(), says);
        }
        let gone = Answer::status(
            404,
            r#"{"error": "model \"qwen3-vl:4b\" not found, try pulling it first"}"#,
        );
        let server = StubServer::start([gone]);
        let e = reply_to(&*at(&server), "go", &[], &StreamTiming::start())
            .await
            .unwrap_err();
        assert!(matches!(e.trouble, Some(Trouble::NoModel { of: "Ollama", .. })), "{e}");
    }

    #[test]
    fn the_settings_decide_whether_it_thinks() {
        let with = |think, effort: &str| Config {
            ollama: dardo_kernel::config::Ollama { think },
            reasoning_effort: effort.into(),
            ..Config::default()
        };
        let some = || Think::Models(vec!["m".into()]);
        for (config, expected) in [
            (Config::default(), Some(json!(false))),
            (with(Think::All(false), "high"), Some(json!(false))),
            (with(Think::All(true), ""), None),
            (with(some(), " low "), Some(json!("low"))),
            (with(some(), "none"), Some(json!(false))),
        ] {
            assert_eq!(thinking("m", &config), expected);
        }
        assert_eq!(thinking("other", &with(some(), "low")), Some(json!(false)));
    }

    #[test]
    fn it_is_known_by_its_port_on_this_computer() {
        for (address, expected) in [
            ("http://127.0.0.1:11434/v1", true),
            ("http://localhost:11434", true),
            ("http://localhost:1234/v1", false),
            ("https://example.com:11434/v1", false),
        ] {
            assert_eq!(is_at(address), expected, "{address}");
        }
    }
}
