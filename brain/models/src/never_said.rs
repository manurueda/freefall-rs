//! Nobody reads a key again that the user gave, whoever it is for, even where a service says
//! it back.

use std::sync::Arc;

use dardo_http::Http;
use dardo_http::testing::{Answer, StubServer};
use dardo_kernel::config::Env;
use dardo_kernel::testing::MemoryVault;
use dardo_kernel::{Config, StreamTiming};
use dardo_language::Written;
use dardo_providers::{Provider, Speaks, Trouble, Where, all};
use serde_json::json;

use crate::make::make;
use crate::offers::look;
use crate::testing::{events, lines, reply_to};

/// How every key here begins: half of one is found by it, too. Nobody knows by its shape that
/// it is one.
const BEGINS: &str = "wintertimetableofthenorth";

/// Another one each time. The scrubber forgets none, and has to hear of each by itself.
fn a_key(number: usize) -> String {
    let letter = |number: usize| char::from(b'a' + (number % 26) as u8);
    format!("{BEGINS}{}{}", letter(number / 26), letter(number))
}

/// Of a user who typed it just now, or saved it once.
fn settings(provider: &Provider, address: String, key: &str, is_typed: bool) -> Config {
    let name = provider.key_name().unwrap();
    let saved = match is_typed {
        true => MemoryVault::default(),
        false => MemoryVault::with(&[(name, key)]),
    };
    let config = Config {
        env: Env::default().with_vault(Arc::new(saved)),
        base_urls: [(provider.place().to_owned(), address)].into(),
        ..Config::default()
    };
    match is_typed {
        true => config.with_key(name, key),
        false => config,
    }
}

fn in_a_reply(provider: &Provider, no: &str) -> Answer {
    match provider.speaks {
        Speaks::Ollama => lines(&[json!({"error": no})]),
        _ => events(&[json!({"type": "error", "error": {"message": no}})]),
    }
}

fn all_of(trouble: &Trouble) -> [String; 3] {
    let spanish = Written::of("es").unwrap().texts();
    [trouble.to_string(), format!("{trouble:?}"), trouble.told(spanish)]
}

#[tokio::test]
async fn a_key_is_in_nothing_that_comes_of_a_request() {
    let (http, spanish) = (Http::new(), Written::of("es").unwrap().texts());
    let whose = all().filter(|provider| provider.key.is_some());
    let given = whose.flat_map(|provider| [(provider, true), (provider, false)]);
    for (number, (provider, is_typed)) in given.enumerate() {
        let who = format!("{}, typed: {is_typed}", provider.id);
        let no = format!("no such key: {}", a_key(number));
        let in_json = || Answer::status(401, json!({"error": {"message": no}}).to_string());
        let in_a_page = Answer::status(403, format!("<html>{no}</html>"));
        let server = StubServer::start([in_json(), in_a_page, in_a_reply(provider, &no), in_json()]);
        let config = settings(provider, server.url("/v1"), &a_key(number), is_typed);
        let mut said = vec![format!("{:?}", config.access(provider))];

        let model = make(&format!("{}:m", provider.id), &config, &http).unwrap();
        for _ in 0..3 {
            let e = reply_to(&*model, "go", &[], &StreamTiming::start()).await.unwrap_err();
            // Of an error in a reply Anthropic's says only the kind.
            let is_scrubbed = e.to_string().contains("no such key: [redacted]");
            assert!(is_scrubbed || provider.speaks == Speaks::Messages, "{who}: {e}");
            said.extend([e.to_string(), format!("{e:?}"), e.told(spanish)]);
            said.extend(e.trouble.iter().flat_map(all_of));
        }

        let found = look(provider, &config, &http).await;
        said.push(format!("{found:?}"));
        assert!(
            said.last().unwrap().contains("no such key: [redacted]"),
            "{who}: {found:?}"
        );
        said.extend(found.trouble(provider, Where::Here).iter().flat_map(all_of));

        assert_eq!(server.requests().len(), 4, "{who}");
        for words in said {
            assert!(!words.contains(BEGINS), "{who}: {words}");
        }
    }
}
