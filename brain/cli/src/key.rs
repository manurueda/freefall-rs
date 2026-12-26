//! `dardo key`: a key of the user's goes into the safe place of their system, or
//! away from there. It is asked for and never shown, and it is no argument: a
//! terminal keeps a history of those.

use dardo_http::Http;
use dardo_kernel::Config;
use dardo_kernel::config::{Env, KeyPlace, split_spec, whose_key};
use dardo_kernel::redact;
use dardo_kernel::vault::Vault;
use dardo_models::offers::look_with;
use dardo_models::unknown;
use dardo_providers::{NoList, NotOpen, Provider, Where, find, key_in};

use crate::args::Key;
use crate::{Failure, hidden, runtime, tell};

pub fn run(args: Key, env: Env) -> Result<(), Failure> {
    let config = args.settings.load(env)?;
    let whose = whose(&args.name, &config).map_err(Failure::Usage)?;
    let vault = config.env.vault().expect("the program brings the one of the system");
    if args.forget {
        tell(forget(&whose, &**vault)?);
        return Ok(());
    }
    let Some(typed) = hidden::line(&whose.asked())? else {
        return Ok(());
    };
    let key = typed_key(&typed).map_err(Failure::Usage)?;
    // Before anything can say it in an error.
    redact::remember([key.to_owned()]);
    let Some(tried) = runtime::run(tried(&whose, key, &config))? else {
        return Ok(());
    };
    let untried = tried.map_err(Failure::Other)?;
    vault.save(&whose.name, key)?;
    for line in saved(&whose, untried, &config, vault.name()) {
        tell(line);
    }
    Ok(())
}

fn typed_key(typed: &str) -> Result<&str, String> {
    match key_in(typed) {
        Ok(Some(key)) => Ok(key),
        Ok(None) => Err("there was no key. Nothing is saved".into()),
        Err(why) => Err(format!("{why} Nothing is saved.")),
    }
}

#[derive(Debug, PartialEq)]
struct Whose {
    /// The key is kept under this.
    name: String,
    /// As people write it.
    of: String,
    /// `None`: it is of a service that does not think.
    provider: Option<&'static Provider>,
}

fn whose(name: &str, config: &Config) -> Result<Whose, String> {
    let (vendor, _) = split_spec(name);
    let Some(provider) = find(&vendor) else {
        return match config.key_envs.contains_key(&vendor) {
            true => Ok(Whose {
                of: whose_key(&vendor).into(),
                name: vendor,
                provider: None,
            }),
            false => Err(unknown(&vendor).to_string()),
        };
    };
    let Some(name) = provider.key_name() else {
        let Provider { id, name, .. } = provider;
        return Err(format!(
            "{name} takes no key: it uses the plan that you have. To think with it: dardo use {id}"
        ));
    };
    let of = match provider.is_their_own() {
        true => provider.name,
        false => whose_key(name),
    };
    Ok(Whose {
        name: name.into(),
        of: of.into(),
        provider: Some(provider),
    })
}

impl Whose {
    fn asked(&self) -> String {
        let page = self.provider.and_then(|provider| provider.key?.page);
        let made = page.map(|page| format!(" (made at {page})")).unwrap_or_default();
        format!(
            "The key of {}{made}. Nothing shows while you type or paste it:",
            self.of
        )
    }
}

/// Asks the service itself, which costs nothing. An error: it does not take the key.
/// A sentence: nobody could say it.
async fn tried(whose: &Whose, key: &str, config: &Config) -> Result<Option<String>, String> {
    let Some(provider) = whose.provider else {
        return Ok(None);
    };
    let found = look_with(Some(key), provider, config, &Http::new()).await;
    match found.models {
        Err(NoList::Key { said, .. }) => Err(format!(
            "{} does not take this key, so it is not saved ({said})",
            whose.of
        )),
        Err(NoList::Nobody) => Ok(Some(format!(
            "Nobody has tried it: nothing answers at {}.",
            found.address
        ))),
        Err(NoList::Address(why)) => {
            let what_to_do = provider.no_address(why, Where::Terminal);
            Ok(Some(format!("Nobody has tried it: {what_to_do}")))
        }
        Ok(_) | Err(NoList::Status(_) | NoList::Other) => Ok(None),
    }
}

fn saved(whose: &Whose, untried: Option<String>, config: &Config, place: &str) -> Vec<String> {
    let mut lines = vec![format!("The key of {} is in {place} now.", whose.of)];
    lines.extend(untried);
    if let Some(KeyPlace::Variable(name)) = config.key_place(&whose.name) {
        lines.push(format!("But {name} is set in your environment, and it counts first."));
    }
    let thinks = find(&split_spec(&config.provider).0);
    if let Some(provider) = whose.provider.filter(|_| thinks != whose.provider) {
        lines.push(format!("To think with it: dardo use {}", provider.id));
    }
    lines
}

fn forget(whose: &Whose, vault: &dyn Vault) -> Result<String, NotOpen> {
    let (of, place) = (&whose.of, vault.name());
    if !vault.names()?.contains(&whose.name) {
        return Ok(format!("There is no key of {of} in {place}."));
    }
    vault.forget(&whose.name)?;
    Ok(format!("The key of {of} is no longer in {place}."))
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::testing::MemoryVault;

    use super::*;
    use crate::access::testing::config;

    fn found(name: &str) -> Whose {
        whose(name, &Config::default()).unwrap()
    }

    #[test]
    fn a_key_is_kept_by_the_name_that_it_is_read_by() {
        for (typed, name, of) in [
            ("openai", "openai", "OpenAI"),
            ("Grok", "xai", "xAI"),
            ("google", "gemini", "Gemini"),
            ("openrouter:some/model", "openrouter", "OpenRouter"),
            // One of the user's servers may have another than the next.
            ("vllm", "vllm", "vLLM"),
            ("ollama", "ollama", "Ollama"),
            ("typesafe", "typesafe", "TypeSafe"),
        ] {
            let whose = found(typed);
            assert_eq!((&*whose.name, &*whose.of), (name, of), "{typed}");
        }
        for (typed, why) in [
            (
                "claude-code",
                "Claude Code takes no key: it uses the plan that you have.",
            ),
            (
                "supergrok",
                "xAI allows SuperGrok, X Premium and Cursor only in programs that it names, and Dardo is none of them. ",
            ),
            ("nobody", "unknown provider vendor 'nobody'; known: "),
        ] {
            let said = whose(typed, &Config::default()).unwrap_err();
            assert!(said.starts_with(why), "{said}");
        }
    }

    #[test]
    fn what_is_no_key_is_not_saved() {
        for (typed, key) in [
            (" sk-abc\n", Ok("sk-abc")),
            ("\n", Err("there was no key. Nothing is saved")),
            (
                "sk abc",
                Err("That is no key: it has a space in it, or a sign that no key has. Nothing is saved."),
            ),
        ] {
            assert_eq!(typed_key(typed), key.map_err(String::from));
        }
    }

    #[test]
    fn the_question_says_where_a_key_is_made() {
        let asked = found("groq").asked();
        assert!(asked.starts_with("The key of Groq (made at https://"), "{asked}");
        let own = "The key of vLLM. Nothing shows while you type or paste it:";
        assert_eq!(found("vllm").asked(), own);
    }

    #[tokio::test]
    async fn a_key_that_the_service_refuses_is_not_saved() {
        let said = async |answer: Option<Answer>| {
            let server = StubServer::start(answer);
            let config = config(&[("DARDO_GROQ_BASE_URL", &server.url("/v1"))]);
            let said = tried(&found("groq"), "gsk-typed", &config).await;
            let sent = server
                .requests()
                .first()
                .and_then(|r| r.header("authorization").map(str::to_owned));
            (said, sent)
        };
        let (refused, sent) = said(Some(Answer::status(
            401,
            r#"{"error": {"message": "Invalid API Key"}}"#,
        )))
        .await;
        let why = refused.unwrap_err();
        assert!(
            why.starts_with("Groq does not take this key, so it is not saved ("),
            "{why}"
        );
        assert_eq!(sent.as_deref(), Some("Bearer gsk-typed"));
        assert_eq!(said(Some(Answer::ok(r#"{"data": []}"#))).await.0, Ok(None));
        let (away, _) = said(None).await;
        assert!(
            away.unwrap()
                .unwrap()
                .starts_with("Nobody has tried it: nothing answers at http")
        );
        let azure = tried(&found("azure"), "k", &config(&[])).await.unwrap().unwrap();
        assert!(
            azure.starts_with("Nobody has tried it: Microsoft Foundry needs an address, "),
            "{azure}"
        );
    }

    #[test]
    fn it_says_where_the_key_is_and_what_counts_before_it() {
        let lines = |name, vars: &[(&str, &str)]| saved(&found(name), None, &config(vars), "your Keychain");
        assert_eq!(
            lines("groq", &[("GROQ_API_KEY", "other")]),
            [
                "The key of Groq is in your Keychain now.",
                "But GROQ_API_KEY is set in your environment, and it counts first.",
                "To think with it: dardo use groq",
            ]
        );
        assert_eq!(lines("typesafe", &[]), ["The key of TypeSafe is in your Keychain now."]);
    }

    #[test]
    fn a_key_can_be_forgotten() {
        let vault = MemoryVault::with(&[("xai", "k")]);
        let said = || forget(&found("grok"), &vault).unwrap();
        assert_eq!(said(), "The key of xAI is no longer in the test's memory.");
        assert_eq!(said(), "There is no key of xAI in the test's memory.");
    }
}
