//! How a service takes a request. No two take quite the same, and of a server of
//! the user's nobody knows. What it refuses is asked another way or left out, and
//! from then on.

use std::cell::Cell;

use async_stream::try_stream;
use dardo_kernel::ModelError;
use dardo_kernel::model::Cause;
use dardo_providers::{Keeps, Provider, Speaks};
use futures_util::Stream;
use serde_json::{Map, Value};

use crate::thinking::{Way, fields};

/// What a model may spend on thinking on top of the turn's own tokens. It
/// counts against the longest reply: without it a short turn can spend everything
/// thinking and return no command. Billed only when used.
pub const ROOM: u32 = 2048;

/// The two names that services have for the longest reply.
const LONGEST: &str = "max_tokens";
const LONGEST_NOW: &str = "max_completion_tokens";

pub struct Manners {
    /// To ask for little thinking. None: nothing is said of it.
    ways: Vec<Way>,
    /// Asks it to keep what it read. Nothing: nobody has to.
    keeps: Map<String, Value>,
    takes: Cell<Takes>,
}

/// What it takes, as far as anybody knows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Takes {
    /// The first of the ways that it did not refuse.
    way: usize,
    temperature: bool,
    usage: bool,
    longest: &'static str,
    keeps: bool,
}

/// One request, in the manner of a service.
pub struct Manner {
    /// Goes on top of it: to think little, and to keep what it reads.
    pub fields: Map<String, Value>,
    /// It may be told one.
    pub temperature: bool,
    /// It may be asked how much the reply used.
    pub usage: bool,
    /// Its name for `max_tokens`.
    pub longest: &'static str,
    pub max_tokens: u32,
}

impl Manners {
    /// Of a model of `provider`, which can be asked for little thinking in these `ways`.
    pub fn new(provider: &Provider, model: &str, ways: Vec<Way>) -> Manners {
        // Only Chat Completions is not the same everywhere.
        let (temperature, usage, longest) = match provider.speaks {
            Speaks::Chat(chat) => (chat.temperature, chat.usage, chat.longest),
            _ => (false, false, LONGEST_NOW),
        };
        let takes = Takes {
            way: 0,
            temperature,
            usage,
            longest,
            keeps: true,
        };
        let keeps = match provider.keeps {
            Keeps::Asked(ask) if model.to_lowercase().contains(ask.of) => fields(ask.fields),
            _ => Map::new(),
        };
        Manners {
            ways,
            keeps,
            takes: takes.into(),
        }
    }

    /// `request` asks the model once, in the manner that it is given.
    pub fn ask<'a, S>(
        &'a self,
        max_tokens: u32,
        request: impl Fn(Manner) -> S + 'a,
    ) -> impl Stream<Item = Result<String, ModelError>> + 'a
    where
        S: Stream<Item = Result<String, ModelError>> + 'a,
    {
        try_stream! {
            let mut has_text = false;
            loop {
                let takes = self.takes.get();
                let mut instead = None;
                for await piece in request(self.manner(takes, max_tokens)) {
                    match piece {
                        Err(e) => {
                            // Nothing is said twice.
                            instead = self.after(takes, &e).filter(|_| !has_text);
                            if instead.is_none() {
                                Err(e)?;
                            }
                        }
                        Ok(text) => {
                            has_text = true;
                            yield text;
                        }
                    }
                }
                let Some(instead) = instead else { break };
                self.takes.set(instead);
            }
        }
    }

    fn manner(&self, takes: Takes, max_tokens: u32) -> Manner {
        let way = self.ways.get(takes.way);
        let room = if way.is_some_and(|way| way.thinks) { ROOM } else { 0 };
        let mut fields = way.map(|way| way.fields.clone()).unwrap_or_default();
        if takes.keeps {
            fields.extend(self.keeps.clone());
        }
        Manner {
            fields,
            temperature: takes.temperature,
            usage: takes.usage,
            longest: takes.longest,
            max_tokens: max_tokens + room,
        }
    }

    /// What is left to try after an error. `None`: it is about something else.
    /// Each step takes something away, so there is an end to it.
    fn after(&self, takes: Takes, e: &ModelError) -> Option<Takes> {
        if !matches!(e.cause, Cause::Status { code: 400 | 422, .. }) {
            return None;
        }
        let said = e.to_string().to_lowercase();
        let names = |words: &[&str]| words.iter().any(|word| said.contains(word));
        let has = |fields: &Map<String, Value>| fields.keys().any(|field| said.contains(&field.to_lowercase()));
        if takes.temperature && names(&["temperature"]) {
            return Some(Takes {
                temperature: false,
                ..takes
            });
        }
        if takes.usage && names(&["stream_options", "include_usage"]) {
            return Some(Takes { usage: false, ..takes });
        }
        if takes.longest == LONGEST && names(&[LONGEST_NOW]) {
            return Some(Takes {
                longest: LONGEST_NOW,
                ..takes
            });
        }
        if takes.keeps && has(&self.keeps) {
            return Some(Takes { keeps: false, ..takes });
        }
        // OpenAI names the value and not the field: "Unsupported value: 'none'".
        let about_thinking =
            names(&["thinking", "reasoning", "effort", "unsupported value"]) || has(&self.ways.get(takes.way)?.fields);
        let way = takes.way + 1;
        (about_thinking && way < self.ways.len()).then_some(Takes { way, ..takes })
    }
}

impl Manner {
    /// What asks to keep all up to where it stands, for who takes that. The instructions
    /// get one, too: they are the same when a conversation begins anew.
    pub fn mark(&self) -> Option<&Value> {
        self.fields.get("cache_control")
    }
}

#[cfg(test)]
mod tests {
    use dardo_kernel::Config;
    use dardo_providers::find;
    use serde_json::json;

    use super::*;
    use crate::thinking::ways;

    /// Everything that may be refused, with three ways to think little.
    fn all() -> (Manners, Takes) {
        let ways = ways(find("bedrock").unwrap(), &Config::default());
        let manners = Manners::new(find("openrouter").unwrap(), "anthropic/Claude-x", ways);
        let takes = manners.takes.get();
        let expected = Takes {
            way: 0,
            temperature: true,
            usage: true,
            longest: LONGEST,
            keeps: true,
        };
        assert_eq!(takes, expected);
        (manners, takes)
    }

    fn refused(said: &str) -> ModelError {
        ModelError::status(400, None, said)
    }

    /// As these services say it.
    #[test]
    fn what_is_refused_is_asked_another_way_or_left_out() {
        let (manners, takes) = all();
        let next = Takes { way: 1, ..takes };
        for (said, instead) in [
            (
                "Unsupported value: 'temperature' does not support 0.2 with this model.",
                Takes {
                    temperature: false,
                    ..takes
                },
            ),
            (
                r#"{"detail":[{"type":"extra_forbidden","loc":["body","stream_options"]}]}"#,
                Takes { usage: false, ..takes },
            ),
            (
                "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.",
                Takes {
                    longest: LONGEST_NOW,
                    ..takes
                },
            ),
            (
                "cache_control: Extra inputs are not permitted",
                Takes { keeps: false, ..takes },
            ),
            (
                "Unsupported value: 'none' is not supported with the 'gpt-x' model.",
                next,
            ),
            ("Reasoning is mandatory for this endpoint and cannot be disabled.", next),
            (
                "The value of the enable_thinking parameter is restricted to True.",
                next,
            ),
            ("Extra inputs are not permitted, field: 'reasoning_effort'", next),
        ] {
            assert_eq!(manners.after(takes, &refused(said)), Some(instead), "{said}");
        }
    }

    #[test]
    fn any_other_error_stands() {
        let (manners, takes) = all();
        for e in [
            refused("max_tokens is too large"),
            refused("this model takes no images"),
            ModelError::status(500, None, "reasoning is mandatory"),
            ModelError::status(429, None, "too much reasoning"),
            ModelError::other("temperature"),
        ] {
            assert_eq!(manners.after(takes, &e), None, "{e}");
        }
    }

    #[test]
    fn there_is_an_end_to_it() {
        let (manners, mut takes) = all();
        let everything = refused("temperature, stream_options, max_completion_tokens, cache_control, reasoning_effort");
        let mut steps = 0;
        while let Some(instead) = manners.after(takes, &everything) {
            takes = instead;
            steps += 1;
        }
        assert_eq!(steps, 6);
        let left = Takes {
            way: 2,
            temperature: false,
            usage: false,
            longest: LONGEST_NOW,
            keeps: false,
        };
        assert_eq!(takes, left);
        let without = Manners::new(find("openrouter").unwrap(), "m", vec![]);
        assert_eq!(without.after(takes, &everything), None, "nothing is said of thinking");
    }

    #[test]
    fn only_who_does_not_keep_it_by_themselves_is_asked_to() {
        let asked = |id: &str, model: &str| {
            let manners = Manners::new(find(id).unwrap(), model, vec![]);
            Value::Object(manners.manner(manners.takes.get(), 1).fields)
        };
        let claude = json!({"cache_control": {"type": "ephemeral"}});
        for (id, model, fields) in [
            ("anthropic", "claude-haiku-5-5", claude.clone()),
            ("openrouter", "anthropic/claude-haiku-5.5", claude),
            ("openrouter", "google/gemini-3.8-flash", json!({})),
            ("mistral", "mistral-large-4-0", json!({"prompt_cache_key": "dardo"})),
            ("openai", "gpt-6-luna", json!({})),
            ("groq", "qwen/qwen3.8-27b", json!({})),
        ] {
            assert_eq!(asked(id, model), fields, "{id}:{model}");
        }
        for provider in dardo_providers::all() {
            let is_asked = asked(provider.id, "claude") != json!({});
            assert_eq!(is_asked, matches!(provider.keeps, Keeps::Asked(_)), "{}", provider.id);
        }
    }
}
