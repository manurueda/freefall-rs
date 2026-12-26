//! One word from a model: whether it answers, how soon, whether it takes pictures,
//! which Dardo cannot do without, and whether it has room for all that Dardo tells it.

use std::rc::Rc;
use std::time::Duration;

use dardo_kernel::{Frame, Message, Model, ModelError, Role, StreamTiming, Turn, split_spec};
use dardo_picture::Picture;
use dardo_providers::{Provider, Trouble, find};
use futures_util::TryStreamExt;
use tokio::time::Instant;

/// Some take none that is much smaller.
const SIDE: u16 = 256;
const ASKS: &str = "Reply with the single word: ok";
/// Before that, for a server of the user's: many give a model room for 4,096 tokens,
/// and this is more, as are the instructions of Dardo with a screenshot.
const FILLS: &str = "This line only shows how much you can read. ";
const LINES: usize = 450;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// Until it began, and until it was over.
    pub first: Duration,
    pub total: Duration,
}

/// It costs next to nothing, and tells them nothing of the user: the picture is black.
pub async fn ping(model: &dyn Model) -> Result<Word, ModelError> {
    let timing = StreamTiming::start();
    let provider = find(&split_spec(model.name()).0);
    let is_theirs = provider.is_some_and(Provider::is_their_own);
    let text = FILLS.repeat(if is_theirs { LINES } else { 0 }) + ASKS;
    let asks = Message::new(Role::User, text).showing(&[black()]);
    let turn = Turn {
        messages: &[asks],
        max_tokens: 20,
        timing: &timing,
    };
    let text: String = model.stream(turn).try_collect().await?;
    let text: String = text.trim().chars().take(20).collect();
    if text.is_empty() {
        let nothing = ModelError::other("no text returned within the 20-token ping limit");
        return Err(match provider {
            Some(provider) => nothing.means(Trouble::NoWords { of: provider.name }),
            None => nothing,
        });
    }
    let until = |at: Option<Instant>| at.unwrap_or_else(Instant::now) - timing.started;
    Ok(Word {
        text,
        first: until(timing.first_token()),
        total: until(timing.done()),
    })
}

fn black() -> Rc<Frame> {
    let jpeg = Picture::black(SIDE.into(), SIDE.into()).to_jpeg(80);
    Rc::new(Frame::new(jpeg, SIDE.into(), SIDE.into(), 0.0))
}

#[cfg(test)]
mod tests {
    use dardo_http::testing::{Answer, StubServer};
    use dardo_kernel::testing::{Reply, ScriptedModel};
    use dardo_providers::{Trouble, Where};

    use super::*;
    use crate::testing::made;

    #[tokio::test(start_paused = true)]
    async fn it_needs_a_word_back() {
        let ms = Duration::from_millis;
        let ok = Reply {
            deltas: vec!["o".into(), "k\n".into()],
            before_first: ms(300),
            between: ms(10),
            ..Reply::default()
        };
        let word = Word {
            text: "ok".into(),
            first: ms(300),
            total: ms(310),
        };
        let nothing = || Err(ModelError::other("no text returned within the 20-token ping limit"));
        let gone = ModelError::other("model unavailable");
        for (reply, expected) in [
            (ok, Ok(word)),
            (Reply::from("  "), nothing()),
            (Reply::default(), nothing()),
            (Reply::from(gone.clone()), Err(gone)),
        ] {
            let model = ScriptedModel::new([reply]);
            assert_eq!(ping(&*model).await, expected);
            assert_eq!(model.prompt(0), ASKS);
        }
    }

    #[tokio::test]
    async fn a_server_of_the_users_that_gives_it_too_little_room_is_found_out() {
        let said = r#"{"error": "The model is loaded with context length of only 4096 tokens, which is not enough."}"#;
        let refuses = || StubServer::start([Answer::status(400, said)]);
        for (spec, is_long) in [("lmstudio:m", true), ("groq:m", false)] {
            let server = refuses();
            let model = made(spec, server.url("/v1"), &[("GROQ_API_KEY", "k")]);
            let trouble = ping(&*model).await.unwrap_err().trouble;
            assert!(matches!(trouble, Some(Trouble::NoRoom { .. })), "{trouble:?}");
            let sent = server.requests()[0].json();
            let text = sent["messages"][0]["content"][1]["text"].as_str().unwrap();
            assert_eq!((text.len() > 19_000, text.ends_with(ASKS)), (is_long, true));
        }
    }

    #[tokio::test]
    async fn one_that_takes_no_pictures_is_found_out() {
        let said = r#"{"error": {"message": "This model does not support image input."}}"#;
        let server = StubServer::start([Answer::status(400, said)]);
        let model = made("vllm:reads-only", server.url("/v1"), &[]);
        let blind = Trouble::Blind {
            id: "vllm",
            model: "reads-only".into(),
            choose_in: Where::Terminal,
        };
        assert_eq!(ping(&*model).await.unwrap_err().trouble, Some(blind));
        let sent = server.requests()[0].json();
        let picture = &sent["messages"][0]["content"][0]["image_url"]["url"];
        assert!(
            picture.as_str().unwrap().starts_with("data:image/jpeg;base64,/9j/"),
            "{sent}"
        );
    }
}
