//! Live: a conversation with Claude Code, or with a service that hears, sees
//! and speaks by itself.

use std::io::{Write, stderr};
use std::rc::Rc;
use std::time::Duration;

use dardo_director::{INSTRUCTIONS, director};
use dardo_http::Http;
use dardo_kernel::egress::gets_words;
use dardo_kernel::noted::NoNotes;
use dardo_kernel::redact::redact;
use dardo_kernel::speech::Samples;
use dardo_kernel::{Config, Conversation, split_spec};
use dardo_live::{Listed, Live, Meanwhile, Parts, Reaches, instructions};
use dardo_models::counted::{Count, Counted};
use dardo_realtime::{self as realtime, Realtime};
use dardo_server::{Call, LiveParts};
use dardo_speech::SHORTEST_SILENCE;
use futures_util::future::LocalBoxFuture;
use tokio::task::spawn_local;

use crate::outside::Outside;

/// Begin one with the model of `spec`.
pub async fn call(
    spec: &str,
    parts: LiveParts,
    config: &Config,
    http: &Http,
    outside: &dyn Outside,
    count: &Count,
) -> Result<Box<dyn Call>, String> {
    let (words, platform) = (config.words.clone(), parts.platform);
    let system = move || words.after(instructions(platform, Reaches::Live));
    Ok(match conversation(spec, system, config, outside, count) {
        Some(model) => Box::new(with_words(model, spec, parts, config, outside, count).await?),
        None => Box::new(with_service(spec, parts, config, http).await?),
    })
}

/// With Claude Code. `None` with any other model.
pub fn conversation(
    spec: &str,
    system: impl Fn() -> String + 'static,
    config: &Config,
    outside: &dyn Outside,
    count: &Count,
) -> Option<Box<dyn Conversation>> {
    let (vendor, model) = split_spec(spec);
    (vendor == "claude-code").then(|| {
        let claude = outside.claude(config, model, Box::new(system));
        Box::new(Counted::new(claude, count.clone())) as Box<dyn Conversation>
    })
}

/// As it was set. The ears wait for no less than [`SHORTEST_SILENCE`].
fn silence(config: &Config) -> Duration {
    Duration::from_millis(config.live_silence_ms.into())
}

/// A note for whoever set less than what Claude Code waits for.
pub fn longer_silence(config: &Config) -> Option<String> {
    let is_kept = silence(config) >= SHORTEST_SILENCE || !gets_words(&config.live_provider);
    (config.named.contains("live_silence_ms") && !is_kept).then(|| {
        let (set, least) = (config.live_silence_ms, SHORTEST_SILENCE.as_millis());
        format!(
            "live_silence_ms is {set}, but Live with Claude Code waits for {least} ms: after less it would cut a \
             sentence in two"
        )
    })
}

/// The model of `spec` reads what the user says.
async fn with_words(
    model: Box<dyn Conversation>,
    spec: &str,
    parts: LiveParts,
    config: &Config,
    outside: &dyn Outside,
    count: &Count,
) -> Result<Live, String> {
    let speech = outside.ear(config)?;
    let warming = speech.clone();
    // It loads while the user begins to talk.
    spawn_local(async move { warming.warm().await });
    let meanwhile = parts
        .list
        .and_then(|list| while_they_talk(list, spec, config, outside, count));
    let parts = Parts {
        model,
        online: config.online.clone(),
        speech,
        phrases: config.phrases.clone(),
        silence: silence(config),
        finder: parts.finder,
        past: parts.past,
        meanwhile,
    };
    Live::start(parts).await.map_err(|e| e.to_string())
}

/// A second one of the same model writes the list from what they say, so that the first one can work meanwhile.
fn while_they_talk(
    list: Listed,
    spec: &str,
    config: &Config,
    outside: &dyn Outside,
    count: &Count,
) -> Option<Meanwhile> {
    let words = config.words.clone();
    let system = move || words.after(INSTRUCTIONS.into());
    let model = conversation(spec, system, config, outside, count)?;
    Some(Meanwhile {
        list,
        director: director(model, Rc::new(NoNotes), config.remembered.clone()),
    })
}

async fn with_service(spec: &str, parts: LiveParts, config: &Config, http: &Http) -> Result<Service, String> {
    let LiveParts {
        finder,
        platform,
        speak,
        ours,
        ..
    } = parts;
    let parts = realtime::Parts {
        finder,
        platform,
        speak,
        ours,
    };
    let live = realtime::make(spec, config, http, parts).await?;
    if let Some(why) = live.fell_back() {
        // The app keeps it with the rest of its log.
        let (spec, other) = (redact(spec), live.provider());
        let _ = writeln!(
            stderr(),
            "Live: {spec} did not connect ({why}); using {other} (same company)"
        );
    }
    Ok(Service(live))
}

/// It hears, sees and speaks by itself.
struct Service(Realtime);

impl Call for Service {
    fn hear(&self, samples: Samples) {
        self.0.hear(samples);
    }

    fn stop(&self) {
        self.0.stop();
    }

    fn provider(&self) -> Option<&str> {
        Some(self.0.provider())
    }

    fn fps(&self) -> Option<f64> {
        Some(self.0.fps())
    }

    fn ended(&self) -> LocalBoxFuture<'static, String> {
        Box::pin(self.0.ended())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use dardo_kernel::config::ConfigError;
    use dardo_kernel::connection::{Connection, Message};
    use dardo_kernel::testing::{ScriptedModel, ScriptedRecognizer};
    use dardo_kernel::{Job, Model, Recognizer};
    use dardo_protocol::media::{self, MediaKind};
    use dardo_server::Brain;
    use futures_util::future::ready;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message as Frame;
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;

    use super::*;
    use crate::adapters::Adapters;
    use crate::outside::Installed;

    /// Everything the app gets until an event of a kind: the kind and the data.
    async fn until(app: &mut Connection, last: &str) -> Vec<(String, Value)> {
        let mut heard = vec![];
        loop {
            let one = match app.heard.recv().await.expect("the brain is there") {
                Message::Text(text) => {
                    let mut event: Value = serde_json::from_str(&text).unwrap();
                    (event["type"].as_str().unwrap().to_owned(), event["data"].take())
                }
                Message::Media(bytes) => {
                    let (kind, _, n, payload) = media::decode(&bytes).unwrap();
                    (format!("{kind:?}"), json!([n, payload.len()]))
                }
            };
            let done = one.0 == last;
            heard.push(one);
            if done {
                return heard;
            }
        }
    }

    /// Their Claude and their ear are played. It keeps which model each Claude is, and what it is told before all else.
    #[derive(Default)]
    struct Played(RefCell<Vec<(String, String)>>);

    impl Outside for Played {
        fn model(&self, spec: &str, config: &Config, http: &Http) -> Result<Rc<dyn Model>, ConfigError> {
            Installed.model(spec, config, http)
        }

        fn claude(&self, _: &Config, model: &str, system: Box<dyn Fn() -> String>) -> Box<dyn Conversation> {
            self.0.borrow_mut().push((model.into(), system()));
            Box::new(ScriptedModel::new([""; 0]))
        }

        fn ask_limits<'a>(&self, _: &'a Config) -> LocalBoxFuture<'a, ()> {
            Box::pin(ready(()))
        }

        fn ear(&self, _: &Config) -> Result<Rc<dyn Recognizer>, String> {
            Ok(ScriptedRecognizer::saying([]))
        }
    }

    /// Every Claude that is made when they turn Live on.
    async fn claudes(works_while_talking: bool) -> Vec<(String, String)> {
        let config = Rc::new(Config {
            live_provider: "claude-code:m".into(),
            words: vec!["Ada Byron".to_owned()].into(),
            works_while_talking,
            ..Config::default()
        });
        let played = Rc::new(Played::default());
        let adapters = Adapters::new(config.clone(), played.clone());
        let brain = Brain::new("1.2.3", config, Rc::new(adapters)).unwrap();
        let (ours, mut app) = Connection::pair();
        let _serving = Job::spawn(async move { brain.attend(ours).await });
        for (kind, data) in [
            ("session.create", json!({"modes": ["dry-run"], "mode": "dry-run"})),
            ("live.start", json!({})),
        ] {
            let event = json!({"type": kind, "ts": 1.0, "data": data}).to_string();
            app.told.send(Message::Text(event)).unwrap();
        }
        let state = until(&mut app, "live.state").await.pop().unwrap().1;
        assert_eq!(state, json!({"on": true, "provider": "claude-code:m"}));
        played.0.take()
    }

    #[tokio::test(flavor = "local", start_paused = true)]
    async fn a_second_claude_writes_the_list_where_there_is_one() {
        let as_ever = claudes(false).await;
        assert_eq!(as_ever.len(), 1);
        let mut both = claudes(true).await;
        let (model, told) = both.pop().unwrap();
        assert_eq!(both, as_ever, "the first is the same one");
        assert_eq!(model, "m");
        let words = told.strip_prefix(INSTRUCTIONS).unwrap();
        assert!(words.contains("as they write them: Ada Byron."), "{words}");
    }

    #[tokio::test(flavor = "local")]
    async fn an_app_talks_with_a_service() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = door.local_addr().unwrap();
        let home = tempfile::tempdir().unwrap();
        let env = [("HOME", home.path().to_str().unwrap()), ("OPENAI_API_KEY", "x")];
        let config = Rc::new(Config {
            live_provider: "openai-realtime:x".into(),
            stt: "openai:whisper-1".into(),
            env: env.map(|(k, v)| (k.to_owned(), v.to_owned())).into_iter().collect(),
            base_urls: [("openai".to_owned(), format!("http://{address}/v1"))]
                .into_iter()
                .collect(),
            ..Config::default()
        });
        let adapters = Adapters::new(config.clone(), Rc::new(Installed));
        let brain = Brain::new("1.2.3", config, Rc::new(adapters)).unwrap();
        let (ours, mut app) = Connection::pair();
        let _serving = Job::spawn(async move { brain.attend(ours).await });
        let told = app.told.clone();
        let say = |kind: &str, data: Value| {
            let event = json!({"type": kind, "ts": 1.0, "data": data}).to_string();
            told.send(Message::Text(event)).unwrap();
        };
        say("session.create", json!({"modes": ["dry-run"], "mode": "dry-run"}));
        until(&mut app, "session.created").await;
        say("live.start", json!({"speak": true}));

        let mut service = accept_async(door.accept().await.unwrap().0).await.unwrap();
        let hello = service.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(hello.contains(r#""output_modalities":["audio"]"#), "{hello}");
        service
            .send(Frame::text(r#"{"type":"session.created"}"#))
            .await
            .unwrap();
        let state = until(&mut app, "live.state").await.pop().unwrap().1;
        assert_eq!(
            (&state["on"], &state["provider"]),
            (&json!(true), &json!("openai-realtime:x"))
        );
        assert!(state["fps"].as_f64().unwrap() > 0.0);

        // The user talks, and hears an answer of a second.
        app.told
            .send(Message::Media(media::encode(MediaKind::AudioIn, 1.0, 1, &[1; 4800])))
            .unwrap();
        let sound = service.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(sound.contains("input_audio_buffer.append"), "{sound}");
        let second = "A".repeat(64_000);
        for event in [
            json!({"type": "response.created"}),
            json!({"type": "response.output_audio.delta", "delta": second}),
            json!({"type": "response.output_audio_transcript.delta", "delta": "On it."}),
            json!({"type": "response.done", "response": {"status": "completed"}}),
            json!({"type": "input_audio_buffer.speech_started"}),
        ] {
            service.send(Frame::text(event.to_string())).await.unwrap();
        }
        let mut heard = until(&mut app, "live.activity").await;
        heard.extend(until(&mut app, "live.activity").await);
        assert_eq!(
            heard,
            [
                ("VoiceOut", json!([1, 48_000])),
                (
                    "live.transcript",
                    json!({"role": "agent", "text": "On it.", "final": false})
                ),
                (
                    "live.transcript",
                    json!({"role": "agent", "text": "On it.", "final": true})
                ),
                // It is through with what they said.
                ("live.transcript", json!({"role": "agent", "text": "", "final": true})),
                (
                    "live.activity",
                    json!({"who": "agent", "active": false, "interrupted": true})
                ),
                ("live.activity", json!({"who": "user", "active": true})),
            ]
            .map(|(kind, data)| (kind.to_owned(), data))
        );

        let (code, reason) = (1008.into(), "the quota is used up".into());
        service.close(Some(CloseFrame { code, reason })).await.unwrap();
        let state = until(&mut app, "live.state").await.pop().unwrap().1;
        assert_eq!(state["on"], false);
        assert!(
            state["error"]
                .as_str()
                .unwrap()
                .ends_with("(1008: the quota is used up)")
        );
    }
}
