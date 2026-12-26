//! How little a model is asked to think before it writes: as its provider takes
//! it, or as the user set it for a server of theirs.

use dardo_kernel::Config;
use dardo_providers::Provider;
use serde_json::{Map, Value, json};

/// One way to ask for little thinking.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    /// Goes on top of the request.
    pub fields: Map<String, Value>,
    /// It thinks all the same.
    pub thinks: bool,
}

/// What a row of the table has for the top of a request.
pub fn fields(object: &str) -> Map<String, Value> {
    serde_json::from_str(object).expect("a test reads all of them")
}

/// The ways to ask a model of `provider`: the one that thinks least first. None: nothing
/// is said of it.
pub fn ways(provider: &Provider, config: &Config) -> Vec<Way> {
    let effort = config.reasoning_effort.trim();
    if !provider.is_their_own() || effort.is_empty() {
        return said(provider);
    }
    // The only way: what they set is not taken back when the server refuses it.
    vec![Way {
        fields: [("reasoning_effort".to_owned(), json!(effort))].into_iter().collect(),
        thinks: effort != "none",
    }]
}

/// As its row has them.
fn said(provider: &Provider) -> Vec<Way> {
    let ways = provider.thinking.iter().map(|way| Way {
        fields: fields(way.fields),
        thinks: way.thinks,
    });
    ways.collect()
}

#[cfg(test)]
mod tests {
    use dardo_providers::{all, find};

    use super::*;

    #[test]
    fn what_the_table_says_of_everybody_can_be_read() {
        let mut read = 0;
        for provider in all() {
            for (way, row) in said(provider).iter().zip(provider.thinking) {
                let fields: Value = serde_json::from_str(row.fields).expect(provider.id);
                assert_eq!(Value::Object(way.fields.clone()), fields, "{}", provider.id);
                read += 1;
            }
        }
        assert!(read > 50, "{read}");
    }

    #[test]
    fn the_settings_decide_for_a_server_of_the_users() {
        let (none, low) = (json!({"reasoning_effort": "none"}), json!({"reasoning_effort": "low"}));
        for (id, effort, expected) in [
            ("vllm", "", vec![(none.clone(), false), (json!({}), true)]),
            ("vllm", "none", vec![(none.clone(), false)]),
            // It may think, whatever one says to it.
            ("lmstudio", "", vec![(none, true), (json!({}), true)]),
            ("jan", "", vec![(json!({}), true)]),
            ("mlx-vlm", "", vec![]),
            ("lmstudio", " low ", vec![(low.clone(), true)]),
            // Whoever is no server of theirs goes by its row.
            ("mistral", "high", vec![(low, true), (json!({}), true)]),
        ] {
            let config = Config {
                reasoning_effort: effort.into(),
                ..Config::default()
            };
            let ways = ways(find(id).unwrap(), &config).into_iter();
            let found: Vec<_> = ways.map(|way| (Value::Object(way.fields), way.thinks)).collect();
            assert_eq!(found, expected, "{id} {effort}");
        }
    }
}
