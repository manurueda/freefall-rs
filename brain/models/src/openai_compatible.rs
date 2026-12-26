//! Chat Completions, which most speak: the servers that people run, the services
//! that serve many labs' models, and most of the labs.

use std::rc::Rc;
use std::sync::LazyLock;

use async_stream::try_stream;
use dardo_http::Http;
use dardo_http::image::DataUrl;
use dardo_kernel::config::Access;
use dardo_kernel::model::{Cause, Space};
use dardo_kernel::{Frame, Model, ModelError, Role, StreamTiming, Turn};
use dardo_providers::{Chat, Picture, Provider};
use futures_util::Stream;
use futures_util::stream::LocalBoxStream;
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::endpoint::{Endpoint, count, shown, told};
use crate::manners::{Manner, Manners};
use crate::prompt;
use crate::thoughts::Thoughts;

pub struct OpenAiCompatible {
    model: String,
    endpoint: Endpoint,
    space: Space,
    picture: Picture,
    manners: Manners,
}

impl OpenAiCompatible {
    pub fn new(
        http: &Http,
        provider: &Provider,
        chat: &Chat,
        manners: Manners,
        model: &str,
        access: Access<'_>,
    ) -> OpenAiCompatible {
        let endpoint = Endpoint::new(http, provider, model, access, "/chat/completions");
        OpenAiCompatible {
            model: model.into(),
            endpoint: match chat.header {
                Some((name, value)) => endpoint.header(name, value),
                None => endpoint,
            },
            space: if chat.on_grid { Space::Norm1000 } else { space_of(model) },
            picture: chat.picture,
            manners,
        }
    }

    fn ask<'a>(&'a self, turn: Turn<'a>, manner: Manner) -> impl Stream<Item = Result<String, ModelError>> + 'a {
        let timing = turn.timing;
        try_stream! {
            let mark = manner.mark().cloned();
            let body = Body {
                model: &self.model,
                messages: prompt::written(turn.messages, |role, text, images| {
                    ChatMessage::new(role, text, images, self.picture, mark.as_ref())
                }),
                stream: true,
                rest: rest(manner),
            };
            let mut thoughts = Thoughts::default();
            for await event in self.endpoint.events(&body, timing) {
                let event = event?;
                if !event["error"].is_null() {
                    Err(self.refused(&event["error"]))?;
                }
                for choice in event["choices"].as_array().into_iter().flatten() {
                    let text = thoughts.without(&written(&choice["delta"]["content"]));
                    if !text.is_empty() {
                        timing.mark_token();
                        yield text;
                    }
                    if choice["finish_reason"] == "length" {
                        timing.truncated.set(true);
                    }
                }
                count_all(&event["usage"], timing);
            }
            let held = thoughts.rest();
            if !held.is_empty() {
                timing.mark_token();
                yield held;
            }
            timing.mark_done();
        }
    }

    /// An error in the middle of the reply. Some have no words, only a number, which
    /// is the one that HTTP would have.
    fn refused(&self, error: &Value) -> ModelError {
        let message = error.as_str().or(error["message"].as_str());
        let said = message
            .filter(|said| !said.is_empty())
            .map_or_else(|| told(error), shown);
        let cause = match error["code"].as_u64() {
            Some(code @ 400..=599) => Cause::Status {
                code: code as u16,
                retry_after: None,
            },
            _ => Cause::Other,
        };
        ModelError::new(cause, format!("{} error: {said}", self.endpoint.whose()))
    }
}

impl Model for OpenAiCompatible {
    fn name(&self) -> &str {
        self.endpoint.name()
    }

    fn space(&self) -> Space {
        self.space
    }

    fn stream<'a>(&'a self, turn: Turn<'a>) -> LocalBoxStream<'a, Result<String, ModelError>> {
        let request = move |manner| self.ask(turn, manner);
        Box::pin(self.endpoint.explained(self.manners.ask(turn.max_tokens, request)))
    }
}

fn count_all(usage: &Value, timing: &StreamTiming) {
    count(&timing.input_tokens, usage, &["prompt_tokens"]);
    count(
        &timing.cached_tokens,
        &usage["prompt_tokens_details"],
        &["cached_tokens"],
    );
    count(&timing.output_tokens, usage, &["completion_tokens"]);
}

/// The text of a piece of the reply. Mistral sends a list while a model thinks,
/// with what it thinks beside what it writes.
fn written(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.into();
    }
    let parts = content.as_array().into_iter().flatten();
    let texts = parts.filter(|part| part["type"] == "text");
    texts.filter_map(|part| part["text"].as_str()).collect()
}

/// What goes with the messages, under the names that this service has for it.
fn rest(manner: Manner) -> Map<String, Value> {
    let mut rest = manner.fields;
    rest.insert(manner.longest.into(), manner.max_tokens.into());
    if manner.temperature {
        rest.insert("temperature".into(), json!(0.2));
    }
    if manner.usage {
        rest.insert("stream_options".into(), json!({"include_usage": true}));
    }
    rest
}

#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    stream: bool,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'static str,
    content: Content<'a>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Content<'a> {
    Text(&'a str),
    Parts(Vec<Part<'a>>),
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Part<'a> {
    ImageUrl {
        image_url: ImageUrl<'a>,
    },
    Text {
        text: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        cache_control: Option<&'a Value>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum ImageUrl<'a> {
    Object { url: DataUrl<'a> },
    Whole { url: DataUrl<'a>, detail: &'static str },
    Text(DataUrl<'a>),
}

impl<'a> ImageUrl<'a> {
    fn new(frame: &'a Frame, picture: Picture) -> ImageUrl<'a> {
        let url = DataUrl(frame);
        match picture {
            Picture::Object => ImageUrl::Object { url },
            Picture::Whole => ImageUrl::Whole { url, detail: "high" },
            Picture::Text => ImageUrl::Text(url),
        }
    }
}

impl<'a> ChatMessage<'a> {
    /// `mark`: for the instructions.
    fn new(
        role: Role,
        text: &'a str,
        images: &'a [Rc<Frame>],
        picture: Picture,
        mark: Option<&'a Value>,
    ) -> ChatMessage<'a> {
        let cache_control = mark.filter(|_| role == Role::System);
        let content = if images.is_empty() && cache_control.is_none() {
            Content::Text(text)
        } else {
            let images = images.iter().map(|frame| Part::ImageUrl {
                image_url: ImageUrl::new(frame, picture),
            });
            let text = (!text.is_empty()).then_some(Part::Text { text, cache_control });
            Content::Parts(images.chain(text).collect())
        };
        ChatMessage {
            role: role.as_str(),
            content,
        }
    }
}

/// Models that point on the grid whoever serves them, as their makers say:
/// Gemini, Gemma 4, Qwen3-VL, Qwen3.5 to 3.8, Holo3 and 4, which are made from
/// those, and Meta's Muse. DeepSeek's lands on the target there, and often misses
/// when it is asked for pixels; no two write its name alike. Qwen2.5-VL uses pixels.
pub fn space_of(model: &str) -> Space {
    static ON_GRID: LazyLock<Regex> = LazyLock::new(|| {
        let families = r"qwen3-vl|qwen-?3\.[5-8]|gemma-?4|holo-?[34](\.\d+)?|muse-[a-z]+";
        Regex::new(&format!(r"gemini|deepseek|(^|/)({families})($|[:-][^/]*$)")).expect("a constant")
    });
    if ON_GRID.is_match(&model.to_lowercase()) {
        Space::Norm1000
    } else {
        Space::Pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{counted, events, frame, made, reply_to, sent, text_of};
    use dardo_http::testing::{Answer, StubServer};
    use dardo_providers::{Trouble, Where};

    fn at(server: &StubServer) -> Rc<dyn Model> {
        made("lmstudio:qwen", server.url("/v1"), &[])
    }

    fn openrouter(server: &StubServer) -> Rc<dyn Model> {
        let key = ("OPENROUTER_API_KEY", "o");
        made("openrouter:google/gemini-3.8-flash", server.url("/api/v1"), &[key])
    }

    fn text(text: &str) -> Value {
        json!({"choices": [{"delta": {"content": text}}]})
    }

    #[tokio::test]
    async fn streams_a_reply_to_a_screenshot() {
        let usage = json!({"prompt_tokens": 7, "prompt_tokens_details": {"cached_tokens": 5}, "completion_tokens": 2});
        let server = StubServer::start([events(&[
            json!({"choices": [{"delta": {"role": "assistant", "content": null, "reasoning_content": "hidden"}}]}),
            text("click 1 "),
            json!({"choices": [{"delta": {"content": "2\n"}, "finish_reason": "length"}], "usage": null, "error": null}),
            json!({"choices": [], "usage": usage}),
        ])]);
        let (model, timing) = (at(&server), StreamTiming::start());
        let pieces = reply_to(&*model, "go", &[frame(4, 2)], &timing).await.unwrap();
        assert_eq!(pieces, ["click 1 ", "2\n"]);
        assert_eq!(counted(&timing), (Some(7), Some(5), Some(2)));
        assert!(timing.truncated.get() && timing.first_token().is_some() && timing.done().is_some());
        let request = &server.requests()[0];
        assert_eq!(
            (request.path.as_str(), request.header("authorization")),
            ("/v1/chat/completions", None)
        );
        let image = json!({"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,/9hqcGVn"}});
        assert_eq!(
            request.json(),
            json!({
                "model": "qwen",
                "messages": [
                    {"role": "system", "content": "SYS"},
                    {"role": "user", "content": [image, {"type": "text", "text": "go"}]},
                ],
                "stream": true,
                "max_tokens": 2848,
                "reasoning_effort": "none",
                "temperature": 0.2,
                "stream_options": {"include_usage": true},
            })
        );
    }

    #[tokio::test]
    async fn an_error_in_the_reply_is_shown_without_keys() {
        for (error, shown) in [
            (
                json!({"message": "XML syntax error on line 3"}),
                "LM Studio error: XML syntax error on line 3",
            ),
            (json!("plain words"), "LM Studio error: plain words"),
            // One of no known shape.
            (
                json!({"message": "bad key q8Zr2Lx9Wm4Tb7Vn3Kc6Yd1"}),
                "LM Studio error: bad key [redacted]",
            ),
            (
                json!("x ".repeat(200)),
                &format!("LM Studio error: {}", "x ".repeat(100)),
            ),
            (json!({"code": 1500}), r#"LM Studio error: {"code":1500}"#),
        ] {
            let server = StubServer::start([events(&[json!({"error": error})])]);
            let e = reply_to(&*at(&server), "go", &[], &StreamTiming::start())
                .await
                .unwrap_err();
            assert_eq!(e.to_string(), shown);
        }
    }

    /// It is worth one more try, as the same number of HTTP is.
    #[tokio::test]
    async fn a_number_in_the_reply_is_that_of_http() {
        let of = "LM Studio";
        for (error, delay, trouble) in [
            (json!({"code": 500}), Some(1.0), Some(Trouble::Busy { of })),
            (
                json!({"message": "", "type": "overloaded", "code": 529}),
                Some(1.0),
                Some(Trouble::Busy { of }),
            ),
            (
                json!({"message": "Insufficient credits", "code": 402}),
                None,
                Some(Trouble::NoMoney { of }),
            ),
            (json!({"message": "went wrong", "code": 1500}), None, None),
        ] {
            let server = StubServer::start([events(&[json!({"error": error})])]);
            let e = reply_to(&*at(&server), "go", &[], &StreamTiming::start())
                .await
                .unwrap_err();
            assert_eq!((e.blip_delay(), &e.trouble), (delay, &trouble), "{e}");
        }
    }

    #[tokio::test]
    async fn a_model_the_server_does_not_have_is_named() {
        let server = StubServer::start([Answer::status(
            404,
            r#"{"error": {"message": "model gone"}, "user_id": "u1"}"#,
        )]);
        let e = reply_to(&*at(&server), "go", &[], &StreamTiming::start())
            .await
            .unwrap_err();
        let no_model = Trouble::NoModel {
            of: "LM Studio",
            id: "lmstudio",
            model: "qwen".into(),
            choose_in: Where::Terminal,
        };
        assert_eq!(e.trouble, Some(no_model));
        assert_eq!(e.to_string(), "HTTP 404 from 127.0.0.1: model gone");
    }

    /// Whoever gives an address of their own reads what is wrong with it.
    #[tokio::test]
    async fn a_server_that_is_no_model_is_told_from_one_that_is_not_there() {
        let page = || Answer::ok("<html>hello</html>").header("content-type", "text/html");
        let no_model = "answers at URL, but not as a model does. Is /v1 missing at the end?";
        for (answers, says) in [
            (vec![], "does not answer at URL. Is it running?"),
            (vec![page()], no_model),
            (vec![Answer::status(404, "404 page not found")], no_model),
            (
                vec![Answer::status(302, "").header("location", "https://example.org/")],
                no_model,
            ),
            (
                vec![Answer::status(401, r#"{"detail": "Unauthorized"}"#)],
                "needs a key. Type “dardo key openai-compatible” in a terminal, then start Dardo again.",
            ),
        ] {
            let server = StubServer::start(answers);
            let model = made("openai-compatible:m", server.url("/api"), &[]);
            let e = reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap_err();
            let says = says.replace("URL", &server.url("/api"));
            assert_eq!(e.trouble.unwrap().to_string(), format!("OpenAI-compatible {says}"));
        }
    }

    /// As their pages say it.
    #[tokio::test]
    async fn everybody_is_asked_as_they_take_it() {
        let (mild, usage) = (json!(0.2), json!({"include_usage": true}));
        for (spec, variable, rest) in [
            (
                "deepseek:m",
                "DEEPSEEK_API_KEY",
                json!({"max_tokens": 800, "temperature": mild, "stream_options": usage,
                       "thinking": {"type": "disabled"}}),
            ),
            (
                "vercel:m",
                "AI_GATEWAY_API_KEY",
                json!({"max_tokens": 800, "temperature": mild, "stream_options": usage,
                       "providerOptions": {"gateway": {"caching": "auto"}}}),
            ),
            (
                "mistral:m",
                "MISTRAL_API_KEY",
                json!({"max_tokens": 2848, "temperature": mild, "reasoning_effort": "low",
                       "prompt_cache_key": "dardo"}),
            ),
            (
                "kimi:m",
                "MOONSHOT_API_KEY",
                json!({"max_tokens": 2848, "stream_options": usage, "reasoning_effort": "low"}),
            ),
            (
                "minimax:m",
                "MINIMAX_API_KEY",
                json!({"max_completion_tokens": 2848, "stream_options": usage, "reasoning_effort": "low"}),
            ),
            (
                "alibaba:m",
                "DASHSCOPE_API_KEY",
                json!({"max_tokens": 800, "temperature": mild, "stream_options": usage, "enable_thinking": false}),
            ),
        ] {
            let server = StubServer::start([events(&[text("ok")])]);
            assert_eq!(
                text_of(&*made(spec, server.url("/v1"), &[(variable, "k")]), &[]).await,
                "ok"
            );
            let request = &server.requests()[0];
            assert_eq!(request.header("authorization"), Some("Bearer k"), "{spec}");
            let mut body = request.json();
            for common in ["model", "messages", "stream"] {
                body.as_object_mut().unwrap().remove(common);
            }
            assert_eq!(body, rest, "{spec}");
        }
    }

    #[tokio::test]
    async fn the_instructions_of_claude_are_marked_to_be_kept() {
        let mark = json!({"type": "ephemeral"});
        let marked = json!([{"type": "text", "text": "SYS", "cache_control": mark}]);
        for (model, instructions, all) in [
            ("anthropic/claude-haiku-5.5", marked, mark),
            ("google/gemini-3.8-flash", json!("SYS"), Value::Null),
        ] {
            let server = StubServer::start([events(&[text("ok")])]);
            let key = ("OPENROUTER_API_KEY", "o");
            let model = made(&format!("openrouter:{model}"), server.url("/api/v1"), &[key]);
            text_of(&*model, &[]).await;
            let sent = &sent(&server)[0];
            assert_eq!(
                (&sent["messages"][0]["content"], &sent["cache_control"]),
                (&instructions, &all)
            );
            assert_eq!(sent["messages"][1]["content"], "go");
        }
    }

    #[tokio::test]
    async fn a_picture_goes_as_each_one_reads_it() {
        let data = "data:image/jpeg;base64,/9hqcGVn";
        for (spec, variable, image) in [
            ("groq:m", "GROQ_API_KEY", json!({"url": data})),
            ("mistral:m", "MISTRAL_API_KEY", json!(data)),
            ("stepfun:m", "STEP_API_KEY", json!({"url": data, "detail": "high"})),
        ] {
            let server = StubServer::start([events(&[text("ok")])]);
            let model = made(spec, server.url("/v1"), &[(variable, "k")]);
            text_of(&*model, &[frame(4, 2)]).await;
            let sent = &sent(&server)[0]["messages"][1]["content"][0];
            assert_eq!(*sent, json!({"type": "image_url", "image_url": image}), "{spec}");
        }
    }

    #[tokio::test]
    async fn what_a_model_thinks_is_no_part_of_the_reply() {
        let list = |parts: Value| json!({"choices": [{"delta": {"content": parts}}]});
        for pieces in [
            // Mistral.
            [
                list(json!([{"type": "thinking", "thinking": [{"type": "text", "text": "hm"}]}])),
                list(json!([{"type": "text", "text": "wait "}, {"type": "text", "text": "1"}])),
            ],
            // A server that does not take them apart.
            [text("<think>click 1 2</th"), text("ink>wait 1")],
        ] {
            let server = StubServer::start([events(&pieces)]);
            assert_eq!(text_of(&*at(&server), &[]).await, "wait 1");
        }
    }

    #[tokio::test]
    async fn openrouter_is_asked_without_reasoning() {
        let server = StubServer::start([events(&[text("click 1 2")])]);
        assert_eq!(text_of(&*openrouter(&server), &[]).await, "click 1 2");
        let request = &server.requests()[0];
        assert_eq!(
            (request.header("authorization"), request.header("x-openrouter-title")),
            (Some("Bearer o"), Some("Dardo"))
        );
        let body = request.json();
        assert_eq!(
            (&body["reasoning"], &body["max_tokens"]),
            (&json!({"enabled": false}), &json!(800))
        );
    }

    const MANDATORY: &str =
        r#"{"error": {"message": "Reasoning is mandatory for this endpoint and cannot be disabled.", "code": 400}}"#;

    #[tokio::test]
    async fn a_model_that_must_reason_is_asked_again_with_room_for_it() {
        let answer = || events(&[text("click 1 2")]);
        let server = StubServer::start([Answer::status(400, MANDATORY), answer(), answer()]);
        let model = openrouter(&server);
        for _ in 0..2 {
            assert_eq!(text_of(&*model, &[]).await, "click 1 2");
        }
        let asked: Vec<_> = sent(&server)
            .iter()
            .map(|b| (b["reasoning"].clone(), b["max_tokens"].clone()))
            .collect();
        let low = (json!({"effort": "low", "exclude": true}), json!(2848));
        assert_eq!(asked, [(json!({"enabled": false}), json!(800)), low.clone(), low]);
    }

    #[tokio::test]
    async fn any_other_refusal_ends_the_turn() {
        for answers in [
            vec![Answer::status(
                400,
                r#"{"error": {"message": "max_tokens is too large"}}"#,
            )],
            vec![Answer::status(500, MANDATORY)],
            vec![Answer::status(400, MANDATORY), Answer::status(400, MANDATORY)],
        ] {
            let (asked, server) = (answers.len(), StubServer::start(answers));
            assert!(
                reply_to(&*openrouter(&server), "go", &[], &StreamTiming::start())
                    .await
                    .is_err()
            );
            assert_eq!(sent(&server).len(), asked);
        }
    }

    /// Nobody knows it: what it refuses is left out, one after the other.
    #[tokio::test]
    async fn a_server_of_the_users_is_asked_until_it_takes_it() {
        let refusal = |said: &str| Answer::status(400, json!({"error": {"message": said}}).to_string());
        let server = StubServer::start([
            refusal("Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens' instead."),
            refusal("temperature: only the default (1) is supported"),
            refusal("Unrecognized request argument supplied: stream_options"),
            events(&[text("wait 1")]),
            events(&[text("wait 1")]),
        ]);
        let model = made("openai-compatible:mine", server.url("/v1"), &[]);
        for _ in 0..2 {
            assert_eq!(text_of(&*model, &[]).await, "wait 1");
        }
        let sent = sent(&server);
        let mut last = sent[3].clone();
        assert_eq!((sent.len(), &sent[4]), (5, &last));
        last.as_object_mut().unwrap().remove("messages");
        assert_eq!(
            last,
            json!({"model": "mine", "stream": true, "max_completion_tokens": 2848})
        );
    }

    #[test]
    fn some_models_point_on_the_grid_whoever_serves_them() {
        let grid = "qwen3.5:4b qwen3.5:9b-q4_K_M Qwen/Qwen3.5-9B qwen3.5 qwen/qwen3-vl-8b qwen3.6:27b \
                    qwen/qwen3.7-plus Qwen/Qwen3.8-27B ahmadwaqar/holo-3.1:4b-q4 Hcompany/Holo3.1-4B holo3 \
                    Hcompany/Holo4-27B gemma4:e4b google/gemma-4-26b-a4b-it google/gemini-3.1-flash-lite \
                    qwen-3.8-27b @cf/qwen/qwen3.8-27b holo4-35b-a3b meta/muse-ember-1.1 muse-glimmer:12b \
                    deepseek/deepseek-v4.1-flash-1214 deepseek41-flash-20261214 deepseekv4.1-flash-1214";
        for model in grid.split_whitespace() {
            assert_eq!(space_of(model), Space::Norm1000, "{model}");
        }
        for model in "qwen2.5vl:7b qwen3:4b qwen3.50-fake qwen4 holo1.5:7b holonet gemma3:4b openai/gpt-5 qwen3.5/other"
            .split_whitespace()
        {
            assert_eq!(space_of(model), Space::Pixels, "{model}");
        }
    }
}
