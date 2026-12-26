//! Everybody whose models the user can name, and what each needs to work.

use dardo_app::{Missing, Provider};
use dardo_kernel::Config;
use dardo_kernel::config::split_spec;
use dardo_kernel::recipient::recipients;
use dardo_models::accounts::Report;
use dardo_providers::{Found, Is, Offer, SignIn, Trouble, find};

/// What was found out about this Mac and its user.
pub struct Facts<'a> {
    pub config: &'a Config,
    pub accounts: &'a Report,
    pub ollama: &'a Found,
}

pub fn all(facts: &Facts) -> Vec<Provider> {
    let Facts {
        config,
        accounts,
        ollama,
    } = facts;
    let claude = accounts.claude.sign_in;
    let claude = Provider {
        missing: match claude {
            SignIn::NotInstalled => Some(Missing::Program),
            SignIn::No => Some(Missing::SignIn),
            // Whoever gave no clear answer may be signed in.
            SignIn::Yes | SignIn::WithApiKey | SignIn::Unknown | SignIn::NoAnswer => None,
        },
        ..one("claude-code", Is::Plan(claude), config)
    };
    let chatgpt = one("chatgpt", Is::Plan(accounts.chatgpt.sign_in), config);
    let ollama = one("ollama", Is::Server((*ollama).clone()), config);
    let mut all = vec![claude, chatgpt, ollama, called("fake", "Demo", Some(Trouble::Scripted))];
    let named = [&config.provider, &config.live_provider];
    all.extend(named.into_iter().filter_map(|model| without_a_key(model, config)));
    // Mostly one of them does both.
    all.dedup();
    all
}

/// One of the table, by what was found of it.
fn one(id: &str, is: Is, config: &Config) -> Provider {
    let provider = find(id).expect("the table has it");
    let problem = Offer { provider, is }.trouble(config.choose_in);
    called(provider.id, provider.name, problem)
}

fn called(vendor: &str, name: &str, problem: Option<Trouble>) -> Provider {
    Provider {
        vendor: vendor.into(),
        name: name.into(),
        problem,
        missing: None,
    }
}

/// Whose model this is, if they ask for a key.
fn without_a_key(model: &str, config: &Config) -> Option<Provider> {
    let missing = config.missing_key(model)?;
    let (vendor, name) = (split_spec(model).0, recipients([model], config).concat());
    Some(called(&vendor, &name, Some(missing.trouble(config.choose_in))))
}

#[cfg(test)]
mod tests {
    use dardo_models::accounts::Plan;
    use dardo_providers::{NoList, Offered, Where};

    use super::*;

    fn plan(sign_in: SignIn) -> Plan {
        Plan {
            sign_in,
            ..Plan::default()
        }
    }

    fn found(models: Result<&[&str], NoList>) -> Found {
        let offered = |name: &&str| Offered {
            id: name.to_string(),
            sees: None,
        };
        Found {
            address: String::new(),
            models: models.map(|names| names.iter().map(offered).collect()),
        }
    }

    /// Signed in to Claude Code only.
    fn providers(config: &Config, ollama: Result<&[&str], NoList>) -> Vec<Provider> {
        with_claude(SignIn::Yes, config, ollama)
    }

    fn with_claude(claude: SignIn, config: &Config, ollama: Result<&[&str], NoList>) -> Vec<Provider> {
        all(&Facts {
            config,
            accounts: &Report {
                programs: Default::default(),
                chatgpt: plan(SignIn::No),
                claude: plan(claude),
            },
            ollama: &found(ollama),
        })
    }

    /// As the user reads it.
    fn problem_of(vendor: &str, all: &[Provider]) -> Option<String> {
        let one = all.iter().find(|one| one.vendor == vendor).unwrap();
        one.problem.as_ref().map(Trouble::to_string)
    }

    #[test]
    fn each_says_what_stops_it() {
        let all = providers(&Config::default(), Err(NoList::Nobody));
        let names: Vec<_> = all.iter().map(|one| &*one.name).collect();
        assert_eq!(names, ["Claude Code", "ChatGPT", "Ollama", "Demo"]);
        let works: Vec<_> = all
            .iter()
            .filter(|one| one.problem.is_none())
            .map(|one| &*one.vendor)
            .collect();
        assert_eq!(works, ["claude-code"]);
        assert_eq!(
            problem_of("chatgpt", &all).as_deref(),
            Some("Nobody is signed in to Codex CLI. Type “codex login” in a terminal and sign in.")
        );
    }

    #[test]
    fn whoever_they_name_and_who_needs_a_key_is_said_with_what_to_do() {
        let named = |provider: &str, live: &str| Config {
            provider: provider.into(),
            live_provider: live.into(),
            choose_in: Where::Settings,
            ..Config::default()
        };
        for (provider, live, vendor, name) in [
            ("openai:gpt-6-luna", "off", "openai", "OpenAI"),
            ("openai:gpt-6-luna", "openai:gpt-6-luna", "openai", "OpenAI"),
            ("vercel:some/model", "off", "vercel", "Vercel"),
            (
                "ollama:qwen3-vl:4b",
                "gemini-live:gemini-live-1",
                "gemini-live",
                "Gemini",
            ),
        ] {
            let all = providers(&named(provider, live), Err(NoList::Nobody));
            let what = format!("{name} needs a key. Give it one in the settings, under Models.");
            assert_eq!(problem_of(vendor, &all), Some(what));
            assert_eq!(all.len(), 5, "{all:?}");
        }
        let mut with_a_key = named("openai:gpt-6-luna", "off");
        with_a_key.env = [("OPENAI_API_KEY".to_owned(), "k".to_owned())].into_iter().collect();
        assert_eq!(providers(&with_a_key, Err(NoList::Nobody)).len(), 4, "it is there");
    }

    #[test]
    fn of_claude_code_the_app_can_bring_what_is_surely_missing() {
        for (sign_in, missing) in [
            (SignIn::NotInstalled, Some(Missing::Program)),
            (SignIn::No, Some(Missing::SignIn)),
            (SignIn::NoAnswer, None),
            (SignIn::Unknown, None),
        ] {
            let all = with_claude(sign_in, &Config::default(), Err(NoList::Nobody));
            let found: Vec<_> = all
                .iter()
                .filter_map(|one| Some((&*one.vendor, one.missing?)))
                .collect();
            assert_eq!(found, Vec::from_iter(missing.map(|missing| ("claude-code", missing))));
        }
    }

    #[test]
    fn ollama_needs_a_model_that_sees() {
        for (pulled, problem) in [
            (Err(NoList::Nobody), "Ollama does not answer at "),
            (Ok(&["llama3:8b"][..]), "Ollama has no model that takes pictures, "),
            (Ok(&["llama3:8b", "gemma3:4b"]), ""),
        ] {
            let all = providers(&Config::default(), pulled);
            let said = problem_of("ollama", &all).unwrap_or_default();
            assert!(
                said.starts_with(problem) && said.is_empty() == problem.is_empty(),
                "{said}"
            );
        }
    }
}
