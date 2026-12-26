//! Whose key a model needs, and where it is: in a variable of the environment, or
//! where the user saved it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use dardo_providers::{Key, NotOpen, Trouble, Where, all, find, split_spec};

use super::Config;
use crate::vault::SavedKeys;

/// Keys of services that only judge or only talk: what the settings call one,
/// whose it is, and its variable.
const OTHERS: [(&str, &str, &str); 2] = [
    ("typesafe", "TypeSafe", "TYPESAFE_API_KEY"),
    // For Live with a Qwen.
    ("dashscope", "Qwen Cloud", "DASHSCOPE_API_KEY"),
];

/// Which variables hold each key, tried in order.
pub(super) fn usual_variables() -> BTreeMap<String, Vec<String>> {
    let owned = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    let providers = keys().map(|key| (key.id.to_owned(), owned(key.variables)));
    let others = OTHERS
        .iter()
        .map(|(id, _, variable)| (id.to_string(), owned(&[variable])));
    providers.chain(others).collect()
}

fn keys() -> impl Iterator<Item = Key> {
    all().filter_map(|provider| provider.key)
}

/// Every name that a key may be saved under, but for those that only `[keys]` of
/// somebody has. A server of the user's has a key by its own name, too.
pub fn whose_keys() -> BTreeSet<&'static str> {
    let theirs = all().filter_map(|provider| Some([provider.id, provider.key?.id]));
    theirs.flatten().chain(OTHERS.map(|(id, ..)| id)).collect()
}

/// A key that a service needs and nobody gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingKey {
    /// The name it is given and saved under.
    pub name: String,
    /// Whose it is, as people write it.
    pub of: String,
    /// The variable that is read first. `None`: the settings name none for it, so
    /// nobody knows them.
    pub variable: Option<String>,
    /// It is saved, and this is why the system does not hand it out.
    pub kept: Option<NotOpen>,
}

impl fmt::Display for MissingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let MissingKey { name, of, .. } = self;
        if let Some(why) = &self.kept {
            return write!(
                f,
                "the {of} API key is saved, and your system does not hand it out: {why}"
            );
        }
        write!(f, "no {of} API key")?;
        match &self.variable {
            Some(variable) => write!(f, " (dardo key {name}, or set {variable})"),
            None => Ok(()),
        }
    }
}

impl MissingKey {
    /// For whoever says it to the user, with whom as they know them: "Grok", and not xAI.
    pub fn trouble(self, choose_in: Where) -> Trouble {
        let of = find(&self.name).map_or(self.of, |provider| provider.name.into());
        match self.kept {
            Some(why) => Trouble::KeyIsKept { of, why },
            None => Trouble::NoKey {
                of,
                name: self.name,
                choose_in,
            },
        }
    }
}

/// Where a key is, for people. Never the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlace<'a> {
    Variable(&'a str),
    /// As the user's system calls it.
    Saved(&'static str),
}

impl fmt::Display for KeyPlace<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyPlace::Variable(name) => write!(f, "${name}"),
            KeyPlace::Saved(place) => f.write_str(place),
        }
    }
}

impl Config {
    /// The key of a vendor, or which one is missing. Nobody else says whose it is
    /// or where it goes: `[keys]` in the settings can name another variable.
    pub fn key_of(&self, vendor: &str) -> Result<&str, MissingKey> {
        let kept = match self.find_key(vendor) {
            Some(Ok(key)) => return Ok(key),
            Some(Err(why)) => Some(why.clone()),
            None => None,
        };
        Err(MissingKey {
            name: vendor.into(),
            of: whose_key(vendor).into(),
            variable: self.key_envs.get(vendor).and_then(|names| names.first()).cloned(),
            kept,
        })
    }

    pub fn api_key(&self, vendor: &str) -> Option<&str> {
        self.find_key(vendor)?.ok()
    }

    fn find_key(&self, vendor: &str) -> Option<Result<&str, &NotOpen>> {
        match self.key_variable(vendor) {
            Some(variable) => self.env.get(variable).map(Ok),
            None => self.saved.key(&**self.env.vault()?, vendor),
        }
    }

    /// With a key that is not saved yet, to try it. No other of that name counts.
    pub fn with_key(&self, name: &str, key: &str) -> Config {
        let mut config = self.clone();
        config.key_envs.remove(name);
        config.saved = SavedKeys::only(name, key);
        config
    }

    /// With the keys that are saved by now. Until then those count that were there when
    /// somebody first needed one.
    pub fn with_keys_of_now(&self) -> Config {
        Config {
            saved: SavedKeys::default(),
            ..self.clone()
        }
    }

    /// Where the key of a vendor is. Nobody asks the user anything for it.
    pub fn key_place(&self, vendor: &str) -> Option<KeyPlace<'_>> {
        if let Some(variable) = self.key_variable(vendor) {
            return Some(KeyPlace::Variable(variable));
        }
        let vault = &**self.env.vault()?;
        let is_there = self.saved.names(vault).ok()?.any(|name| name == vendor);
        is_there.then(|| KeyPlace::Saved(vault.name()))
    }

    /// The variable that supplies it.
    fn key_variable(&self, vendor: &str) -> Option<&str> {
        let mut names = self.key_envs.get(vendor)?.iter().map(String::as_str);
        names.find(|name| self.env.get(name).is_some())
    }

    /// Why nobody can say which keys the user saved.
    pub fn no_saved_keys(&self) -> Option<&NotOpen> {
        self.saved.names(&**self.env.vault()?).err()
    }

    /// The key that `spec` needs and nobody set.
    pub fn missing_key(&self, spec: &str) -> Option<MissingKey> {
        self.key_of(&key_vendor(spec)?).err()
    }

    /// Every variable that may hold a key: its value is scrubbed from messages.
    pub fn key_names(&self) -> impl Iterator<Item = &str> {
        self.key_envs.values().flatten().map(String::as_str)
    }
}

/// Whose key it is, as people write it. That is not always the company: Google
/// calls its own a Gemini key.
pub fn whose_key(vendor: &str) -> &str {
    let provider = keys().find(|key| key.id == vendor).map(|key| key.of);
    let other = || OTHERS.iter().find(|(id, ..)| *id == vendor).map(|(_, of, _)| *of);
    provider.or_else(other).unwrap_or(vendor)
}

/// The vendor whose key `spec` needs. `None`: it needs no key, because it runs
/// on this computer, its own program is signed in, or it is no model at all.
pub fn key_vendor(spec: &str) -> Option<String> {
    let (vendor, rest) = split_spec(spec);
    if let Some(provider) = find(&vendor) {
        let key = provider.key.filter(|_| provider.needs_key());
        return key.map(|key| key.id.into());
    }
    let key = match vendor.as_str() {
        "local" | "heuristic" | "none" | "fake" | "off" => return None,
        "parakeet" | "canary" | "whisper" | "cohere" | "nemotron" | "whisper-local" => return None,
        "structured" => return key_vendor(rest),
        "jev" | "typesafe" if rest.starts_with("openrouter:") => "openrouter",
        "jev" => "typesafe",
        "openai-realtime" | "realtime" | "openai-decisions" | "decisions" => "openai",
        "gemini-live" | "gemini-duplex" | "gemini-decision" => "gemini",
        "qwen" | "qwen-omni" => "dashscope",
        _ => return Some(vendor),
    };
    Some(key.into())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::Env;
    use super::*;
    use crate::testing::MemoryVault;
    use crate::vault::Vault;

    #[test]
    fn a_missing_key_names_the_variable_that_is_read_first() {
        let mut config = Config::default();
        for (vendor, usual) in [
            ("openai", "no OpenAI API key (dardo key openai, or set OPENAI_API_KEY)"),
            ("gemini", "no Gemini API key (dardo key gemini, or set GEMINI_API_KEY)"),
            (
                "vercel",
                "no Vercel AI Gateway API key (dardo key vercel, or set AI_GATEWAY_API_KEY)",
            ),
            (
                "dashscope",
                "no Qwen Cloud API key (dardo key dashscope, or set DASHSCOPE_API_KEY)",
            ),
            (
                "moonshot",
                "no Kimi API key (dardo key moonshot, or set MOONSHOT_API_KEY)",
            ),
            // The settings name no variable for it, so there is none to set.
            ("someco", "no someco API key"),
        ] {
            assert_eq!(config.key_of(vendor).unwrap_err().to_string(), usual);
        }
        // As `[keys] openai = "MY_KEY"` does.
        config.key_envs.get_mut("openai").unwrap().insert(0, "MY_KEY".into());
        let missing = config.missing_key("openai-responses:x").unwrap();
        assert_eq!(
            missing.to_string(),
            "no OpenAI API key (dardo key openai, or set MY_KEY)"
        );
        config.env = [("OPENAI_API_KEY".to_owned(), "usual".to_owned())]
            .into_iter()
            .collect();
        assert_eq!(config.key_of("openai"), Ok("usual"), "the other one still counts");
        assert_eq!(config.missing_key("openai-responses:x"), None);
    }

    fn with(vars: &[(&str, &str)], vault: MemoryVault) -> Config {
        let vars = vars.iter().map(|(name, value)| (name.to_string(), value.to_string()));
        Config {
            env: vars.collect::<Env>().with_vault(Arc::new(vault)),
            ..Config::default()
        }
    }

    #[test]
    fn a_key_of_the_environment_comes_before_the_one_that_was_saved() {
        let saved = || MemoryVault::with(&[("openai", "saved-openai"), ("groq", "saved-groq")]);
        let config = with(&[("OPENAI_API_KEY", "set")], saved());
        for (vendor, key, place) in [
            ("openai", Some("set"), Some(KeyPlace::Variable("OPENAI_API_KEY"))),
            ("groq", Some("saved-groq"), Some(KeyPlace::Saved("the test's memory"))),
            ("mistral", None, None),
        ] {
            assert_eq!((config.api_key(vendor), config.key_place(vendor)), (key, place));
        }
        assert_eq!(config.missing_key("groq:m"), None);
        assert!(!format!("{config:?}").contains("saved-groq"));
    }

    #[test]
    fn a_key_can_be_tried_before_it_is_saved() {
        let vars = [("OPENAI_API_KEY", "set"), ("GROQ_API_KEY", "set")];
        let config = with(&vars, MemoryVault::with(&[("mistral", "saved")]));
        let tries = config.with_key("openai", "typed");
        assert_eq!(
            (tries.api_key("openai"), tries.api_key("groq")),
            (Some("typed"), Some("set"))
        );
        assert_eq!(config.api_key("openai"), Some("set"));
    }

    #[test]
    fn a_key_that_was_saved_since_needs_another_look() {
        let vault = Arc::new(MemoryVault::with(&[]));
        let config = Config {
            env: Env::default().with_vault(vault.clone()),
            ..Config::default()
        };
        assert_eq!(config.api_key("groq"), None);
        vault.save("groq", "k").unwrap();
        assert_eq!(
            (config.api_key("groq"), config.with_keys_of_now().api_key("groq")),
            (None, Some("k"))
        );
    }

    #[test]
    fn a_key_that_the_system_keeps_to_itself_is_missing_and_says_why() {
        let locked = MemoryVault::with(&[("groq", "k")]).locked("It is locked.");
        let config = with(&[], locked);
        assert_eq!(config.api_key("groq"), None);
        assert_eq!(
            config.missing_key("groq:m").unwrap().to_string(),
            "the Groq API key is saved, and your system does not hand it out: It is locked."
        );
        assert_eq!(config.key_of("xai").unwrap_err().kept, None);
    }

    /// They took it away with a program of their system, while Dardo ran.
    #[test]
    fn a_key_that_is_not_there_any_more_is_as_if_nobody_had_saved_one() {
        let vault = Arc::new(MemoryVault::with(&[("openai", "k")]));
        let config = Config {
            env: Env::default().with_vault(vault.clone()),
            ..Config::default()
        };
        assert_eq!(config.key_place("openai"), Some(KeyPlace::Saved("the test's memory")));
        vault.forget("openai").unwrap();
        let missing = config.key_of("openai").unwrap_err();
        assert_eq!(missing.kept, None);
        assert_eq!(missing.trouble(Where::Here).to_string(), "OpenAI needs a key.");
    }

    #[test]
    fn whoever_misses_a_key_is_named_as_people_know_them() {
        let waits = MemoryVault::with(&[("groq", "k")]).closed(NotOpen::NoAnswer);
        let config = with(&[], waits);
        let trouble = |spec| config.missing_key(spec).unwrap().trouble(Where::Here);
        let needs = |of: &str, name: &str| Trouble::NoKey {
            of: of.into(),
            name: name.into(),
            choose_in: Where::Here,
        };
        assert_eq!(trouble("grok:m"), needs("Grok", "xai"));
        assert_eq!(trouble("qwen:m"), needs("Qwen Cloud", "dashscope"));
        let kept = Trouble::KeyIsKept {
            of: "Groq".into(),
            why: NotOpen::NoAnswer,
        };
        assert_eq!(trouble("groq:m"), kept);
    }

    /// The dialog of their system would be the first that they see of Dardo.
    #[test]
    fn who_needs_no_key_is_asked_for_none() {
        let vault = Arc::new(MemoryVault::with(&[("openai", "k")]));
        let config = Config {
            env: Env::default().with_vault(vault.clone()),
            ..Config::default()
        };
        for spec in [&config.provider, &config.live_provider, &config.decider, &config.stt] {
            assert_eq!(config.missing_key(spec), None);
        }
        assert!(vault.asked().is_empty());
    }

    #[test]
    fn a_key_is_saved_for_a_service_or_for_one_server() {
        let names = whose_keys();
        for name in ["openai", "typesafe", "dashscope", "ollama", "vllm", "openai-compatible"] {
            assert!(names.contains(name), "{name}");
        }
        assert!(!names.contains("claude-code") && !names.contains("chatgpt"));
    }

    /// "no Gemini API key" and never "no gemini API key".
    #[test]
    fn every_key_is_somebodys() {
        // One company writes itself in small letters.
        for vendor in usual_variables().keys().filter(|vendor| *vendor != "evroc") {
            assert_ne!(whose_key(vendor), vendor);
        }
    }

    #[test]
    fn a_spec_names_the_key_it_reads() {
        for (spec, vendor) in [
            ("openai-responses:gpt-5.4-mini", Some("openai")),
            ("structured:openai-responses:gpt-5.4-mini", Some("openai")),
            ("structured:ollama:qwen3-vl", None),
            ("Claude:claude-haiku-5-5", Some("anthropic")),
            ("gemini-live:gemini-live-1", Some("gemini")),
            ("jev:small", Some("typesafe")),
            ("jev:openrouter:some/model", Some("openrouter")),
            ("openrouter:x/y", Some("openrouter")),
            ("groq:whisper-large", Some("groq")),
            ("grok:grok-4.7", Some("xai")),
            ("stepfun-plan:x", Some("stepfun")),
            ("qwen:x", Some("dashscope")),
            // Its key and its address both come from the settings.
            ("someco:x", Some("someco")),
            ("llama.cpp:x", None),
            ("codex", None),
            ("cohere:transcribe-2-nano", None),
            ("claude-code:", None),
            ("fake:demo", None),
        ] {
            assert_eq!(key_vendor(spec).as_deref(), vendor, "{spec}");
        }
    }
}
