//! The models that somebody offers, as their own list says: a service, or a server
//! that the user runs. Nobody is charged for it, and it says whether a key is good.

use std::time::Duration;

use dardo_http::{Http, HttpError, Problem, json_body};
use dardo_kernel::Config;
use dardo_kernel::config::is_loopback_url;
use dardo_providers::{Found, NoList, Offered, Provider, Speaks, bare_model, find};
use serde_json::Value;
use tokio::time::Instant;

use crate::anthropic;
use crate::endpoint::{key_header, without_server};
use crate::meant::Meant;

/// One on this computer answers at once, unless it is loading a model.
const HERE: Duration = Duration::from_secs(2);
const ELSEWHERE: Duration = Duration::from_secs(10);

pub async fn look_at_ollama(config: &Config, http: &Http) -> Found {
    look(find("ollama").expect("it is in the table"), config, http).await
}

/// With the key that the settings have, if there is one: some lists are for
/// everybody.
pub async fn look(provider: &Provider, config: &Config, http: &Http) -> Found {
    let access = config.access(provider);
    let key = access
        .as_ref()
        .ok()
        .and_then(|access| access.key.clone().ok().flatten());
    look_with(key, provider, config, http).await
}

/// With this key, whichever the settings have.
pub async fn look_with(key: Option<&str>, provider: &Provider, config: &Config, http: &Http) -> Found {
    match config.address_of(provider) {
        Ok(address) => Found {
            models: list(provider, &address, key, http).await,
            address,
        },
        Err(why) => Found {
            address: String::new(),
            models: Err(NoList::Address(why)),
        },
    }
}

/// A list that says more is asked for first, where the table has one. The usual one follows
/// only if somebody is there without it, and in the time that is left: nobody waits longer
/// for two than for one.
async fn list(provider: &Provider, address: &str, key: Option<&str>, http: &Http) -> Result<Vec<Offered>, NoList> {
    let limit = if is_loopback_url(address) { HERE } else { ELSEWHERE };
    let until = Instant::now() + limit;
    let ask = async |url: String| {
        let body = answer(provider, &url, key, until - Instant::now(), http).await?;
        listed(provider, address, &body)
    };
    if let Some(path) = provider.list {
        let root = address.strip_suffix("/v1").unwrap_or(address);
        match ask(format!("{root}{path}")).await {
            // Somebody is there, and may be older than that list.
            Err(NoList::Status(_) | NoList::Other) => {}
            said => return said,
        }
    }
    // These two give a page of some, unless they are asked for more.
    let all = match provider.speaks {
        Speaks::Messages => "?limit=1000",
        Speaks::Gemini | Speaks::GeminiComputer => "?pageSize=1000",
        _ => "",
    };
    ask(format!("{address}/models{all}")).await
}

/// What is there. `Null`: a page that is no JSON.
async fn answer(
    provider: &Provider,
    url: &str,
    key: Option<&str>,
    limit: Duration,
    http: &Http,
) -> Result<Value, NoList> {
    let mut request = http.get(url).timeout(limit);
    if let Some(key) = key {
        let (name, value) = key_header(provider, key);
        request = request.header(name, value);
    }
    if provider.speaks == Speaks::Messages {
        let (name, value) = anthropic::VERSION;
        request = request.header(name, value);
    }
    let answer = http.send(request).await;
    let answer = answer.map_err(|why| instead(&why, url, key.is_some()))?;
    Ok(json_body(answer).await.unwrap_or_default())
}

/// `url`: what was asked for.
fn instead(why: &HttpError, url: &str, was_sent: bool) -> NoList {
    let said = why.to_string();
    let is_the_key = |code| Meant::of(Some(code), without_server(&said)) == Some(Meant::Key);
    match (why.code(), why.problem) {
        // On a Mac the system itself listens at port 5000, for AirPlay, and refuses everything
        // without a word. A server of models that wants a key says so.
        (Some(403), _) if why.says_nothing() && is_loopback_url(url) => NoList::Nobody,
        (Some(code), _) if is_the_key(code) => NoList::Key { was_sent, said },
        (Some(code), _) => NoList::Status(code),
        (None, Problem::Unusable) => NoList::Other,
        (None, _) => NoList::Nobody,
    }
}

/// Most have it as OpenAI does, Google calls it `models`, and with some it is all
/// there is.
fn listed(provider: &Provider, address: &str, body: &Value) -> Result<Vec<Offered>, NoList> {
    let list = match body {
        Value::Array(_) => Some(body),
        _ => body.get("data").or_else(|| body.get("models")),
    };
    let models = match list {
        Some(Value::Array(models)) => &models[..],
        // Ollama without a model.
        Some(Value::Null) => &[],
        _ => return Err(NoList::Other),
    };
    let owners: Vec<_> = models.iter().map(|model| model["owned_by"].as_str()).collect();
    if !provider.answers_at(address, &owners) {
        return Err(NoList::Nobody);
    }
    // An older llama.cpp has both, of the same models, and only `models` says what they can.
    let beside = body.get("data").and(body["models"].as_array());
    let twin = |model| beside?.iter().find(|other| id_of(other) == id_of(model));
    let offered = |model| offered(provider, model, twin(model));
    let stay_here = models.iter().filter(|model| !is_elsewhere(provider, model));
    Ok(stay_here.filter_map(offered).collect())
}

/// Jan lists the models of services, too, that the user connected there. What goes to one of
/// them leaves the computer, and Dardo says of Jan that nothing does. Whoever wants such a
/// service has a row for it.
fn is_elsewhere(provider: &Provider, model: &Value) -> bool {
    provider.id == "jan" && model["owned_by"] == "remote"
}

/// `twin`: what a second list says of it. `None`: it has no name, or nobody can talk with it.
fn offered(provider: &Provider, model: &Value, twin: Option<&Value>) -> Option<Offered> {
    let id = id_of(model)?;
    let said: Vec<_> = [model].into_iter().chain(twin).collect();
    let sees = |model: &&Value| sees(model).or_else(|| its_words_tell(provider, model));
    said.iter().all(|model| talks(provider, model)).then(|| Offered {
        id: id.into(),
        // What one of them says counts, and a yes before a no.
        sees: said.iter().filter_map(sees).max(),
    })
}

fn id_of(model: &Value) -> Option<&str> {
    let names = [&model["id"], &model["name"], &model["key"]];
    names.into_iter().find_map(Value::as_str).map(bare_model)
}

/// Whether one can hold a conversation with it. A server of the user's may list others, too,
/// which embed, judge or hear. A service on the web has words of its own for those.
fn talks(provider: &Provider, model: &Value) -> bool {
    let embeds = is_a(model, "embedding") || is_a(model, "embeddings");
    // oMLX and Xinference have a type for each, and these two write.
    let is_else = model["model_type"].is_string() && !is_a(model, "vlm") && !is_a(model, "llm");
    match (provider.speaks, model["capabilities"].as_array()) {
        // The others have another word for it, such as `chat`.
        (Speaks::Ollama, Some(can)) => can.iter().any(|word| word == "completion"),
        _ => !provider.is_their_own() || !embeds && !is_else,
    }
}

/// By a word for each thing that it can, or for what it is. A yes counts before a no: a `vlm`
/// of LM Studio may have a list that only says that it uses tools.
fn its_words_tell(provider: &Provider, model: &Value) -> Option<bool> {
    let lists = [&model["capabilities"], &model["labels"], &model["model_ability"]];
    let can = lists.into_iter().find_map(Value::as_array);
    // `image` is none of them: such a model of Ollama makes pictures.
    let is_to_see = |word: &Value| word == "vision" || word == "multimodal";
    if is_a(model, "vlm") || can.is_some_and(|can| can.iter().any(is_to_see)) {
        return Some(true);
    }
    // A service on the web lists other things there.
    let says_no = provider.is_their_own() && (can.is_some() || is_a(model, "llm"));
    says_no.then_some(false)
}

/// Xinference writes it in capitals.
fn is_a(model: &Value, kind: &str) -> bool {
    let kinds = [&model["type"], &model["model_type"]];
    let mut kinds = kinds.into_iter().filter_map(Value::as_str);
    kinds.any(|it| it.eq_ignore_ascii_case(kind))
}

/// No two of them say it in the same way, and some do not say it at all.
fn sees(model: &Value) -> Option<bool> {
    let flags = [
        &model["capabilities"]["vision"],
        &model["capabilities"]["image_input"]["supported"],
        &model["supports_image_in"],
        &model["supports_vision"],
        &model["vision"],
    ];
    let lists = [
        &model["input_modalities"],
        &model["architecture"]["input_modalities"],
        &model["modalities"]["input"],
    ];
    let flag = flags.into_iter().find_map(Value::as_bool);
    let reads = || lists.into_iter().find_map(Value::as_array);
    flag.or_else(|| Some(reads()?.iter().any(|kind| kind == "image")))
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::{Answer, StubServer};
    use dardo_providers::NoAddress;

    use super::*;
    use crate::testing::env;

    const MODELS: &str = r#"{"object": "list", "data": [{"id": "m"}]}"#;

    /// What is found where nothing else is than these answers.
    async fn found(
        vendor: &str,
        answers: impl IntoIterator<Item = Answer>,
        vars: &[(&str, &str)],
    ) -> (Found, StubServer) {
        let server = StubServer::start(answers);
        let name = format!("DARDO_{}_BASE_URL", vendor.to_uppercase());
        let at = server.url("/v1");
        let config = Config {
            env: env(&[vars, &[(&name, &at)]].concat()),
            ..Config::default()
        };
        (look(find(vendor).unwrap(), &config, &Http::new()).await, server)
    }

    fn model(id: &str, sees: Option<bool>) -> Offered {
        Offered { id: id.into(), sees }
    }

    fn asked(server: &StubServer) -> Vec<String> {
        server.requests().into_iter().map(|request| request.path).collect()
    }

    /// A second question goes out only to somebody who is there and has no such list.
    #[tokio::test]
    async fn the_list_that_says_more_is_asked_for_first() {
        let keys = [("OLLAMA_API_KEY", "k"), ("OPENAI_COMPATIBLE_API_KEY", "k")];
        let better = r#"{"models": [{"name": "better", "capabilities": ["completion", "vision"]}]}"#;
        let refused = NoList::Key {
            was_sent: true,
            said: "HTTP 401 from 127.0.0.1: no".into(),
        };
        let usual = || Ok(vec![model("m", None)]);
        for (vendor, path) in [
            ("ollama", "/api/tags"),
            ("lmstudio", "/api/v1/models"),
            ("localai", "/v1/models/capabilities"),
        ] {
            let both = &[path, "/v1/models"][..];
            for (first, models, paths) in [
                (Answer::ok(better), Ok(vec![model("better", Some(true))]), &both[..1]),
                (Answer::ok(r#"{"models": []}"#), Ok(vec![]), &both[..1]),
                (Answer::status(401, "no"), Err(refused.clone()), &both[..1]),
                (Answer::status(404, "404 page not found"), usual(), both),
                (Answer::status(500, "went wrong"), usual(), both),
                (Answer::ok("<html>not a list</html>"), usual(), both),
                (Answer::ok(r#"{"error": "Unexpected endpoint"}"#), usual(), both),
            ] {
                let (found, server) = found(vendor, [first, Answer::ok(MODELS)], &keys).await;
                assert_eq!(found.models, models, "{vendor}");
                assert_eq!(asked(&server), paths, "{vendor}");
                for request in server.requests() {
                    assert_eq!(request.header("authorization"), Some("Bearer k"), "{}", request.path);
                }
            }
        }
        let (away, _) = found("ollama", None, &keys).await;
        assert_eq!(away.models, Err(NoList::Nobody));
    }

    #[tokio::test]
    async fn that_list_is_at_the_root_of_the_server() {
        for (at, path) in [
            ("/v1", "/api/tags"),
            ("", "/api/tags"),
            ("/mine/v1", "/mine/api/tags"),
            ("/v1/mine", "/v1/mine/api/tags"),
        ] {
            let server = StubServer::start([Answer::ok(MODELS)]);
            let config = Config {
                env: env(&[("DARDO_OLLAMA_BASE_URL", &server.url(at))]),
                ..Config::default()
            };
            look_at_ollama(&config, &Http::new()).await;
            assert_eq!(asked(&server), [path]);
        }
    }

    /// The first one takes half of the time, and nobody answers the second one.
    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn two_questions_take_no_longer_than_one() {
        use futures_util::future::join;
        use tokio::time::advance;

        use crate::testing::{stand_still, until};

        let late = Answer::ok(MODELS).after(Duration::from_secs(60));
        let server = StubServer::start([Answer::status(404, ""), late]);
        let config = Config {
            env: env(&[("DARDO_OLLAMA_BASE_URL", &server.url("/v1"))]),
            ..Config::default()
        };
        let (http, start, clock) = (Http::new(), Instant::now(), stand_still());
        let time_passes = async {
            advance(HERE / 2).await;
            until("it is asked twice", || server.requests().len() == 2).await;
            drop(clock);
        };
        let (found, ()) = join(look_at_ollama(&config, &http), time_passes).await;
        assert_eq!((found.models, start.elapsed()), (Err(NoList::Nobody), HERE));
    }

    #[tokio::test]
    async fn one_that_lists_a_model_can_think() {
        let ok = |body: &str| Some(Answer::ok(body));
        for (answer, models, can_think) in [
            (ok(MODELS), Ok(vec![model("m", None)]), true),
            (ok(r#"[{"id": "m"}]"#), Ok(vec![model("m", None)]), true),
            (ok(r#"{"data": []}"#), Ok(vec![]), false),
            (ok(r#"{"data": null}"#), Ok(vec![]), false),
            (ok("<html>not a model server</html>"), Err(NoList::Other), false),
            (ok(r#"{"object": "list"}"#), Err(NoList::Other), false),
            (
                Some(Answer::status(503, "Service Unavailable")),
                Err(NoList::Status(503)),
                false,
            ),
            // A network in between.
            (
                Some(Answer::status(403, "proxy denied")),
                Err(NoList::Status(403)),
                false,
            ),
            // AirPlay, and no server of models.
            (Some(Answer::status(403, "")), Err(NoList::Nobody), false),
            (None, Err(NoList::Nobody), false),
        ] {
            for vendor in ["vllm", "jan"] {
                let (found, server) = found(vendor, answer.clone(), &[]).await;
                assert_eq!(found.models, models);
                assert_eq!(
                    (found.address.clone(), found.can_think()),
                    (server.url("/v1"), can_think)
                );
                assert!(server.requests().iter().all(|r| r.path == "/v1/models"));
            }
        }
    }

    #[tokio::test]
    async fn an_address_that_is_not_safe_is_not_asked() {
        let config = Config {
            env: env(&[("DARDO_VLLM_BASE_URL", "http://far.example/v1")]),
            ..Config::default()
        };
        let found = look(find("vllm").unwrap(), &config, &Http::new()).await;
        assert_eq!(found.models, Err(NoList::Address(NoAddress::IsOpen)));
    }

    #[tokio::test]
    async fn a_key_goes_to_its_own_server_only() {
        let keys = [("OLLAMA_API_KEY", "k-ollama"), ("OPENAI_API_KEY", "k-openai")];
        for (vendor, sent) in [("ollama", Some("Bearer k-ollama")), ("vllm", None)] {
            let (_, server) = found(vendor, Some(Answer::ok(MODELS)), &keys).await;
            assert_eq!(server.requests()[0].header("authorization"), sent, "{vendor}");
        }
    }

    /// In the way of each: the header of the key, and the page of all of them.
    #[tokio::test]
    async fn a_service_is_asked_as_it_wants_to_be() {
        let keys = [("ANTHROPIC_API_KEY", "k-a"), ("GEMINI_API_KEY", "k-g")];
        let answer = |body: &str| Some(Answer::ok(body));
        let claude = r#"{"data": [{"id": "claude-x", "capabilities": {"image_input": {"supported": true}}}]}"#;
        let (claude, server) = found("anthropic", answer(claude), &keys).await;
        assert_eq!(claude.models, Ok(vec![model("claude-x", Some(true))]));
        let asked = &server.requests()[0];
        assert_eq!(asked.path, "/v1/models?limit=1000");
        assert_eq!(asked.header("x-api-key"), Some("k-a"));
        assert!(asked.header("anthropic-version").is_some());
        let gemini = r#"{"models": [{"name": "models/gemini-x"}]}"#;
        let (gemini, server) = found("gemini", answer(gemini), &keys).await;
        assert_eq!(gemini.models, Ok(vec![model("gemini-x", None)]));
        let asked = &server.requests()[0];
        assert_eq!(asked.path, "/v1/models?pageSize=1000");
        assert_eq!(asked.header("x-goog-api-key"), Some("k-g"));
    }

    #[tokio::test]
    async fn a_key_that_they_refuse_is_told_from_everything_else() {
        for (code, said, refused) in [
            (401, r#"{"error": {"message": "Unauthorized"}}"#, true),
            (400, r#"{"error": "Incorrect API key provided"}"#, true),
            (403, r#"{"error": "Country not supported"}"#, false),
            (404, "", false),
        ] {
            for keys in [&[("XAI_API_KEY", "k")][..], &[]] {
                let (found, _) = found("xai", Some(Answer::status(code, said)), keys).await;
                let told = match found.models {
                    Err(NoList::Key { was_sent, .. }) => Some(was_sent),
                    _ => None,
                };
                assert_eq!(told, refused.then_some(!keys.is_empty()), "{code} {said}");
            }
        }
    }

    #[test]
    fn whether_a_model_sees_is_written_in_many_ways() {
        for (said, sees) in [
            (r#"{"capabilities": {"vision": true}}"#, Some(true)),
            (r#"{"supports_image_in": false}"#, Some(false)),
            (
                r#"{"architecture": {"input_modalities": ["text", "image"]}}"#,
                Some(true),
            ),
            (r#"{"input_modalities": ["text"]}"#, Some(false)),
            (r#"{"object": "model"}"#, None),
        ] {
            assert_eq!(super::sees(&serde_json::from_str(said).unwrap()), sees, "{said}");
        }
    }

    /// As each of them writes it. What nobody can talk with is left out.
    #[test]
    fn a_server_says_in_its_own_words_which_of_its_models_see() {
        let (yes, no) = (Some(true), Some(false));
        for (id, said, expected) in [
            // Since 0.30. Whoever judges may see as well.
            (
                "ollama",
                r#"{"models": [
                    {"name": "qwen3-vl:4b", "model": "qwen3-vl:4b", "capabilities": ["completion", "tools", "vision"]},
                    {"name": "draws", "capabilities": ["completion", "image"]},
                    {"name": "judges", "capabilities": ["vision"]},
                    {"name": "embeds", "capabilities": ["embedding"]},
                    {"name": "unread"}]}"#,
                &[("qwen3-vl:4b", yes), ("draws", no), ("unread", None)][..],
            ),
            // Since 0.4, and before.
            (
                "lmstudio",
                r#"{"models": [
                    {"type": "llm", "key": "qwen/qwen3-vl-4b", "capabilities": {"vision": true}},
                    {"type": "llm", "key": "reads", "capabilities": {"vision": false}},
                    {"type": "embedding", "key": "text-embedding-x"}]}"#,
                &[("qwen/qwen3-vl-4b", yes), ("reads", no)],
            ),
            (
                "lmstudio",
                r#"{"data": [
                    {"id": "sees", "type": "vlm", "capabilities": ["tool_use"]},
                    {"id": "reads", "type": "llm"},
                    {"id": "embeds", "type": "embeddings"}]}"#,
                &[("sees", yes), ("reads", no)],
            ),
            (
                "localai",
                r#"{"data": [
                    {"id": "sees", "capabilities": ["chat", "vision"]},
                    {"id": "reads", "capabilities": ["chat"]},
                    {"id": "unknown"}]}"#,
                &[("sees", yes), ("reads", no), ("unknown", None)],
            ),
            (
                "llama-cpp",
                r#"{"models": [{"model": "m", "name": "m", "capabilities": ["completion", "multimodal"]}],
                    "data": [{"id": "m", "owned_by": "llamacpp"}]}"#,
                &[("m", yes)],
            ),
            (
                "lemonade",
                r#"{"data": [
                    {"id": "sees", "labels": ["vision", "reasoning"]},
                    {"id": "reads", "labels": ["reasoning"]}]}"#,
                &[("sees", yes), ("reads", no)],
            ),
            // oMLX, and Xinference.
            (
                "openai-compatible",
                r#"{"data": [
                    {"id": "sees", "model_type": "vlm"},
                    {"id": "reads", "model_type": "llm"},
                    {"id": "judges", "model_type": "reranker"}]}"#,
                &[("sees", yes), ("reads", no)],
            ),
            (
                "openai-compatible",
                r#"{"data": [
                    {"id": "sees", "model_type": "LLM", "model_ability": ["chat", "vision"]},
                    {"id": "reads", "model_type": "LLM", "model_ability": ["chat"]},
                    {"id": "hears", "model_type": "audio"}]}"#,
                &[("sees", yes), ("reads", no)],
            ),
            // What goes to the second one leaves the computer.
            (
                "jan",
                r#"{"data": [
                    {"id": "stays", "owned_by": "llama.cpp"},
                    {"id": "gpt-6-luna", "owned_by": "remote"}]}"#,
                &[("stays", None)],
            ),
            // On the web such a list says other things.
            (
                "groq",
                r#"{"data": [
                    {"id": "sees", "capabilities": ["vision"]},
                    {"id": "unknown", "capabilities": ["chat"], "model_type": "chat"},
                    {"id": "embeds", "type": "embedding"}]}"#,
                &[("sees", yes), ("unknown", None), ("embeds", None)],
            ),
        ] {
            let found = listed(find(id).unwrap(), "", &serde_json::from_str(said).unwrap());
            let expected = expected.iter().map(|(id, sees)| model(id, *sees)).collect();
            assert_eq!(found, Ok(expected), "{said}");
        }
    }

    /// vLLM is asked, and somebody else listens where it does by itself.
    #[test]
    fn a_server_without_its_own_sign_is_nobody() {
        let vllm = find("vllm").unwrap();
        for said in [
            r#"{"data": [{"id": "m", "owned_by": "llamacpp"}]}"#,
            r#"{"data": [{"id": "m"}]}"#,
        ] {
            let found = |address| listed(vllm, address, &serde_json::from_str(said).unwrap());
            assert_eq!(found(vllm.address().unwrap()), Err(NoList::Nobody), "{said}");
            // Here the user says that it is.
            assert_eq!(found("http://localhost:9999/v1"), Ok(vec![model("m", None)]), "{said}");
        }
    }
}
