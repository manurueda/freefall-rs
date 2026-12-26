//! Whom the user wants to think from now on: what they wrote or picked, and the settings
//! that it takes.

use std::path::Path;

use dardo_http::Http;
use dardo_kernel::Config;
use dardo_kernel::config::{ConfigError, Written, base_of, split_spec, write_settings};
use dardo_providers::{Provider, Trouble, find};

use crate::make::make;
use crate::offers::look;

#[derive(Debug, PartialEq, Eq)]
pub struct Chosen {
    /// `vendor:model`, by the names of the table.
    pub spec: String,
    /// If they gave one: the name of it in the settings, and where that is.
    pub address: Option<(&'static str, String)>,
}

impl Chosen {
    /// Into a file of settings, with every other line as it was.
    pub fn write(&self, file: &Path) -> Result<(), ConfigError> {
        let provider = Written {
            name: "provider",
            of: None,
            value: &self.spec,
        };
        let address = self.address.as_ref().map(|(place, value)| Written {
            name: "base_urls",
            of: Some(place),
            value,
        });
        let settings: Vec<_> = [provider].into_iter().chain(address).collect();
        write_settings(file, &settings)
    }
}

/// Why nobody can be chosen by that.
#[derive(Debug, PartialEq, Eq)]
pub enum Unclear {
    /// What they wrote, or what their settings say.
    Wrong(ConfigError),
    Not(Trouble),
}

impl From<ConfigError> for Unclear {
    fn from(why: ConfigError) -> Unclear {
        Unclear::Wrong(why)
    }
}

/// By what they wrote. `spec`: `vendor:model`, or a vendor alone. `address`: where it is, if
/// the settings do not know that. They know it afterwards.
pub async fn choose(spec: &str, address: Option<&str>, config: &mut Config, http: &Http) -> Result<Chosen, Unclear> {
    let (vendor, model) = split_spec(spec);
    let Some(provider) = find(&vendor) else {
        // The demo is one, too.
        make(spec, config, http)?;
        return Ok(Chosen {
            spec: spec.into(),
            address: None,
        });
    };
    if address.is_some() && provider.is_a_plan() {
        return Err(ConfigError::new(format!("{} is at no address", provider.name)).into());
    }
    let chosen = choose_from(provider, model, address, config, http).await;
    chosen.map_err(|trouble| match trouble {
        // The settings know more ways out of that, for whoever writes them.
        Trouble::NoAddress { .. } => config
            .access(provider)
            .err()
            .map_or(Unclear::Not(trouble), Unclear::Wrong),
        _ => Unclear::Not(trouble),
    })
}

/// One of the table. `model`: empty for the one to start with.
pub(crate) async fn choose_from(
    provider: &'static Provider,
    model: &str,
    address: Option<&str>,
    config: &mut Config,
    http: &Http,
) -> Result<Chosen, Trouble> {
    let address = address.map(|address| moves(provider, address, config));
    if !provider.is_a_plan() {
        let there = config.address_of(provider);
        there.map_err(|why| provider.no_address(why, config.choose_in))?;
    }
    let model = match model {
        "" => first_of(provider, config, http).await?,
        model => model.into(),
    };
    Ok(Chosen {
        spec: format!("{}:{model}", provider.id),
        address,
    })
}

/// The settings have this address from now on. By its name there.
pub(crate) fn moves(provider: &Provider, address: &str, config: &mut Config) -> (&'static str, String) {
    let (place, address) = (provider.place(), base_of(address).to_owned());
    config.base_urls.insert(place.into(), address.clone());
    (place, address)
}

/// The one to start with. Of a server of the user's, one that it has.
async fn first_of(provider: &'static Provider, config: &Config, http: &Http) -> Result<String, Trouble> {
    if let Some(start) = provider.start {
        return Ok(start.into());
    }
    let found = look(provider, config, http).await;
    if let Some(trouble) = found.trouble(provider, config.choose_in) {
        return Err(trouble);
    }
    match &found.that_see(provider)[..] {
        [only] if provider.is_their_own() => Ok(only.to_string()),
        [first, ..] if provider.id == "ollama" => Ok(first.to_string()),
        models => Err(Trouble::WhichModel {
            of: provider.name,
            models: models.iter().map(|model| model.to_string()).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::{Answer, StubServer};
    use serde_json::json;

    use super::*;

    async fn chosen(spec: &str, address: Option<&str>) -> Result<Chosen, Unclear> {
        choose(spec, address, &mut Config::default(), &Http::new()).await
    }

    /// Where a server with these models is.
    fn serving(models: &[&str]) -> String {
        let models: Vec<_> = models.iter().map(|id| json!({"id": id})).collect();
        StubServer::start([Answer::ok(json!({"data": models}).to_string())]).url("/v1")
    }

    fn at(spec: &str, place: &'static str, address: &str) -> Chosen {
        Chosen {
            spec: spec.into(),
            address: Some((place, address.into())),
        }
    }

    #[tokio::test]
    async fn a_name_is_enough_where_somebody_knows_the_model_to_start_with() {
        for (written, spec) in [
            ("openai", "openai:gpt-6-luna"),
            ("Grok:grok-x", "xai:grok-x"),
            ("claude-code", "claude-code:claude-sonnet-5-6"),
            ("fake:demo", "fake:demo"),
        ] {
            let expected = Chosen {
                spec: spec.into(),
                address: None,
            };
            assert_eq!(chosen(written, None).await, Ok(expected));
        }
    }

    #[tokio::test]
    async fn a_server_of_the_users_is_asked_which_it_has() {
        let one = serving(&["my/model"]);
        // As they copied it, with the end of one request.
        let copied = format!("{one}/chat/completions/");
        assert_eq!(
            chosen("vllm", Some(&copied)).await,
            Ok(at("vllm:my/model", "vllm", &one))
        );
        let ollama = serving(&["llama3:8b", "qwen3-vl:4b", "gemma3:4b"]);
        assert_eq!(
            chosen("ollama", Some(&ollama)).await,
            Ok(at("ollama:qwen3-vl:4b", "ollama", &ollama))
        );
        let several = serving(&["a", "b", "c"]);
        let which = Trouble::WhichModel {
            of: "LM Studio",
            models: ["a", "b", "c"].map(String::from).into(),
        };
        assert_eq!(chosen("lmstudio", Some(&several)).await, Err(Unclear::Not(which)));
        let nobody = StubServer::start([]).url("/v1");
        let away = find("lmstudio").unwrap().away(&nobody);
        assert_eq!(chosen("lmstudio", Some(&nobody)).await, Err(Unclear::Not(away)));
    }

    #[tokio::test]
    async fn the_address_is_that_of_the_service_whose_key_it_takes() {
        let proxy = "https://proxy.example/v1beta";
        let mut config = Config::default();
        let chosen = choose("gemini-computer-use:m", Some(proxy), &mut config, &Http::new()).await;
        assert_eq!(chosen, Ok(at("gemini-computer-use:m", "gemini", proxy)));
        assert_eq!(config.base_urls["gemini"], proxy);
    }

    #[tokio::test]
    async fn who_cannot_be_chosen_is_told_why() {
        for (spec, address, why) in [
            ("azure", None, "Microsoft Foundry needs an address, such as "),
            (
                "vllm:m",
                Some("http://far.example/v1"),
                "base URL for \"vllm\" uses cleartext http://",
            ),
            (
                "claude-code",
                Some("https://far.example"),
                "Claude Code is at no address",
            ),
            (
                "nobody",
                Some("https://far.example"),
                "unknown provider vendor 'nobody'; known: ",
            ),
            (
                "supergrok",
                None,
                "xAI allows SuperGrok, X Premium and Cursor only in programs that it names, and Dardo is none of them. ",
            ),
        ] {
            let Err(Unclear::Wrong(said)) = chosen(spec, address).await else {
                panic!("{spec}")
            };
            assert!(said.to_string().starts_with(why), "{said}");
        }
    }
}
