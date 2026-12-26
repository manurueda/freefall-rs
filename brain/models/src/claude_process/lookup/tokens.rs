//! What a look-up took, by what Claude Code says of it.

use std::collections::HashSet;

use dardo_kernel::Tokens;
use serde_json::Value;

use crate::anthropic;

/// All that it took until now.
#[derive(Default)]
pub struct Took {
    /// The messages that are in it. One can come in several lines, each with all of its
    /// numbers.
    messages: HashSet<String>,
    all: Tokens,
}

impl Took {
    /// With the next line.
    pub fn hears(&mut self, line: &Value) -> Tokens {
        match line["type"].as_str() {
            Some("assistant") => {
                let message = &line["message"];
                let id = message["id"].as_str().unwrap_or_default();
                if self.messages.insert(id.to_owned()) {
                    self.all = plus(self.all, anthropic::tokens(message));
                }
            }
            // Only here it says how long each message has become, and what another model
            // took that searches and reads for this one.
            Some("result") => self.all = of_every_model(&line["modelUsage"]).unwrap_or(self.all),
            _ => {}
        }
        self.all
    }
}

/// `None`: it names no model.
fn of_every_model(usage: &Value) -> Option<Tokens> {
    let models = usage.as_object().filter(|models| !models.is_empty())?;
    let dollars: f64 = models.values().filter_map(|model| model["costUSD"].as_f64()).sum();
    let all = models.values().map(without_the_price).fold(Tokens::default(), plus);
    Some(Tokens {
        microdollars: (dollars * 1e6).round() as u64,
        ..all
    })
}

fn without_the_price(model: &Value) -> Tokens {
    let count = |name: &str| model[name].as_u64().unwrap_or_default();
    let (new, kept, cached) = (
        count("inputTokens"),
        count("cacheCreationInputTokens"),
        count("cacheReadInputTokens"),
    );
    let input = new.saturating_add(kept).saturating_add(cached);
    let output = count("outputTokens");
    let is_priced = model["costUSD"].is_number();
    Tokens {
        input,
        cached,
        output,
        microdollars: 0,
        unpriced: if is_priced { 0 } else { input.saturating_add(output) },
    }
}

fn plus(one: Tokens, other: Tokens) -> Tokens {
    Tokens {
        input: one.input.saturating_add(other.input),
        cached: one.cached.saturating_add(other.cached),
        output: one.output.saturating_add(other.output),
        microdollars: one.microdollars.saturating_add(other.microdollars),
        unpriced: one.unpriced.saturating_add(other.unpriced),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SONNET: &str = "claude-sonnet-5-6";
    /// Of one message, at the prices of Sonnet 5.6.
    const ONE: Tokens = Tokens {
        input: 2304,
        cached: 1669,
        output: 17,
        microdollars: 2873,
        unpriced: 0,
    };

    fn message(id: &str, model: &str) -> Value {
        let usage = json!({
            "input_tokens": 2, "cache_creation_input_tokens": 633, "cache_read_input_tokens": 1669,
            "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 633},
            "output_tokens": 17,
        });
        json!({"type": "assistant", "message": {"id": id, "model": model, "usage": usage}})
    }

    #[test]
    fn a_message_counts_once_however_many_lines_it_has() {
        let mut took = Took::default();
        for _ in 0..2 {
            assert_eq!(took.hears(&message("msg_1", SONNET)), ONE);
        }
        assert_eq!(took.hears(&json!({"type": "user"})), ONE, "that is none of the model");
        let two = Tokens {
            input: 4608,
            cached: 3338,
            output: 34,
            microdollars: 5746,
            unpriced: 0,
        };
        assert_eq!(took.hears(&message("msg_2", SONNET)), two);
        let all = took.hears(&message("msg_3", "claude-next"));
        assert_eq!((all.microdollars, all.unpriced), (5746, 2304 + 17));
    }

    #[test]
    fn in_the_end_it_is_what_the_program_says_of_every_model() {
        let mut took = Took::default();
        took.hears(&message("msg_1", SONNET));
        let usage = json!({
            SONNET: {
                "inputTokens": 4, "outputTokens": 160, "cacheReadInputTokens": 3971,
                "cacheCreationInputTokens": 1945, "webSearchRequests": 0, "costUSD": 0.0097851,
            },
            "claude-next": {
                "inputTokens": 100, "outputTokens": 10, "cacheReadInputTokens": 20, "cacheCreationInputTokens": 3,
            },
        });
        let all = Tokens {
            input: 5920 + 123,
            cached: 3991,
            output: 170,
            microdollars: 9785,
            unpriced: 123 + 10,
        };
        assert_eq!(took.hears(&json!({"type": "result", "modelUsage": usage})), all);
    }

    /// As when the plan is used up in the middle: it has read them all the same.
    #[test]
    fn an_end_that_names_no_model_takes_nothing_back() {
        for usage in [Value::Null, json!({})] {
            let mut took = Took::default();
            took.hears(&message("msg_1", SONNET));
            assert_eq!(took.hears(&json!({"type": "result", "modelUsage": usage})), ONE);
        }
    }
}
