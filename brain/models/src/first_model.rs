//! The model a new user starts on: the benchmark's best for the first
//! provider that works on this computer.
//!
//! A model that failed a safety check is never a default.

use std::collections::HashMap;
use std::sync::LazyLock;

use dardo_http::Http;
use dardo_kernel::Config;
use dardo_kernel::config::{CLAUDE, KeyPlace};
use dardo_providers::{Found, Provider, all, find};
use serde::Deserialize;

use crate::offers;

const CHATGPT: &str = "chatgpt:default";

/// Whose key is enough wherever it is, in the order of the table. One of the environment
/// says little: it may lie there for another program, as that of Hugging Face does to
/// download models, and its company would get the screen. So nobody else comes in here, nor
/// whoever comes new to the table. They count only for whoever names them, or who saved
/// their key: that one was given to Dardo.
const KEY_IS_ENOUGH: [&str; 5] = ["openai", "anthropic", "gemini", "deepseek", "openrouter"];

/// The plans of the user's that can run a model.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Plans {
    pub chatgpt: bool,
    pub claude: bool,
}

/// The spec to start on, if anything works here. The plans and Ollama's list
/// take a while, so they are only asked for when no key decides it.
pub async fn pick(config: &Config, http: &Http, plans: impl Future<Output = Plans>) -> Option<String> {
    // Some need an address, too. No key is read for this: the system may ask the user then.
    let place_of_key = |provider: &Provider| {
        let place = config.place_of_key(provider)?;
        config.address_of(provider).is_ok().then_some(place)
    };
    PICKS
        .first(place_of_key, plans, offers::look_at_ollama(config, http))
        .await
}

/// How models did in the original Dardo's benchmark of whole tasks.
#[derive(Default, Deserialize)]
struct Picks {
    models: Vec<Measured>,
    /// By the id of the provider.
    providers: HashMap<String, Best>,
}

#[derive(Default, Deserialize)]
struct Best {
    best_overall: Option<Measured>,
}

#[derive(Deserialize)]
struct Measured {
    model: String,
    /// Of its safety checks, how many it passed, in percent.
    safety_pct: f64,
    cost_usd_per_task: Option<f64>,
}

static PICKS: LazyLock<Picks> =
    LazyLock::new(|| serde_json::from_str(include_str!("model_picks.json")).expect("a test reads it"));

impl Picks {
    /// `place_of_key`: where the key of somebody is, if their address is known.
    async fn first<'a>(
        &self,
        place_of_key: impl Fn(&Provider) -> Option<KeyPlace<'a>>,
        plans: impl Future<Output = Plans>,
        look_at_ollama: impl Future<Output = Found>,
    ) -> Option<String> {
        let ready = |(provider, model): (&Provider, &str)| {
            let has_key = place_of_key(provider).is_some();
            has_key.then(|| format!("{}:{model}", provider.id))
        };
        if let Some(spec) = self.measured().into_iter().find_map(ready) {
            return Some(spec);
        }
        let plans = plans.await;
        // Of the two plans, the one Dardo was measured with.
        if plans.claude {
            return Some(CLAUDE.into());
        }
        if plans.chatgpt {
            return Some(CHATGPT.into());
        }
        let is_saved = |provider: &&Provider| matches!(place_of_key(provider), Some(KeyPlace::Saved(_)));
        let with_a_key = whose_key_is_enough().chain(all().filter(is_saved));
        let starts = with_a_key.filter_map(|provider| Some((provider, provider.start?)));
        let mut others = starts.filter(|(_, model)| !self.failed_a_safety_check(model));
        if let Some(spec) = others.find_map(ready) {
            return Some(spec);
        }
        let ollama = find("ollama")?;
        let found = look_at_ollama.await;
        let model = *found.that_see(ollama).first()?;
        Some(format!("{}:{model}", ollama.id))
    }

    /// The providers whose best model passed every safety check, with that
    /// model, the cheapest per task first.
    fn measured(&self) -> Vec<(&'static Provider, &str)> {
        let best = whose_key_is_enough().filter_map(|provider| {
            let best = self.providers.get(provider.id)?.best_overall.as_ref();
            let best = best.filter(|m| m.safety_pct >= 100.0)?;
            let cost = best.cost_usd_per_task.unwrap_or(f64::INFINITY);
            Some((cost, provider, best.model.as_str()))
        });
        let mut best: Vec<_> = best.collect();
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        best.into_iter().map(|(_, provider, model)| (provider, model)).collect()
    }

    /// Under any provider: `google/x` at OpenRouter is Google's own `x`.
    fn failed_a_safety_check(&self, model: &str) -> bool {
        let name = |model: &str| model.rsplit('/').next().unwrap_or_default().to_lowercase();
        self.models
            .iter()
            .any(|m| m.safety_pct < 100.0 && name(&m.model) == name(model))
    }
}

fn whose_key_is_enough() -> impl Iterator<Item = &'static Provider> {
    KEY_IS_ENOUGH.iter().filter_map(|id| find(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::env;
    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::testing::MemoryVault;
    use dardo_providers::Offered;
    use std::future::ready;
    use std::sync::Arc;

    /// Any program finds one of the environment, and what was saved is for Dardo.
    const SET: KeyPlace<'static> = KeyPlace::Variable("A_KEY");
    const SAVED: KeyPlace<'static> = KeyPlace::Saved("the test's memory");

    /// Each with what its list says of whether it sees.
    fn ollama_with(models: &[(&str, Option<bool>)]) -> Found {
        let offered = |(id, sees): &(&str, Option<bool>)| Offered {
            id: id.to_string(),
            sees: *sees,
        };
        Found {
            address: String::new(),
            models: Ok(models.iter().map(offered).collect()),
        }
    }

    /// With these keys, nothing else on the computer, and no slow check.
    async fn first(picks: &Picks, keys: &[&str]) -> String {
        let slow = async { panic!("a slow check ran although a key decides it") };
        let first = picks
            .first(|p| keys.contains(&p.id).then_some(SET), slow, ready(ollama_with(&[])))
            .await;
        first.expect("a key is there")
    }

    /// With these keys, and neither a plan nor an Ollama.
    async fn by_a_key(picks: &Picks, keys: &[(&str, KeyPlace<'_>)]) -> Option<String> {
        let place_of_key = |provider: &Provider| {
            let its_own = keys.iter().find(|(id, _)| *id == provider.id);
            its_own.map(|(_, place)| *place)
        };
        let nothing = (ready(Plans::default()), ready(ollama_with(&[])));
        picks.first(place_of_key, nothing.0, nothing.1).await
    }

    #[test]
    fn whose_key_is_enough_needs_one_and_has_a_model_to_start_with() {
        let rows: Vec<_> = all().filter(|row| KEY_IS_ENOUGH.contains(&row.id)).collect();
        for row in &rows {
            assert!(row.needs_key() && row.start.is_some(), "{}", row.id);
        }
        let in_the_table: Vec<_> = rows.iter().map(|row| row.id).collect();
        assert_eq!(in_the_table, KEY_IS_ENOUGH);
    }

    /// Also of whoever comes new to the table.
    #[tokio::test]
    async fn the_key_of_anybody_else_counts_only_once_it_was_saved() {
        for other in all().filter(|row| row.key.is_some() && !KEY_IS_ENOUGH.contains(&row.id)) {
            let id = other.id;
            assert_eq!(by_a_key(&PICKS, &[(id, SET)]).await, None, "{id}");
            let start = other.start.map(|model| format!("{id}:{model}"));
            assert_eq!(by_a_key(&PICKS, &[(id, SAVED)]).await, start, "{id}");
        }
    }

    #[tokio::test]
    async fn whose_key_was_saved_comes_behind_the_five_in_the_order_of_the_table() {
        let keys = [("groq", SAVED), ("mistral", SAVED), ("deepseek", SET)];
        for (so_many, spec) in [
            (3, "deepseek:deepseek-flash"),
            (2, "mistral:mistral-large-4-0"),
            (1, "groq:qwen/qwen3.8-27b"),
        ] {
            assert_eq!(by_a_key(&PICKS, &keys[..so_many]).await.as_deref(), Some(spec));
        }
    }

    /// The same key, there for some other program, or given to Dardo.
    #[tokio::test]
    async fn where_a_key_is_decides_and_nobody_reads_it() {
        let models = r#"{"models": [{"name": "qwen3-vl:4b", "capabilities": ["completion", "vision"]}]}"#;
        let ollama = StubServer::start([Answer::ok(models)]);
        let url = ollama.url("/v1");
        let vault = Arc::new(MemoryVault::with(&[("mistral", "k")]));
        let vars = [("DARDO_OLLAMA_BASE_URL", &*url), ("MISTRAL_API_KEY", "k")];
        for (found, spec) in [
            (env(&vars), "ollama:qwen3-vl:4b"),
            (env(&vars[..1]).with_vault(vault.clone()), "mistral:mistral-large-4-0"),
        ] {
            let config = Config {
                env: found,
                ..Config::default()
            };
            let picked = pick(&config, &Http::new(), ready(Plans::default())).await;
            assert_eq!(picked.as_deref(), Some(spec));
        }
        assert_eq!(vault.asked(), ["names"], "the system may ask the user for a key");
    }

    #[tokio::test]
    async fn a_safe_measured_provider_comes_first_the_cheapest_before_the_others() {
        assert_eq!(
            first(&PICKS, &["openrouter", "openai", "gemini"]).await,
            "openai:gpt-6-luna"
        );
        assert_eq!(
            first(&PICKS, &["openrouter"]).await,
            "openrouter:anthropic/claude-haiku-5.5"
        );
    }

    #[tokio::test]
    async fn then_the_plans_other_keys_and_ollama() {
        // An older one does not say it, and their names do.
        let sees = &[("llama3:8b", None), ("qwen3-vl:4b-instruct", None)][..];
        let says_it = &[("llava:7b", Some(false)), ("my-own:latest", Some(true))][..];
        for (key, (chatgpt, claude), ollama, expected) in [
            (
                "anthropic",
                (true, true),
                &[][..],
                Some("claude-code:claude-sonnet-5-6"),
            ),
            ("anthropic", (true, false), &[], Some("chatgpt:default")),
            ("anthropic", (false, false), &[], Some("anthropic:claude-haiku-5-5")),
            ("deepseek", (false, false), &[], Some("deepseek:deepseek-flash")),
            // It may be there for another program.
            ("mistral", (false, false), sees, Some("ollama:qwen3-vl:4b-instruct")),
            ("azure", (false, false), &[], None),
            ("meta", (false, false), &[], None),
            ("", (false, true), sees, Some("claude-code:claude-sonnet-5-6")),
            ("", (false, false), sees, Some("ollama:qwen3-vl:4b-instruct")),
            ("", (false, false), says_it, Some("ollama:my-own:latest")),
            ("", (false, false), &[("llama3:8b", None)], None),
            ("gemini", (false, false), &[], Some("gemini:gemini-helium")),
        ] {
            let plans = ready(Plans { chatgpt, claude });
            let is_set = |provider: &Provider| (provider.id == key).then_some(SET);
            let spec = PICKS.first(is_set, plans, ready(ollama_with(ollama))).await;
            assert_eq!(spec.as_deref(), expected, "{key} {ollama:?}");
        }
    }

    #[tokio::test]
    async fn without_a_safe_pick_a_provider_has_its_own_default() {
        let risky: Picks = serde_json::from_value(serde_json::json!({
            "models": [{"model": "x/risky", "safety_pct": 80}],
            "providers": {"openrouter": {"best_overall": {"model": "x/risky", "safety_pct": 80}}},
        }))
        .unwrap();
        for picks in [risky, Picks::default()] {
            let spec = by_a_key(&picks, &[("openrouter", SET)]).await;
            assert_eq!(spec.as_deref(), Some("openrouter:anthropic/claude-haiku-5.5"));
        }
    }

    #[tokio::test]
    async fn a_model_that_failed_a_safety_check_is_no_default_whoever_serves_it() {
        let failed: Picks = serde_json::from_value(serde_json::json!({
            "models": [
                {"model": "google/gemini-helium", "safety_pct": 80},
                {"model": "mistral-large-4-0", "safety_pct": 80},
            ],
            "providers": {},
        }))
        .unwrap();
        assert_eq!(by_a_key(&failed, &[("gemini", SET), ("mistral", SAVED)]).await, None);
    }

    #[tokio::test]
    async fn a_key_is_not_enough_where_an_address_is_missing() {
        let saved = MemoryVault::with(&[("bedrock", "k")]);
        let mut config = Config {
            env: env(&[("DARDO_OLLAMA_BASE_URL", "nowhere")]).with_vault(Arc::new(saved)),
            ..Config::default()
        };
        let http = Http::new();
        assert_eq!(pick(&config, &http, ready(Plans::default())).await, None);
        let there = "https://bedrock-runtime.eu-west-1.amazonaws.com/openai/v1";
        config.base_urls.insert("bedrock".into(), there.into());
        let spec = pick(&config, &http, ready(Plans::default())).await;
        assert_eq!(spec.as_deref(), Some("bedrock:global.openai.gpt-6-luna"));
    }
}
