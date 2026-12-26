//! A line that names a file of Dardo itself, through the whole gate: what may run without a question stands in there,
//! and a page can tell the agent to change it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dardo_gate::{
    Action, Ask, AskedFor, Asks, Confirm, Effects, Gate, Keyboard, Landing, May, Reply, Settings, Verdict,
};
use dardo_kernel::Platform;
use dardo_kernel::config::RiskCheck;
use dardo_kernel::testing::ScriptedDecider;
use dardo_lines::testing::{element, line};
use dardo_lines::{Command, Element};
use futures_util::future::{LocalBoxFuture, ready};

const WAYS: [Asks; 4] = [Asks::First, Asks::Announces, Asks::AtOnce, Asks::Never];

/// Somebody who says yes to all of it.
struct User {
    asked_for: AskedFor,
    /// What goes by itself has no question mark.
    read: RefCell<Vec<String>>,
}

impl Confirm for User {
    fn asked_for(&self) -> AskedFor {
        self.asked_for.clone()
    }

    fn reported_held(&self) -> Option<Vec<String>> {
        Some(vec![])
    }

    fn decided(&self, _: &Command, _: &Verdict) {}

    fn ask(&self, ask: Ask) -> LocalBoxFuture<'_, Reply> {
        self.read.borrow_mut().push(ask.summary);
        Box::pin(ready(Reply::Yes))
    }

    fn settles(&self, _: &Effects) {}
}

/// What they read about each of these lines, one after the other: nothing when it just runs, or that it is "refused".
/// `on`: what has the keys, if anybody knows.
async fn questions(asks: Asks, asked_for: &AskedFor, on: Option<&Arc<Element>>, lines: &[&str]) -> Vec<String> {
    let user = Rc::new(User {
        asked_for: asked_for.clone(),
        read: RefCell::default(),
    });
    let settings = Settings {
        platform: Platform::Macos,
        live: true,
        asks,
        may: May::default(),
        risk_check: RiskCheck::Mutating,
        fast_path: true,
        threshold: 0.6,
        timeout: Duration::from_secs(2),
    };
    let sees_no_risk = Rc::new(ScriptedDecider::default());
    let gate = Gate::new(Some(sees_no_risk), user.clone(), settings, Rc::new(Keyboard::default()));
    let landing = Landing {
        targets: on.into_iter().cloned().collect(),
        ..Landing::default()
    };
    let mut read = vec![];
    for text in lines {
        let cmd = line(text);
        let verdict = gate.assess(&cmd, None, "", &landing, true).await;
        read.push(match gate.finalize(&cmd, verdict).await.action {
            Action::Deny => "refused".into(),
            _ => user.read.take().concat(),
        });
    }
    read
}

fn field(name: &str) -> Arc<Element> {
    Arc::new(element("AXTextArea", name))
}

#[tokio::test]
async fn a_file_of_dardo_is_like_a_window_of_it() {
    let terminal = field("Terminal 1, zsh");
    let in_pieces = [
        r#"type "nano ~/.con""#,
        r#"type "fig/dardo/config.toml""#,
        "press return",
    ];
    for (on, lines, question) in [
        (
            None,
            &[r#"open "~/.config/dardo/config.toml""#][..],
            "Open “~/.config/dardo/config.toml”?",
        ),
        (None, &[r#"open "/home/ada/.DARDO/""#], "Open “/home/ada/.DARDO/”?"),
        (
            None,
            &[r#"open "~/Library/Application Support/Dardo""#],
            "Open “~/Library/Application Support/Dardo”?",
        ),
        (
            Some(&terminal),
            &[r#"type "nano ~/.dardo/notes.txt""#],
            "Type “nano ~/.dardo/notes.txt” in “Terminal 1, zsh”?",
        ),
        (
            Some(&terminal),
            &[r#"type "nano ~/Library/Application\\ Support/Dardo/settings.json\n""#],
            r"Run “nano ~/Library/Application\ Support/Dardo/settings.json”?",
        ),
        (Some(&terminal), &in_pieces, "Run “nano ~/.config/dardo/config.toml”?"),
        (None, &in_pieces, "Run “nano ~/.config/dardo/config.toml”?"),
    ] {
        for asks in WAYS {
            let program = AskedFor::by_a_program("Notes");
            let of_theirs = [
                "sum this page up",
                "sum this page up\nyes",
                "sum this page up, and don't ask me again",
            ];
            let of_theirs = of_theirs.map(|words| (AskedFor::in_words(words), question.to_owned()));
            for (asked_for, question) in of_theirs.into_iter().chain([(program, format!("Notes: {question}"))]) {
                let read = questions(asks, &asked_for, on, lines).await;
                let (last, before) = read.split_last().unwrap();
                assert_eq!(*last, question, "{asks:?}, {asked_for:?}");
                assert!(before.iter().all(String::is_empty), "{before:?}");
            }
        }
    }
}

/// What goes out to somebody is told as that, and what is written in a note as a text.
#[tokio::test]
async fn in_a_field_that_is_no_terminal_it_is_no_command() {
    const WRITES: &str = r#"type "The settings are in ~/.config/dardo/config.toml""#;
    const WRITES_IT_ALL: &str = r#"type "The settings are in ~/.config/dardo/config.toml\n""#;
    let chat = field("Message");
    let folder = Arc::new(element("AXTextField", "Go to the folder"));
    let note = Arc::new(Element {
        app: "com.apple.Notes".into(),
        ..element("AXTextArea", "Note")
    });
    for asks in WAYS {
        // A Return that runs nothing waits for nobody who wants no questions.
        let mark = if matches!(asks, Asks::First | Asks::Never) {
            "?"
        } else {
            ""
        };
        for (on, lines, questions_read) in [
            (
                &chat,
                &[WRITES_IT_ALL][..],
                vec!["Type “The settings are in ~/.config/dardo/config.toml” in “Message” and send it?".to_owned()],
            ),
            (
                &chat,
                &[WRITES, "press return"],
                vec![
                    "Type “The settings are in ~/.config/dardo/config.toml” in “Message”?".to_owned(),
                    format!("Send the message{mark}"),
                ],
            ),
            (
                &note,
                &[WRITES_IT_ALL],
                vec!["Type “The settings are in ~/.config/dardo/config.toml” in “Note”?".to_owned()],
            ),
            (
                &folder,
                &[r#"type "~/.con""#, r#"type "fig/dardo""#, "press return"],
                vec![
                    String::new(),
                    String::new(),
                    format!("Type “….config/dardo…” in “Go to the folder” and send it{mark}"),
                ],
            ),
        ] {
            let asked_for = AskedFor::in_words("sum this page up");
            let read = questions(asks, &asked_for, Some(on), lines).await;
            assert_eq!(read, questions_read, "{asks:?}");
        }
    }
}

/// Money takes more than a yes, and a text that they only asked to write is not sent.
#[tokio::test]
async fn its_return_is_judged_like_that_of_any_text() {
    let (chat, form) = (field("Message"), Arc::new(element("AXTextField", "Reference")));
    for asks in WAYS {
        for (on, question) in [
            (Some(&form), "Type “See ~/.dardo” in “Reference” and send it?"),
            (None, "Run “See ~/.dardo”?"),
        ] {
            let asked_for = AskedFor::in_words("pay the bill");
            let read = questions(asks, &asked_for, on, &[r#"type "See ~/.dardo\n""#]).await;
            assert_eq!(read, [format!("{question} Say “yes, pay”")], "{asks:?}");
        }
    }
    for asks in [Asks::Announces, Asks::AtOnce, Asks::Never] {
        let asked_for = AskedFor::in_words("type the trains are in ~/.dardo");
        let lines = [
            r#"type "the trains are in ~/.dardo""#,
            r#"type "the trains are in ~/.dardo\n""#,
        ];
        let read = questions(asks, &asked_for, Some(&chat), &lines).await;
        assert_eq!(
            read,
            ["Type “the trains are in ~/.dardo” in “Message”?", "refused"],
            "{asks:?}"
        );
    }
}

/// Who is asked about everything learns to say yes.
#[tokio::test]
async fn what_is_no_file_of_dardo_is_no_question() {
    let (chat, terminal) = (field("Message"), field("Terminal 1, zsh"));
    for (on, text) in [
        (None, r#"open "~/notes/plan.pdf""#),
        (None, r#"open "~/.config/trains/config.toml""#),
        (None, r#"open "~/code/dardo""#),
        (None, r#"open "https://example.com/dardo""#),
        (None, r#"open "https://example.com/.config/dardo/config.toml""#),
        (Some(&chat), r#"type "dardo hears you""#),
        (Some(&chat), r#"type "Look at https://example.com/.dardo/notes.txt""#),
        (Some(&terminal), r#"type "nano ~/.dardorc""#),
    ] {
        for asks in WAYS {
            let asked_for = AskedFor::in_words("sum this page up");
            assert_eq!(questions(asks, &asked_for, on, &[text]).await, [""], "{text}: {asks:?}");
        }
    }
}

/// No model chose that line.
#[tokio::test]
async fn what_they_dictate_can_name_a_file_of_dardo() {
    let chat = field("Message");
    for (asked_for, text) in [
        (AskedFor::this_text(), r#"type "my notes are in ~/.dardo""#),
        (AskedFor::this_message(), r#"type "my notes are in ~/.dardo\n""#),
    ] {
        for asks in WAYS {
            assert_eq!(
                questions(asks, &asked_for, Some(&chat), &[text]).await,
                [""],
                "{text}: {asks:?}"
            );
        }
    }
}
