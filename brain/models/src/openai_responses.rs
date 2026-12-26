//! OpenAI's Responses API, which xAI and Microsoft speak as well.

use std::rc::Rc;

use async_stream::try_stream;
use dardo_http::Http;
use dardo_http::image::DataUrl;
use dardo_kernel::config::Access;
use dardo_kernel::{Frame, Model, ModelError, Role, StreamTiming, Turn};
use dardo_providers::Provider;
use futures_util::Stream;
use futures_util::stream::LocalBoxStream;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::endpoint::{Endpoint, count, told};
use crate::manners::{Manner, Manners};
use crate::prompt::written;

pub struct OpenAiResponses {
    model: String,
    endpoint: Endpoint,
    manners: Manners,
}

impl OpenAiResponses {
    pub fn new(http: &Http, provider: &Provider, manners: Manners, model: &str, access: Access<'_>) -> OpenAiResponses {
        OpenAiResponses {
            model: model.into(),
            endpoint: Endpoint::new(http, provider, model, access, "/responses"),
            manners,
        }
    }

    fn ask<'a>(&'a self, turn: Turn<'a>, manner: Manner) -> impl Stream<Item = Result<String, ModelError>> + 'a {
        let whose = self.endpoint.whose();
        try_stream! {
            let body = Body {
                model: &self.model,
                input: written(turn.messages, Item::new),
                stream: true,
                store: false,
                max_output_tokens: manner.max_tokens,
                rest: manner.fields,
            };
            for await event in self.endpoint.events(&body, turn.timing) {
                let event = event?;
                match event["type"].as_str().unwrap_or_default() {
                    "response.output_text.delta" => {
                        turn.timing.mark_token();
                        yield event["delta"].as_str().unwrap_or_default().into();
                    }
                    "response.completed" => {
                        ended(&event["response"], turn.timing);
                        return;
                    }
                    // As long as it may be. What it wrote until there counts.
                    "response.incomplete"
                        if event["response"]["incomplete_details"]["reason"] == "max_output_tokens" =>
                    {
                        turn.timing.truncated.set(true);
                        ended(&event["response"], turn.timing);
                        return;
                    }
                    kind @ ("error" | "response.failed" | "response.incomplete" | "response.refusal.done") => {
                        Err(ModelError::other(format!("{whose} Responses: {kind}{}", reason(&event))))?;
                    }
                    _ => {}
                }
            }
            Err(self.endpoint.broke_off(format!("{whose} Responses: the stream ended too early")))?;
        }
    }
}

impl Model for OpenAiResponses {
    fn name(&self) -> &str {
        self.endpoint.name()
    }

    fn stream<'a>(&'a self, turn: Turn<'a>) -> LocalBoxStream<'a, Result<String, ModelError>> {
        let request = move |manner| self.ask(turn, manner);
        Box::pin(self.endpoint.explained(self.manners.ask(turn.max_tokens, request)))
    }
}

fn ended(response: &Value, timing: &StreamTiming) {
    let usage = &response["usage"];
    count(&timing.input_tokens, usage, &["input_tokens"]);
    count(
        &timing.cached_tokens,
        &usage["input_tokens_details"],
        &["cached_tokens"],
    );
    count(&timing.output_tokens, usage, &["output_tokens"]);
    timing.mark_done();
}

fn reason(event: &Value) -> String {
    let response = &event["response"];
    // An `error` event is the error itself.
    let own = event["message"].is_string().then_some(event);
    [&event["error"], &response["error"], &response["incomplete_details"]]
        .into_iter()
        .chain(own)
        .find(|e| e.is_object())
        .map(|e| format!(": {}", told(e)))
        .unwrap_or_default()
}

#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    input: Vec<Item<'a>>,
    stream: bool,
    /// They keep nothing of it.
    store: bool,
    max_output_tokens: u32,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Serialize)]
struct Item<'a> {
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
    InputText { text: &'a str },
    InputImage { image_url: DataUrl<'a> },
}

impl<'a> Item<'a> {
    fn new(role: Role, text: &'a str, images: &'a [Rc<Frame>]) -> Item<'a> {
        let content = if images.is_empty() {
            Content::Text(text)
        } else {
            let text = (!text.is_empty()).then_some(Part::InputText { text });
            let images = images.iter().map(|f| Part::InputImage { image_url: DataUrl(f) });
            Content::Parts(text.into_iter().chain(images).collect())
        };
        Item {
            role: role.as_str(),
            content,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{counted, events, frame, made, reply_to, sent, text_of};
    use dardo_http::testing::{Answer, StubServer};
    use serde_json::json;

    const KEY: (&str, &str) = ("OPENAI_API_KEY", "k");

    fn at(server: &StubServer) -> Rc<dyn Model> {
        made("openai:gpt-6-luna", server.url("/v1"), &[KEY])
    }

    async fn error(answer: Answer) -> String {
        let server = StubServer::start([answer]);
        let timing = StreamTiming::start();
        let e = reply_to(&*at(&server), "go", &[], &timing).await.unwrap_err();
        assert_eq!(timing.done(), None);
        e.to_string()
    }

    #[tokio::test]
    async fn streams_a_reply_to_a_screenshot() {
        let usage = json!({"input_tokens": 7, "input_tokens_details": {"cached_tokens": 5}, "output_tokens": 2});
        let server = StubServer::start([events(&[
            json!({"type": "response.created"}),
            json!({"type": "response.output_text.delta", "delta": "click 1 "}),
            json!({"type": "response.output_text.delta", "delta": "2\n"}),
            json!({"type": "response.completed", "response": {"usage": usage}}),
        ])]);
        let (model, timing) = (at(&server), StreamTiming::start());
        assert_eq!(model.name(), "openai:gpt-6-luna");
        let pieces = reply_to(&*model, "go", &[frame(4, 2)], &timing).await.unwrap();
        assert_eq!(pieces, ["click 1 ", "2\n"]);
        assert_eq!(counted(&timing), (Some(7), Some(5), Some(2)));
        assert!(timing.first_token().is_some() && timing.done().is_some());
        let request = &server.requests()[0];
        assert_eq!(
            (request.path.as_str(), request.header("authorization")),
            ("/v1/responses", Some("Bearer k"))
        );
        let image = json!({"type": "input_image", "image_url": "data:image/jpeg;base64,/9hqcGVn"});
        assert_eq!(
            request.json(),
            json!({
                "model": "gpt-6-luna",
                "input": [
                    {"role": "system", "content": "SYS"},
                    {"role": "user", "content": [{"type": "input_text", "text": "go"}, image]},
                ],
                "stream": true,
                "store": false,
                "max_output_tokens": 800,
            })
        );
    }

    #[tokio::test]
    async fn a_reply_that_is_too_long_keeps_what_it_wrote() {
        let usage = json!({"input_tokens": 7, "input_tokens_details": {"cached_tokens": 5}, "output_tokens": 800});
        let details = json!({"reason": "max_output_tokens"});
        let server = StubServer::start([events(&[
            json!({"type": "response.output_text.delta", "delta": "click 1 2\nclick 3"}),
            json!({"type": "response.incomplete", "response": {"incomplete_details": details, "usage": usage}}),
        ])]);
        let timing = StreamTiming::start();
        let pieces = reply_to(&*at(&server), "go", &[], &timing).await.unwrap();
        assert_eq!(pieces, ["click 1 2\nclick 3"]);
        assert_eq!(counted(&timing), (Some(7), Some(5), Some(800)));
        assert!(timing.truncated.get() && timing.done().is_some());
    }

    #[tokio::test]
    async fn a_failed_reply_keeps_its_reason() {
        let failed = json!({"error": {"code": "server_error", "message": "overloaded"}});
        for (event, shown) in [
            (
                json!({"type": "response.failed", "response": failed}),
                "OpenAI Responses: response.failed: overloaded (server_error)",
            ),
            (
                json!({"type": "error", "error": {"message": "bad"}}),
                "OpenAI Responses: error: bad",
            ),
            (
                json!({"type": "error", "code": "ERR_SOMETHING", "message": "went wrong", "param": null}),
                "OpenAI Responses: error: went wrong (ERR_SOMETHING)",
            ),
            (
                json!({"type": "response.incomplete", "response": {"incomplete_details": {"reason": "content_filter"}}}),
                r#"OpenAI Responses: response.incomplete: {"reason":"content_filter"}"#,
            ),
            (
                json!({"type": "response.refusal.done"}),
                "OpenAI Responses: response.refusal.done",
            ),
            (
                json!({"type": "response.output_text.delta", "delta": "half"}),
                "OpenAI Responses: the stream ended too early",
            ),
        ] {
            assert_eq!(error(events(&[event])).await, shown);
        }
    }

    #[tokio::test]
    async fn an_http_error_keeps_the_reason_and_hides_the_key() {
        let key = format!("sk-{}", "a1B2".repeat(6));
        for (code, message, id, says) in [
            (
                401,
                format!("Incorrect API key provided: {key}"),
                "invalid_api_key",
                "HTTP 401 from 127.0.0.1: Incorrect API key provided: [redacted] (invalid_api_key)",
            ),
            (
                429,
                "Rate limit reached for requests".into(),
                "rate_limit_exceeded",
                "HTTP 429 from 127.0.0.1: Rate limit reached for requests (rate_limit_exceeded)",
            ),
        ] {
            let body = json!({"error": {"message": message, "code": id}}).to_string();
            assert_eq!(error(Answer::status(code, body)).await, says);
        }
        let page = Answer::ok("<html>login</html>").header("content-type", "text/html");
        let says = "127.0.0.1 sent no stream events (reply type text/html)";
        assert_eq!(error(page).await, says);
    }

    /// Those of OpenAI are asked for nothing, as when they were measured.
    #[tokio::test]
    async fn whoever_else_speaks_it_is_asked_to_think_as_little_as_it_can() {
        let answer = || {
            events(&[
                json!({"type": "response.output_text.delta", "delta": "wait 1"}),
                json!({"type": "response.completed", "response": {}}),
            ])
        };
        let refusal = r#"{"error": {"message": "Unsupported value: 'none' is not supported with the 'x' model."}}"#;
        let server = StubServer::start([Answer::status(400, refusal), answer(), answer(), answer()]);
        let azure = made(
            "azure:mine",
            server.url("/openai/v1"),
            &[("AZURE_OPENAI_API_KEY", "k-azure")],
        );
        for _ in 0..2 {
            assert_eq!(text_of(&*azure, &[]).await, "wait 1");
        }
        assert_eq!(server.requests()[0].header("api-key"), Some("k-azure"));
        let grok = made("grok:grok-4.7", server.url("/v1"), &[("XAI_API_KEY", "k-xai")]);
        assert_eq!(text_of(&*grok, &[]).await, "wait 1");
        assert_eq!(server.requests()[3].header("authorization"), Some("Bearer k-xai"));
        let thinks = |body: &Value| (body["reasoning"]["effort"].clone(), body["max_output_tokens"].clone());
        let low = (json!("low"), json!(2848));
        assert_eq!(
            sent(&server).iter().map(thinks).collect::<Vec<_>>(),
            [(json!("none"), json!(800)), low.clone(), low.clone(), low]
        );
    }
}
