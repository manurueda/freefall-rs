//! From a `vendor:model` in the settings to its adapter.

use std::rc::Rc;

use dardo_http::Http;
use dardo_kernel::config::{ConfigError, split_spec};
use dardo_kernel::model::{Space, System};
use dardo_kernel::{Config, Conversation, Model};
use dardo_language::ENGLISH;
use dardo_providers::{BARRED, Speaks, all, find};
use dardo_text::text::quoted;

use crate::anthropic::Anthropic;
use crate::claude_code::ClaudeCodeModel;
use crate::claude_process::{ClaudeCode, KeptClaude};
use crate::codex::{ChatGpt, KeptChatGpt};
use crate::computer_use::ComputerUse;
use crate::fake::Fake;
use crate::gemini::Gemini;
use crate::manners::Manners;
use crate::ollama::{self, Ollama};
use crate::openai_compatible::OpenAiCompatible;
use crate::openai_responses::OpenAiResponses;
use crate::talk::Talk;
use crate::thinking::ways;

/// The one that plays a script. It is nobody's.
const FAKE: &str = "fake";
/// Turns of one Claude Code process, or of one thread of Codex: it keeps every
/// screenshot it was sent.
const TURNS: u32 = 24;
/// It does as many goals as with more thought, and begins sooner
/// (BENCHMARKS.md).
const EFFORT: &str = "low";

/// A service without its key is made all the same: its first request says
/// which key is missing, and nothing is sent.
pub fn make(spec: &str, config: &Config, http: &Http) -> Result<Rc<dyn Model>, ConfigError> {
    let (vendor, model) = split_spec(spec);
    if vendor == FAKE {
        return Ok(Rc::new(Fake::new(model, &config.env)?));
    }
    let provider = find(&vendor).ok_or_else(|| unknown(&vendor))?;
    // Only a program knows which one it takes by itself.
    if model.is_empty() && !provider.is_a_plan() {
        let such_as = provider.start.unwrap_or("<model>");
        let why = format!("provider spec {} needs a model, e.g. {vendor}:{such_as}", quoted(spec));
        return Err(ConfigError::new(why));
    }
    let access = || config.access(provider);
    let manners = || Manners::new(provider, model, ways(provider, config));
    Ok(match provider.speaks {
        Speaks::ClaudeCode => Rc::new(ClaudeCodeModel::new(model, ClaudeCode::of(config))),
        Speaks::Codex => Rc::new(ChatGpt::new(model, config)),
        Speaks::Chat(chat) => {
            let access = access()?;
            // Whatever they call it.
            if provider.is_their_own() && ollama::is_at(&access.address) {
                return Ok(Rc::new(Ollama::new(http, provider, model, access, config)));
            }
            Rc::new(OpenAiCompatible::new(http, provider, &chat, manners(), model, access))
        }
        Speaks::Responses => Rc::new(OpenAiResponses::new(http, provider, manners(), model, access()?)),
        Speaks::Messages => Rc::new(Anthropic::new(http, provider, manners(), model, access()?)),
        Speaks::Gemini => Rc::new(Gemini::new(http, provider, model, access()?)),
        Speaks::GeminiComputer => Rc::new(ComputerUse::new(http, provider, model, access()?)),
        Speaks::Ollama => Rc::new(Ollama::new(http, provider, model, access()?, config)),
    })
}

/// A conversation with the model of a spec. `None`: this one is asked anew each time,
/// or nobody can make it, and then [`make`] says why.
pub fn conversation(spec: &str, config: &Config, http: &Http, system: System) -> Option<Box<dyn Conversation>> {
    let (vendor, model) = split_spec(spec);
    let provider = find(&vendor).filter(|provider| provider.can_talk())?;
    Some(match provider.speaks {
        Speaks::ClaudeCode => {
            let claude = ClaudeCode::of(config);
            let system = move || system(Space::Pixels);
            Box::new(KeptClaude::new(claude, model, Some(EFFORT), system, TURNS))
        }
        Speaks::Codex => {
            let codex = ChatGpt::new(model, config);
            let space = config.coordinate_space.or(codex.space());
            Box::new(KeptChatGpt::new(codex, space, system, TURNS))
        }
        _ => {
            let model = make(spec, config, http).ok()?;
            let space = config.coordinate_space.or(model.space());
            Box::new(Talk::new(model, space, provider.is_their_own(), system))
        }
    })
}

/// Whoever has a plan that Dardo may not use reads why, and not that nobody
/// knows it.
pub fn unknown(vendor: &str) -> ConfigError {
    ConfigError::new(match BARRED.iter().find(|plan| plan.ids.contains(&vendor)) {
        // It ends with an address, which stays alone at the end of its line.
        Some(plan) => format!("{}\nTo take that one: dardo use {}", plan.told(ENGLISH), plan.instead),
        None => {
            let mut known: Vec<&str> = all().map(|provider| provider.id).chain([FAKE]).collect();
            known.sort_unstable();
            format!(
                "unknown provider vendor {}; known: {}",
                quoted(vendor),
                known.join(", ")
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{env, events, lines, reply_to, sent};
    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::StreamTiming;
    use dardo_kernel::model::Space;
    use dardo_providers::At;
    use serde_json::{Value, json};

    fn error(spec: &str) -> String {
        make(spec, &Config::default(), &Http::new())
            .err()
            .expect(spec)
            .to_string()
    }

    /// With an address for those that have none until somebody says it.
    fn anywhere() -> Config {
        let mut config = Config::default();
        for provider in all() {
            if let At::Theirs(like) = provider.at {
                let address = like.replace(['<', '>'], "");
                config.base_urls.insert(provider.id.into(), address);
            }
        }
        config
    }

    #[test]
    fn everybody_is_made_and_named() {
        for provider in all() {
            for vendor in [provider.id].iter().chain(provider.also) {
                let model = make(&format!("{vendor}:m"), &anywhere(), &Http::new()).unwrap();
                assert_eq!(model.name(), format!("{}:m", provider.id));
                let on_grid = match provider.speaks {
                    Speaks::Chat(chat) => chat.on_grid,
                    speaks => speaks == Speaks::Gemini,
                };
                let space = if on_grid { Space::Norm1000 } else { Space::Pixels };
                assert_eq!(model.space(), space, "{vendor}");
            }
        }
    }

    #[test]
    fn some_need_no_model() {
        for (spec, name) in [
            ("fake", "fake:scripted"),
            ("chatgpt:", "chatgpt:default"),
            ("codex", "chatgpt:default"),
            ("claude-code:", "claude-code:claude-sonnet-5-6"),
            (" OpenRouter : x/y:free ", "openrouter:x/y:free"),
        ] {
            assert_eq!(make(spec, &Config::default(), &Http::new()).unwrap().name(), name);
        }
        for (spec, why) in [
            ("grok:", "provider spec 'grok:' needs a model, e.g. grok:grok-4.7"),
            ("vllm", "provider spec 'vllm' needs a model, e.g. vllm:<model>"),
        ] {
            assert_eq!(error(spec), why);
        }
    }

    #[test]
    fn whoever_writes_lines_can_hold_a_conversation() {
        let talk = |spec: &str| conversation(spec, &anywhere(), &Http::new(), Box::new(|_| "SYS".into()));
        for provider in all() {
            let spec = format!("{}:m", provider.id);
            let Some(talk) = talk(&spec) else {
                assert!(matches!(provider.speaks, Speaks::GeminiComputer), "{spec}");
                continue;
            };
            let model = make(&spec, &anywhere(), &Http::new()).unwrap();
            assert_eq!((talk.name(), talk.space()), (&*spec, model.space()));
            let is_free = provider.is_their_own() || provider.id == "claude-code";
            assert_eq!(talk.reads_ahead(), is_free, "{spec}");
        }
        for spec in ["fake:demo", "acme:m", "openai", "openai-realtime:m"] {
            assert!(talk(spec).is_none(), "{spec}");
        }
    }

    #[test]
    fn a_vendor_nobody_knows_is_an_error_of_the_settings() {
        for spec in ["nonsense", ":", ":gpt", "open router:gpt", "gemini-live:x"] {
            let error = error(spec);
            let vendor = spec.split(':').next().unwrap();
            assert!(
                error.starts_with(&format!("unknown provider vendor '{vendor}'; known: abacus, aimlapi, ")),
                "{error}"
            );
        }
    }

    /// Nothing else is on the line behind the address, so one can press or copy it.
    #[test]
    fn a_plan_that_may_not_be_used_says_why_and_what_may() {
        assert_eq!(
            error("glm-coding-plan:glm-5.3"),
            "Z.ai allows GLM Coding Plan only in programming tools, and Dardo is none. Dardo does work with a key of \
             GLM. What Z.ai says: https://docs.z.ai/legal-agreement/subscription-terms\nTo take that one: dardo use zai"
        );
    }

    #[tokio::test]
    async fn an_address_or_a_key_that_is_not_usable_sends_nothing() {
        let away = env(&[("DARDO_OPENROUTER_BASE_URL", "http://example.com/v1")]);
        let config = Config {
            env: away,
            ..Config::default()
        };
        assert!(make("openrouter:m", &config, &Http::new()).is_err());

        let server = StubServer::start([Answer::ok("")]);
        for provider in all().filter(|provider| provider.needs_key()) {
            let key = provider.key.unwrap();
            // A model for computers is where the others are.
            let places = [provider.id, "gemini"].map(|id| (id.to_owned(), server.url("/v1")));
            let mut config = Config {
                base_urls: places.into(),
                ..Config::default()
            };
            // The second one as `[keys]` in the settings names it.
            for variable in [key.variables[0], "MY_KEY"] {
                config.key_envs.get_mut(key.id).unwrap().insert(0, variable.into());
                let model = make(&format!("{}:m", provider.id), &config, &Http::new()).unwrap();
                let error = reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap_err();
                let why = format!("no {} API key (dardo key {}, or set {variable})", key.of, key.id);
                assert_eq!(error.to_string(), why);
            }
        }
        assert!(server.requests().is_empty());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "local")]
    async fn codex_works_in_the_data_folder_with_the_effort_of_the_settings() {
        let stub = crate::testing::Stub::codex("chat 'wait 1'; finish");
        let config = Config {
            env: stub.env(),
            data_dir: stub.env().home().join("data"),
            codex_effort: "high".into(),
            ..Config::default()
        };
        let model = make("chatgpt:m", &config, &Http::new()).unwrap();
        reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap();
        assert!(stub.seen("folder")[0].ends_with("/data/chatgpt-workdir"));
        let asked = stub.messages().pop().unwrap();
        assert_eq!(
            (&asked["method"], &asked["params"]["effort"]),
            (&json!("turn/start"), &json!("high"))
        );
    }

    /// In their language, with the model that was asked and where they take another one.
    #[cfg(unix)]
    #[tokio::test]
    async fn both_ways_to_claude_code_say_why_it_does_not_think() {
        use crate::testing::Stub;
        use dardo_language::Written;
        use dardo_providers::Where;
        use futures_util::TryStreamExt;

        let spanish = Written::of("es").unwrap().texts();
        for (said, told) in [
            (
                "Not logged in · Please run /login",
                "Nadie ha iniciado sesión en Claude Code. Escribe «claude auth login» en un terminal e inicia sesión.",
            ),
            (
                "Model m not found",
                "Claude Code no tiene el modelo «m», o no para ti. Elige otro en los ajustes, en Modelos.",
            ),
        ] {
            let stub = Stub::claude(&format!("start; fail '\"result\":\"{said}\"'"));
            let config = Config {
                env: stub.env(),
                choose_in: Where::Settings,
                ..Config::default()
            };
            let (spec, http, timing) = ("claude-code:m", Http::new(), StreamTiming::start());
            let step = make(spec, &config, &http).unwrap();
            let planned = reply_to(&*step, "go", &[], &timing).await;
            let mut talk = conversation(spec, &config, &http, Box::new(|_| "SYS".into())).unwrap();
            talk.ready().await.unwrap();
            let answered: Result<Vec<String>, _> = talk.ask("go", &[], &timing).try_collect().await;
            for error in [planned.unwrap_err(), answered.unwrap_err()] {
                assert_eq!(error.told(spanish), told);
            }
        }
    }

    /// The bodies and the keys `vendor` was sent for each of `settings`.
    async fn asked(vendor: &str, vars: &[(&str, &str)], settings: Vec<Config>) -> Vec<(Value, Option<String>)> {
        let reply = || match vendor {
            "ollama" => lines(&[json!({"message": {"content": "wait 1\n"}, "done": true})]),
            _ => events(&[json!({"choices": [{"delta": {"content": "wait 1\n"}}]})]),
        };
        let server = StubServer::start(settings.iter().map(|_| reply()));
        let count = settings.len();
        for mut config in settings {
            config.base_urls.insert(vendor.into(), server.url("/v1"));
            config.env = env(vars);
            let model = make(&format!("{vendor}:m"), &config, &Http::new()).unwrap();
            reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap();
        }
        let keys = server
            .requests()
            .iter()
            .map(|r| r.header("authorization").map(str::to_owned))
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), count);
        sent(&server).into_iter().zip(keys).collect()
    }

    #[tokio::test]
    async fn a_server_of_the_users_gets_its_own_key_or_the_common_one() {
        let vars = [("OPENAI_COMPATIBLE_API_KEY", "common"), ("OLLAMA_API_KEY", "own")];
        for (vendor, key) in [
            ("openai-compatible", Some("Bearer common")),
            ("lmstudio", Some("Bearer common")),
            ("vllm", Some("Bearer common")),
            ("ollama", Some("Bearer own")),
        ] {
            assert_eq!(
                asked(vendor, &vars, vec![Config::default()]).await[0].1.as_deref(),
                key,
                "{vendor}"
            );
        }
        // A key meant for another server never goes to Ollama.
        assert_eq!(asked("ollama", &vars[..1], vec![Config::default()]).await[0].1, None);
    }

    #[tokio::test]
    async fn the_settings_decide_how_much_such_a_server_thinks() {
        let effort = Config {
            reasoning_effort: " low ".into(),
            ..Config::default()
        };
        let asked = asked("vllm", &[], vec![Config::default(), effort]).await;
        let efforts: Vec<_> = asked.iter().map(|(body, _)| &body["reasoning_effort"]).collect();
        assert_eq!(efforts, ["none", "low"]);
    }
}
