//! Why the app, or another program, does not get what it asks for.

use std::fmt;

use dardo_gate::acting::ActingError;
use dardo_kernel::Config;
use dardo_kernel::config::split_spec;
use dardo_language::{ENGLISH, Texts};
pub use dardo_live::BUSY;
use dardo_providers::Trouble;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The model replays a script, and here it could act on a real app.
    Scripted,
    /// The model needs a key, and there is none.
    MissingKey(Trouble),
    /// Another agent acts on this computer, or may do.
    Acting(ActingError),
    Bad(String),
}

impl Refusal {
    /// The `code` of an `error` event.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::Scripted => "dry_run_only",
            Refusal::MissingKey(_) => "missing_key",
            Refusal::Acting(ActingError::AnotherAgent) => "agent_acting",
            Refusal::Acting(ActingError::Unavailable(_)) => "acting_lock",
            Refusal::Bad(_) => "bad_event",
        }
    }

    /// As the user reads it.
    pub fn told(&self, texts: &Texts) -> String {
        let says = &texts.refused;
        match self {
            Refusal::Scripted => says.only_a_script.to_owned(),
            Refusal::Acting(ActingError::AnotherAgent) => says.another_agent.to_owned(),
            Refusal::Acting(ActingError::Unavailable(why)) => says.home_is_closed(why),
            Refusal::MissingKey(trouble) => trouble.told(texts),
            Refusal::Bad(text) => text.clone(),
        }
    }
}

/// For a model and the record.
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.told(ENGLISH))
    }
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal::Bad(why)
    }
}

impl From<&str> for Refusal {
    fn from(why: &str) -> Refusal {
        Refusal::Bad(why.into())
    }
}

impl From<ActingError> for Refusal {
    fn from(error: ActingError) -> Refusal {
        Refusal::Acting(error)
    }
}

/// Models that replay a script instead of looking at the screen.
pub fn is_scripted(spec: &str) -> bool {
    split_spec(spec).0 == "fake"
}

/// `Err`: the model needs a key and there is none.
pub fn check_key(spec: &str, config: &Config) -> Result<(), Refusal> {
    match config.missing_key(spec) {
        // Of whoever nobody knows that is said when the model is made.
        Some(missing) if missing.variable.is_some() => Err(Refusal::MissingKey(missing.trouble(config.choose_in))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use dardo_kernel::config::Env;
    use dardo_kernel::testing::MemoryVault;
    use dardo_providers::Where;

    use super::*;

    fn config(env: &[(&str, &str)]) -> Config {
        Config {
            env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..Config::default()
        }
    }

    #[test]
    fn says_whose_key_is_missing_and_where_it_goes() {
        let refused = |config: &Config| {
            let refusal = check_key("openrouter:a/b", config).unwrap_err();
            assert_eq!(refusal.code(), "missing_key");
            refusal.to_string()
        };
        for (choose_in, to_do) in [
            (
                Where::Terminal,
                "Type “dardo key openrouter” in a terminal, then start Dardo again.",
            ),
            (Where::Settings, "Give it one in the settings, under Models."),
        ] {
            let config = Config {
                choose_in,
                ..config(&[])
            };
            assert_eq!(refused(&config), format!("OpenRouter needs a key. {to_do}"));
        }
        let vault = MemoryVault::with(&[("openrouter", "k")]).locked("It is locked.");
        let config = Config {
            env: Env::default().with_vault(Arc::new(vault)),
            ..Config::default()
        };
        assert_eq!(
            refused(&config),
            "The key of OpenRouter is saved, but your system does not hand it out: It is locked."
        );
    }

    #[test]
    fn a_model_with_its_key_or_without_need_of_one_is_fine() {
        let config = config(&[("OPENROUTER_API_KEY", "k")]);
        for spec in [
            "openrouter:a/b",
            "claude-code:claude-opus-5-5",
            "fake:demo",
            "ollama:qwen",
            // No variable would help a vendor that nobody knows.
            "opnai:gpt-6-luna",
        ] {
            assert_eq!(check_key(spec, &config), Ok(()), "{spec}");
        }
    }

    #[test]
    fn knows_a_script() {
        assert!(is_scripted("fake:demo") && is_scripted(" Fake ") && !is_scripted("openai:gpt"));
    }
}
