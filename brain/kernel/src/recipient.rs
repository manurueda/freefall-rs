//! Who gets what a model is sent, by the name people know.

use dardo_providers::{find, ollama};
use url::Url;

use crate::config::{Config, split_spec};
use crate::egress::{Job, is_local, speech_is_local};

/// How the names of models begin that only one company makes, and who that is.
const FAMILIES: [(&[&str], &str); 10] = [
    (&["gpt-", "chatgpt-"], "OpenAI"),
    (&["claude"], "Anthropic"),
    (&["gemini", "gemma"], "Google"),
    (&["grok"], "xAI"),
    (&["kimi"], "Moonshot AI"),
    (&["deepseek"], "DeepSeek"),
    (&["qwen"], "Alibaba Cloud"),
    (
        &["mistral", "ministral", "magistral", "devstral", "codestral", "pixtral"],
        "Mistral",
    ),
    (&["llama"], "Meta"),
    (&["glm"], "Zhipu AI"),
];

/// Everybody who gets something from these models, once each.
pub fn recipients<'a>(specs: impl IntoIterator<Item = &'a str>, config: &Config) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for name in specs.into_iter().filter_map(|spec| recipient(spec, config)) {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all
}

/// Who thinks with this model, for a sentence about them: "Claude", "OpenAI".
pub fn thinker(spec: &str) -> String {
    let (vendor, _) = split_spec(spec);
    find(&vendor).map_or(vendor, |provider| provider.thinker().into())
}

/// A company, or a server on another computer. `None`: it stays on this one.
/// A vendor nobody knows here is named as the settings name it.
fn recipient(spec: &str, config: &Config) -> Option<String> {
    let (vendor, rest) = split_spec(spec);
    if vendor.is_empty() || is_local(Job::Decider, spec, config) || speech_is_local(spec, config) {
        return None;
    }
    if vendor == "structured" {
        return recipient(rest, config);
    }
    if matches!(vendor.as_str(), "jev" | "typesafe") && split_spec(rest).0 == "openrouter" {
        return Some("OpenRouter".into());
    }
    if let Some((id, server)) = server(&vendor) {
        if ollama::in_its_cloud(rest) {
            return Some("Ollama".into());
        }
        let address = config.base_url_unchecked(id);
        let host = Url::parse(&address).ok()?.host_str()?.to_owned();
        return Some(format!("the {server} server at {host}"));
    }
    let Some(provider) = find(&vendor) else {
        return Some(other_company(&vendor).map_or(vendor, str::to_owned));
    };
    let company = provider.company;
    match maker(rest).filter(|_| provider.passes_on) {
        Some(maker) if maker != company => Some(format!("{company} ({maker} model)")),
        _ => Some(company.into()),
    }
}

/// Whose a service is that only listens, talks or judges.
fn other_company(vendor: &str) -> Option<&'static str> {
    Some(match vendor {
        "openai-realtime" | "realtime" | "openai-decisions" | "decisions" => "OpenAI",
        "gemini-live" | "gemini-duplex" | "gemini-decision" => "Google",
        "dashscope" | "qwen" | "qwen-omni" => "Alibaba Cloud",
        "jev" | "typesafe" => "TypeSafe",
        _ => return None,
    })
}

/// Who made a model that somebody else passes on: `google/gemini-3.1-flash-lite`. Some name
/// who runs it for them there, and one of them also where: `azure:global/gpt-6-luna`. Others
/// name nobody: `gpt-6-luna`.
fn maker(model: &str) -> Option<&'static str> {
    let Some((maker, _)) = model.split_once('/') else {
        return maker_of_family(model);
    };
    let maker = maker.split_once(':').map_or(maker, |(maker, _)| maker);
    Some(match maker.to_ascii_lowercase().as_str() {
        "google" => "Google",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "meta-llama" | "meta" => "Meta",
        "mistralai" | "mistral" => "Mistral",
        "qwen" => "Alibaba Cloud",
        "x-ai" | "xai" => "xAI",
        "deepseek" => "DeepSeek",
        "moonshotai" => "Moonshot AI",
        "z-ai" => "Zhipu AI",
        "amazon" => "Amazon",
        "microsoft" | "azure" => "Microsoft",
        "cohere" => "Cohere",
        _ => return None,
    })
}

fn maker_of_family(model: &str) -> Option<&'static str> {
    let model = model.to_ascii_lowercase();
    let is_its = |(begins, _): &&(&[&str], &str)| begins.iter().any(|word| model.starts_with(word));
    FAMILIES.iter().find(is_its).map(|(_, maker)| *maker)
}

/// A program that the user runs, here or on another computer: what the settings
/// call it, and people.
fn server(vendor: &str) -> Option<(&'static str, &'static str)> {
    if vendor == "nemotron" {
        return Some(("nemotron", "Nemotron"));
    }
    let provider = find(vendor).filter(|provider| provider.is_their_own())?;
    Some((provider.id, provider.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(spec: &str, urls: &[(&str, &str)]) -> Option<String> {
        let mut config = Config::default();
        let urls = urls.iter().map(|(vendor, url)| (vendor.to_string(), url.to_string()));
        config.base_urls.extend(urls);
        recipient(spec, &config)
    }

    #[test]
    fn a_company_is_named_as_people_know_it() {
        for (spec, name) in [
            ("openai:gpt-6-luna", "OpenAI"),
            ("claude-code:opus", "Anthropic"),
            ("gemini-decision:x", "Google"),
            ("groq:whisper-large-v3", "Groq"),
            // Alibaba made this one, and gets nothing of it.
            ("groq:qwen/qwen3.8-27b", "Groq"),
            ("grok:grok-4.7", "xAI"),
            ("qwen-omni", "Alibaba Cloud"),
            ("jev", "TypeSafe"),
            ("someco:model", "someco"),
            // Who passes it on, and who made it.
            ("openrouter:google/gemini-3.1-flash-lite", "OpenRouter (Google model)"),
            (
                "structured:openrouter:google/gemini-2.5-flash",
                "OpenRouter (Google model)",
            ),
            ("jev:openrouter:typesafe/jev-1.14", "OpenRouter"),
            // Who runs it for them, and where.
            ("requesty:azure/gpt-6-luna", "Requesty (Microsoft model)"),
            ("requesty:azure:global/gpt-6-luna", "Requesty (Microsoft model)"),
            // They leave out who made it, and its family tells that.
            ("mammouth:kimi-k2.5", "Mammouth AI (Moonshot AI model)"),
            ("cortecs:gpt-6-luna", "Cortecs (OpenAI model)"),
            ("abacus:claude-haiku-5-5", "Abacus.AI (Anthropic model)"),
            ("poe:Claude-Sonnet-4.6", "Poe (Anthropic model)"),
            ("opencode:qwen3.8-omni-flash", "OpenCode (Alibaba Cloud model)"),
            ("poe:Magistral-Medium-1.2", "Poe (Mistral model)"),
            ("poe:Assistant", "Poe"),
            // Only the beginning of the whole name counts.
            ("huggingface:llamas-of-peru/reads", "Hugging Face"),
            ("perplexity:perplexity/deepseek-v4.1-flash-1214", "Perplexity"),
            // Whoever runs it by themselves keeps it.
            ("regolo:mistral-small-4-119b", "Seeweb"),
            // Asked of the Ollama on this computer, which passes it on.
            ("ollama:gemma4:cloud", "Ollama"),
            ("structured:ollama:gemma4:31b-cloud", "Ollama"),
            ("openai-compatible:gemma4:cloud", "Ollama"),
        ] {
            assert_eq!(named(spec, &[]).as_deref(), Some(name), "{spec}");
        }
    }

    #[test]
    fn whoever_thinks_has_a_short_name() {
        for (spec, name) in [
            ("claude-code:claude-opus-5-6", "Claude"),
            ("chatgpt", "ChatGPT"),
            ("grok:grok-4.7", "Grok"),
            ("ollama:qwen3-vl:4b", "Ollama"),
            ("someco:model", "someco"),
        ] {
            assert_eq!(thinker(spec), name);
        }
    }

    #[test]
    fn whoever_names_nobody_sends_something_to_anthropic_alone() {
        let config = Config::default();
        let Config {
            provider,
            decider,
            stt,
            live_provider,
            grounder,
            ..
        } = &config;
        let all = [provider, decider, stt, live_provider, grounder].map(String::as_str);
        assert_eq!(recipients(all, &config), ["Anthropic"]);
    }

    #[test]
    fn what_stays_on_this_computer_has_no_recipient() {
        for spec in [
            "",
            "local",
            "fake:demo",
            "off",
            "whisper-local",
            "parakeet:v3",
            "cohere:transcribe-2-nano",
            "ollama:qwen2.5vl:7b",
            "nemotron",
        ] {
            assert_eq!(named(spec, &[]), None, "{spec}");
        }
        assert_eq!(named("vllm:x", &[("vllm", "http://[::1]:8000/v1")]), None);
    }

    #[test]
    fn a_server_on_another_computer_is_named_with_its_address() {
        let at = |vendor| [(vendor, "http://gpu-box.lan:8000/v1")];
        assert_eq!(
            named("nemotron", &at("nemotron")).as_deref(),
            Some("the Nemotron server at gpu-box.lan")
        );
        assert_eq!(
            named("structured:ollama:x", &at("ollama")).as_deref(),
            Some("the Ollama server at gpu-box.lan")
        );
        assert_eq!(
            named("llama.cpp:x", &at("llama-cpp")).as_deref(),
            Some("the llama.cpp server at gpu-box.lan")
        );
        // Even here: it hands on what it gets.
        assert_eq!(
            named("litellm:x", &[]).as_deref(),
            Some("the LiteLLM server at localhost")
        );
    }

    #[test]
    fn nobody_is_named_twice() {
        let specs = ["claude-code:a", "openai:b", "local", "anthropic:c", "openai:d"];
        assert_eq!(recipients(specs, &Config::default()), ["Anthropic", "OpenAI"]);
    }
}
