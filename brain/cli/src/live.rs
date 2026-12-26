//! Live: a conversation with a model that reads what the user says, or with a
//! service that hears, sees and speaks by itself.

use std::io::{Write, stderr};
use std::rc::Rc;
use std::time::Duration;

use dardo_http::Http;
use dardo_kernel::egress::{gets_words, online_for};
use dardo_kernel::model::System;
use dardo_kernel::redact::redact;
use dardo_kernel::speech::Samples;
use dardo_kernel::{Config, Conversation, Recognizer};
use dardo_live::{Live, Parts, Reaches, for_space, instructions};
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
    if !gets_words(spec) {
        return Ok(Box::new(with_service(spec, parts, config, http).await?));
    }
    let (words, platform) = (config.words.clone(), parts.platform);
    let system = move |space| words.after(for_space(instructions(platform, Reaches::Live), space));
    let Some(model) = conversation(spec, Box::new(system), config, http, outside, count) else {
        let why = outside.model(spec, config, http).err();
        return Err(why.map_or_else(|| format!("nobody can talk with {spec}"), |why| why.to_string()));
    };
    let parts = Parts {
        model,
        // It loads while the user begins to talk.
        speech: warming(outside.ear(config)?),
        online: online_for(spec, config),
        phrases: config.phrases.clone(),
        silence: silence(config),
        finder: parts.finder,
        past: parts.past,
    };
    let live = Live::start(parts).await.map_err(|e| e.to_string())?;
    Ok(Box::new(live))
}

fn warming(speech: Rc<dyn Recognizer>) -> Rc<dyn Recognizer> {
    let ear = speech.clone();
    spawn_local(async move { ear.warm().await });
    speech
}

/// One whose tokens are counted. `None`: this model can hold none, or nobody knows it.
pub fn conversation(
    spec: &str,
    system: System,
    config: &Config,
    http: &Http,
    outside: &dyn Outside,
    count: &Count,
) -> Option<Box<dyn Conversation>> {
    let model = outside.conversation(spec, config, http, system)?;
    Some(Box::new(Counted::new(model, count.clone())))
}

/// As it was set. The ears wait for no less than [`SHORTEST_SILENCE`].
fn silence(config: &Config) -> Duration {
    Duration::from_millis(config.live_silence_ms.into())
}

/// A note for whoever set less than what the ears wait for.
pub fn longer_silence(config: &Config) -> Option<String> {
    let is_kept = silence(config) >= SHORTEST_SILENCE || !gets_words(&config.live_provider);
    (config.named.contains("live_silence_ms") && !is_kept).then(|| {
        let (set, least) = (config.live_silence_ms, SHORTEST_SILENCE.as_millis());
        format!(
            "live_silence_ms is {set}, but Live with {} waits for {least} ms: after less it would cut a sentence \
             in two",
            config.live_provider
        )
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
    use std::future::ready;
    use std::path::Path;

    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::config::ConfigError;
    use dardo_kernel::connection::{Connection, Message};
    use dardo_kernel::testing::ScriptedRecognizer;
    use dardo_kernel::{Job, Model};
    use dardo_live::testing::{quiet, speech};
    use dardo_protocol::media::{self, MediaKind};
    use dardo_server::Brain;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message as Frame;
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;

    use super::*;
    use crate::adapters::Adapters;
    use crate::outside::Installed;

    /// Everybody who is installed, with an ear that knows what it will hear.
    struct Hears(Rc<ScriptedRecognizer>);

    impl Outside for Hears {
        fn model(&self, spec: &str, config: &Config, http: &Http) -> Result<Rc<dyn Model>, ConfigError> {
            Installed.model(spec, config, http)
        }

        fn conversation(
            &self,
            spec: &str,
            config: &Config,
            http: &Http,
            system: System,
        ) -> Option<Box<dyn Conversation>> {
            Installed.conversation(spec, config, http, system)
        }

        fn ask_limits<'a>(&self, _: &'a Config) -> LocalBoxFuture<'a, ()> {
            Box::pin(ready(()))
        }

        fn ear(&self, _: &Config) -> Result<Rc<dyn Recognizer>, String> {
            Ok(self.0.clone())
        }
    }

    /// An app in a session, with a brain of these settings.
    struct App {
        app: Connection,
        _serving: Job<()>,
    }

    impl App {
        async fn start(config: Config, mode: &str, outside: impl Outside + 'static) -> App {
            let config = Rc::new(config);
            let adapters = Adapters::new(config.clone(), Rc::new(outside));
            let brain = Brain::new("1.2.3", config, Rc::new(adapters)).unwrap();
            let (ours, app) = Connection::pair();
            let _serving = Job::spawn(async move {
                let _ = brain.attend(ours).await;
            });
            let mut app = App { app, _serving };
            let wants = json!({"modes": [mode], "mode": mode, "drive_consent": true});
            app.say("session.create", wants);
            app.until("session.created").await;
            app
        }

        fn say(&self, kind: &str, data: Value) {
            let event = json!({"type": kind, "ts": 1.0, "data": data}).to_string();
            self.app.told.send(Message::Text(event)).unwrap();
        }

        /// 20 ms at a time, as a microphone has it.
        fn sound(&self, samples: &[i16]) {
            for chunk in samples.chunks(480) {
                let bytes: Vec<u8> = chunk.iter().flat_map(|sample| sample.to_le_bytes()).collect();
                let sound = media::encode(MediaKind::AudioIn, 1.0, 1, &bytes);
                self.app.told.send(Message::Media(sound)).unwrap();
            }
        }

        /// All that it gets until an event of this kind.
        async fn until(&mut self, last: &str) -> Vec<(String, Value)> {
            until(&mut self.app, last).await
        }
    }

    fn at_home(home: &Path) -> Config {
        Config {
            env: [("HOME".to_owned(), home.to_str().unwrap().to_owned())]
                .into_iter()
                .collect(),
            ..Config::default()
        }
    }

    /// This one keeps nothing, so all that was said goes with each question.
    #[tokio::test(flavor = "local")]
    async fn an_app_talks_with_whoever_thinks() {
        let says = |words: &str| {
            let piece = json!({"choices": [{"delta": {"content": words}}]});
            Answer::ok(format!("data: {piece}\n\ndata: [DONE]\n\n"))
        };
        let server = StubServer::start([says("DONE Hello, Ana."), says("DONE You are Ana.")]);
        let home = tempfile::tempdir().unwrap();
        let config = Config {
            provider: "vllm:m".into(),
            live_provider: "vllm:m".into(),
            base_urls: [("vllm".to_owned(), server.url("/v1"))].into(),
            ..at_home(home.path())
        };
        let ear = Hears(ScriptedRecognizer::saying(["hello, I am Ana", "and who am I"]));
        let mut app = App::start(config, "dry-run", ear).await;
        app.say("live.start", json!({}));
        let state = app.until("live.state").await.pop().unwrap().1;
        assert_eq!(state, json!({"on": true, "provider": "vllm:m"}));
        for answer in ["Hello, Ana.", "You are Ana."] {
            app.sound(&speech(600));
            app.sound(&quiet(1000));
            let told = app.until("say").await.pop().unwrap().1;
            assert_eq!(told["text"], answer);
        }
        let asked = server.requests().pop().unwrap().json();
        let said: Vec<&str> = asked["messages"].as_array().unwrap()[1..]
            .iter()
            .map(|message| message["content"].as_str().unwrap())
            .collect();
        assert!(said[0].contains("[the user said] hello, I am Ana"), "{said:?}");
        assert_eq!(said[1], "DONE Hello, Ana.");
        assert!(said[2].contains("[the user said] and who am I"), "{said:?}");
    }

    /// Whatever they were about to do, they read what they can do about it.
    #[tokio::test(flavor = "local")]
    async fn a_service_that_says_no_is_told_in_plain_words() {
        let no_money = "Nothing is left to pay Groq with. Top up your account there, or take another model.";
        let bad_key = "Groq does not accept this key. Look at it here: https://console.groq.com/keys";
        let blind = "“m” takes no pictures, and Dardo has to show it the screen.";
        for (code, said, told) in [
            (402, "Payment required", no_money),
            (401, "Invalid API Key", bad_key),
            (400, "This model does not support image input", blind),
        ] {
            for in_live in [true, false] {
                let body = json!({"error": {"message": said}}).to_string();
                let server = StubServer::start([Answer::status(code, body)]);
                let home = tempfile::tempdir().unwrap();
                let env = [("HOME", home.path().to_str().unwrap()), ("GROQ_API_KEY", "k")];
                let config = Config {
                    provider: "groq:m".into(),
                    live_provider: "groq:m".into(),
                    drive_allowed: true,
                    env: env.map(|(k, v)| (k.to_owned(), v.to_owned())).into_iter().collect(),
                    base_urls: [("groq".to_owned(), server.url("/v1"))].into(),
                    ..Config::default()
                };
                let ear = Hears(ScriptedRecognizer::saying(["look at the letter"]));
                let mut app = App::start(config, "drive", ear).await;
                if in_live {
                    app.say("live.start", json!({}));
                    app.until("live.state").await;
                    app.sound(&speech(600));
                    app.sound(&quiet(1000));
                } else {
                    app.say("input.text.append", json!({"text": "look at the letter"}));
                }
                let error = app.until("error").await.pop().unwrap().1;
                let message = error["message"].as_str().unwrap();
                assert!(message.starts_with(told), "{in_live}: {message}");
            }
        }
    }

    #[tokio::test(flavor = "local")]
    async fn whoever_cannot_talk_says_why() {
        let home = tempfile::tempdir().unwrap();
        for (live, why) in [
            ("ollama", "provider spec 'ollama' needs a model"),
            ("nope:x", "unknown live provider 'nope'"),
        ] {
            let config = Config {
                live_provider: live.into(),
                ..at_home(home.path())
            };
            let mut app = App::start(config, "dry-run", Hears(ScriptedRecognizer::saying([]))).await;
            app.say("live.start", json!({}));
            let state = app.until("live.state").await.pop().unwrap().1;
            assert!(state["error"].as_str().unwrap().starts_with(why), "{state}");
        }
    }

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

    #[tokio::test(flavor = "local")]
    async fn an_app_talks_with_a_service() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = door.local_addr().unwrap();
        let home = tempfile::tempdir().unwrap();
        let env = [("HOME", home.path().to_str().unwrap()), ("OPENAI_API_KEY", "x")];
        let config = Config {
            live_provider: "openai-realtime:x".into(),
            stt: "openai:whisper-1".into(),
            env: env.map(|(k, v)| (k.to_owned(), v.to_owned())).into_iter().collect(),
            base_urls: [("openai".to_owned(), format!("http://{address}/v1"))]
                .into_iter()
                .collect(),
            ..Config::default()
        };
        let mut app = App::start(config, "dry-run", Installed).await;
        app.say("live.start", json!({"speak": true}));

        let mut service = accept_async(door.accept().await.unwrap().0).await.unwrap();
        let hello = service.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(hello.contains(r#""output_modalities":["audio"]"#), "{hello}");
        service
            .send(Frame::text(r#"{"type":"session.created"}"#))
            .await
            .unwrap();
        let state = app.until("live.state").await.pop().unwrap().1;
        assert_eq!(
            (&state["on"], &state["provider"]),
            (&json!(true), &json!("openai-realtime:x"))
        );
        assert!(state["fps"].as_f64().unwrap() > 0.0);

        // The user talks, and hears an answer of a second.
        app.sound(&[257; 480]);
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
        let mut heard = app.until("live.activity").await;
        heard.extend(app.until("live.activity").await);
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
        let state = app.until("live.state").await.pop().unwrap().1;
        assert_eq!(state["on"], false);
        assert!(
            state["error"]
                .as_str()
                .unwrap()
                .ends_with("(1008: the quota is used up)")
        );
    }
}
