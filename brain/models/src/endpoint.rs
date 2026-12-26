//! A model behind an address: one POST per turn, the reply as events.

use std::cell::Cell;

use async_stream::try_stream;
use dardo_http::{Http, HttpError, Problem, Request, bearer, error_text};
use dardo_kernel::config::Access;
use dardo_kernel::model::Cause;
use dardo_kernel::redact::redact_provider_text;
use dardo_kernel::{ModelError, StreamTiming};
use dardo_providers::{Provider, Trouble, Where};
use dardo_text::text::prefix;
use futures_util::{Stream, TryStreamExt};
use serde::Serialize;
use serde_json::Value;

use crate::meant::Meant;

/// So much of an error in the middle of a reply is shown.
const MAX_ERROR: usize = 200;

pub struct Endpoint {
    http: Http,
    provider: Provider,
    model: String,
    /// The model as the settings name it, `vendor:model`.
    name: String,
    address: String,
    url: String,
    headers: Vec<(&'static str, String)>,
    has_key: bool,
    /// The service needs one, so it is not asked.
    no_key: Option<ModelError>,
    choose_in: Where,
}

impl Endpoint {
    /// `path`: where the protocol asks a model, after the address of whoever
    /// speaks it.
    pub fn new(http: &Http, provider: &Provider, model: &str, access: Access<'_>, path: &str) -> Endpoint {
        let choose_in = access.choose_in;
        let (key, no_key) = match access.key {
            Ok(key) => (key, None),
            Err(missing) => {
                let e = ModelError::other(missing.to_string());
                (None, Some(e.means(missing.trouble(choose_in))))
            }
        };
        Endpoint {
            http: http.clone(),
            provider: *provider,
            model: model.into(),
            name: format!("{}:{model}", provider.id),
            url: format!("{}{path}", access.address),
            address: access.address,
            headers: key.map(|key| key_header(provider, key)).into_iter().collect(),
            has_key: key.is_some(),
            no_key,
            choose_in,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Who answers, as people know them.
    pub fn whose(&self) -> &'static str {
        self.provider.name
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Endpoint {
        self.headers.push((name, value.into()));
        self
    }

    pub fn events<'a, P: Serialize>(
        &'a self,
        payload: &'a P,
        timing: &'a StreamTiming,
    ) -> impl Stream<Item = Result<Value, ModelError>> + 'a {
        try_stream! {
            if let Some(e) = &self.no_key {
                Err(e.clone())?;
            }
            let request = Request { url: &self.url, headers: &self.headers, payload, timeout: None };
            for await event in self.http.events(request, timing) {
                yield event.map_err(|e| self.failed(e))?;
            }
        }
    }

    /// The whole answer at once.
    pub async fn answer<P: Serialize>(&self, payload: &P) -> Result<Value, ModelError> {
        if let Some(e) = &self.no_key {
            return Err(e.clone());
        }
        let request = Request {
            url: &self.url,
            headers: &self.headers,
            payload,
            timeout: None,
        };
        self.http.post_json(request).await.map_err(|e| self.failed(e))
    }

    /// Of a reply that ended before they said that it was over.
    pub fn broke_off(&self, message: impl AsRef<str>) -> ModelError {
        ModelError::other(message).means(Trouble::BrokeOff { of: self.whose() })
    }

    /// With what is known of it besides its words.
    fn failed(&self, e: HttpError) -> ModelError {
        let trouble = match e.problem {
            Problem::Unreachable => Some(self.provider.away(&self.address)),
            // A page of a website, or a list of something.
            Problem::Unusable if self.is_where_they_say() => Some(self.bad_address()),
            _ => None,
        };
        let e = ModelError::from(e);
        match trouble {
            Some(trouble) => e.means(trouble),
            None => e,
        }
    }

    /// The user said the address. Where everybody finds somebody, it is right.
    fn is_where_they_say(&self) -> bool {
        self.provider.is_their_own() || self.provider.address() != Some(&*self.address)
    }

    /// A reply whose error says what stands in the way, where that is known. Whatever is
    /// asked another way after an error has to be inside.
    pub fn explained<'a, T>(
        &'a self,
        reply: impl Stream<Item = Result<T, ModelError>> + 'a,
    ) -> impl Stream<Item = Result<T, ModelError>> + 'a {
        reply.map_err(move |e| self.explain(e))
    }

    fn explain(&self, e: ModelError) -> ModelError {
        // That a reply made no sense to the server is nobody's setting.
        if e.trouble.is_some() || e.unreadable_reply() {
            return e;
        }
        let (code, wait) = match e.cause {
            Cause::Status { code, retry_after } => (Some(code), retry_after),
            Cause::Other => (None, None),
            Cause::Network | Cause::TimedOut | Cause::Refused => return e,
        };
        match Meant::of(code, without_server(&e.to_string())) {
            Some(meant) => e.means(self.trouble(meant, wait)),
            None => e,
        }
    }

    /// `wait`: seconds until they answer again, if they said it.
    fn trouble(&self, meant: Meant, wait: Option<f64>) -> Trouble {
        match meant {
            Meant::Key if !self.has_key => self.provider.no_key(self.choose_in),
            Meant::Limit => Trouble::NoMore {
                of: self.provider.name,
                wait: wait.map(|seconds| seconds.ceil() as u64),
            },
            Meant::Address if self.is_where_they_say() => self.bad_address(),
            _ => meant.trouble(&self.provider, &self.model, self.choose_in),
        }
    }

    fn bad_address(&self) -> Trouble {
        Trouble::BadAddress {
            of: self.provider.name,
            address: self.address.clone(),
        }
    }
}

/// How a key goes to a provider.
pub fn key_header(provider: &Provider, key: &str) -> (&'static str, String) {
    match provider.key.and_then(|key| key.header) {
        Some(own) => (own, key.to_owned()),
        None => ("authorization", bearer(key)),
    }
}

/// What was said in "HTTP 401 from api.example: no key", without the name of the
/// server, which can be any word.
pub fn without_server(error: &str) -> &str {
    error.split_once(": ").map_or(error, |(_, said)| said)
}

/// What a service says of an error in the middle of a reply. It is scrubbed
/// before it is cut, so a key is never left half visible.
pub fn shown(error: &str) -> String {
    prefix(&redact_provider_text(error), MAX_ERROR).to_owned()
}

/// The same of an error that comes as JSON: its message and its code, or all
/// there is when it has none.
pub fn told(error: &Value) -> String {
    prefix(&error_text(error.to_string().as_bytes()), MAX_ERROR).to_owned()
}

/// Keeps a token count when `usage` has one. Some services tell it in parts.
pub fn count(tokens: &Cell<Option<u64>>, usage: &Value, parts: &[&str]) {
    let parts = parts.iter().filter_map(|part| usage[part].as_u64());
    if let Some(all) = parts.reduce(u64::saturating_add) {
        tokens.set(Some(all));
    }
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::StubServer;
    use dardo_providers::find;
    use serde_json::json;

    use super::*;
    use crate::testing::{events, lines, made, reply_to};

    /// Of each protocol that says when a reply is over.
    #[tokio::test]
    async fn a_reply_without_its_end_has_broken_off() {
        let delta = json!({"type": "text_delta", "text": "wait"});
        for (spec, key, of, half) in [
            (
                "anthropic:m",
                "ANTHROPIC_API_KEY",
                "Anthropic",
                events(&[json!({"type": "content_block_delta", "delta": delta})]),
            ),
            (
                "openai:m",
                "OPENAI_API_KEY",
                "OpenAI",
                events(&[json!({"type": "response.output_text.delta", "delta": "wait"})]),
            ),
            (
                "ollama:m",
                "OLLAMA_API_KEY",
                "Ollama",
                lines(&[json!({"message": {"content": "wait"}, "done": false})]),
            ),
        ] {
            let server = StubServer::start([half]);
            let model = made(spec, server.url("/v1"), &[(key, "k")]);
            let e = reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap_err();
            assert_eq!(e.trouble, Some(Trouble::BrokeOff { of }), "{e}");
            assert_eq!(e.cause, Cause::Other, "nobody asks again by itself");
        }
    }

    /// Everybody finds a service at its own address, so there it is the model.
    #[test]
    fn only_who_said_an_address_hears_that_it_is_wrong() {
        let groq = |address: Option<&str>| {
            let provider = find("groq").unwrap();
            let access = Access {
                address: address.or(provider.address()).unwrap().into(),
                key: Ok(Some("k")),
                choose_in: Where::Here,
            };
            Endpoint::new(&Http::new(), provider, "m", access, "/chat/completions")
        };
        let trouble = |address, e: HttpError| {
            let groq = groq(address);
            groq.explain(groq.failed(e)).trouble
        };
        let status = Problem::Status {
            code: 404,
            retry_after: None,
        };
        let gone = || HttpError::new(status, "HTTP 404 from there: 404 page not found");
        let page = || HttpError::new(Problem::Unusable, "there sent no stream events");
        let address = "https://proxy.example/groq";
        let bad = Trouble::BadAddress {
            of: "Groq",
            address: address.into(),
        };
        let no_model = Trouble::NoModel {
            of: "Groq",
            id: "groq",
            model: "m".into(),
            choose_in: Where::Here,
        };
        assert_eq!(trouble(None, gone()), Some(no_model));
        assert_eq!(trouble(Some(address), gone()), Some(bad.clone()));
        assert_eq!(trouble(None, page()), None, "a network in between");
        assert_eq!(trouble(Some(address), page()), Some(bad));
        let away = HttpError::new(Problem::Unreachable, "there could not be reached");
        let connection = Trouble::Unreached { of: "Groq" };
        assert_eq!(trouble(Some(address), away), Some(connection));
    }

    #[test]
    fn how_long_to_wait_is_in_whole_seconds() {
        let provider = find("groq").unwrap();
        let access = Access {
            address: provider.address().unwrap().into(),
            key: Ok(Some("k")),
            choose_in: Where::Here,
        };
        let groq = Endpoint::new(&Http::new(), provider, "m", access, "/chat/completions");
        for (retry_after, wait) in [(Some(61.2), Some(62)), (Some(0.0), Some(0)), (None, None)] {
            let e = groq.explain(ModelError::status(429, retry_after, "HTTP 429 from there: slow down"));
            assert_eq!(e.trouble, Some(Trouble::NoMore { of: "Groq", wait }));
        }
    }

    #[test]
    fn a_key_where_an_error_is_cut_is_not_left_half_visible() {
        let before = "x ".repeat(95);
        let error = format!("{before}q8Zr2Lx9Wm4Tb7Vn3Kc6Yd1 is no key");
        assert_eq!(shown(&error), format!("{before}[redacted]"));
    }
}
