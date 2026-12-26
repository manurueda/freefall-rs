//! Claude Code as somebody who looks one thing up on the web. It can search and read a
//! page, and asks before each time. That holds by `lock`, not by its instructions.

mod lock;
mod tokens;

use std::cell::Cell;

use dardo_kernel::lookup::{Lookup, Rules};
use dardo_kernel::{ModelError, Tokens};
use futures_util::future::LocalBoxFuture;
use tokio::io::AsyncWriteExt;

use self::lock::{Lock, Next};
use self::tokens::Took;
use super::{ClaudeCode, ClaudeProcess, message, or_default};

/// Each question has a process of its own. It is gone with the answer, and as soon as
/// nobody waits for one.
pub struct ClaudeLookup {
    claude: ClaudeCode,
    model: String,
    effort: Option<String>,
    system: String,
}

impl ClaudeLookup {
    /// An empty `model` is the usual one. `system` says how to look, and how to answer.
    pub fn new(claude: ClaudeCode, model: &str, effort: Option<&str>, system: &str) -> ClaudeLookup {
        ClaudeLookup {
            claude,
            model: or_default(model).into(),
            effort: effort.map(str::to_owned),
            system: system.into(),
        }
    }
}

impl Lookup for ClaudeLookup {
    fn ask<'a>(
        &'a self,
        question: &'a str,
        rules: &'a mut dyn Rules,
        used: &'a Cell<Tokens>,
    ) -> LocalBoxFuture<'a, Result<String, ModelError>> {
        Box::pin(async move {
            let effort = self.effort.as_deref();
            let mut process = self.claude.start_to_look_up(&self.model, effort, &self.system)?;
            process.look_up(question, rules, used).await
        })
    }
}

impl ClaudeProcess {
    /// The last thing that it says. It gets no other question.
    async fn look_up(
        &mut self,
        question: &str,
        rules: &mut dyn Rules,
        used: &Cell<Tokens>,
    ) -> Result<String, ModelError> {
        let (mut lock, mut took) = (Lock::default(), Took::default());
        self.unsent = message(question, &[]);
        loop {
            // A process that is gone says why on its output, so a failed write is left for
            // the read.
            let _ = self.input.write_all_buf(&mut self.unsent).await;
            let Some(line) = self.output.recv().await else {
                return Err(self.ended().await);
            };
            // First of all, for a line that does not fit has its tokens too.
            used.set(took.hears(&line));
            match lock.hears(&line, rules)? {
                Next::Nothing => {}
                Next::Tell(line) => self.unsent.extend(format!("{line}\n").into_bytes()),
                Next::Answer(answer) => return Ok(answer),
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use dardo_kernel::lookup::{Back, Use};
    use futures_util::future::{Either, join, select};
    use serde_json::{Value, json};
    use tokio::time::sleep;

    use super::*;
    use crate::testing::{Heard, NOT_FOUND, OnlyFound, Stub};

    const QUESTION: &str = "When does the museum close?";
    const HOURS: &str = "https://museum.example/hours";

    /// The answer of a program that does this, or why there is none, and what it took.
    async fn ask(stub: &Stub, rules: &mut OnlyFound) -> (Result<String, String>, Tokens) {
        let used = Cell::default();
        let answer = lookup(stub).ask(QUESTION, rules, &used).await;
        (answer.map_err(|e| e.to_string()), used.get())
    }

    fn lookup(stub: &Stub) -> ClaudeLookup {
        ClaudeLookup::new(ClaudeCode::new(&stub.env()), "m", None, "SYS")
    }

    /// It starts, asks whether it may search, and finds [`HOURS`].
    fn searches() -> String {
        let input = json!({"query": "museum hours", "mode": "standard", "allowed_domains": ["museum.example"]});
        let list = json!({"tool_use_id": "srvtoolu_1", "content": [{"title": "Hours", "url": HOURS}]});
        let result = json!({"query": "museum hours", "results": [list, "a text in between"], "durationSeconds": 4.1});
        format!("looks; asks 1 WebSearch '{input}'; back 1 '\"One page: Hours\"' '{result}'")
    }

    /// What the rules hear of that.
    fn searched() -> [Heard; 2] {
        let search = Heard::Wants(Use::Search("museum hours".into()));
        [search, came(&[HOURS], "One page: Hours")]
    }

    fn came(found: &[&str], text: &str) -> Heard {
        Heard::Came(Back {
            found: found.iter().map(|url| url.to_string()).collect(),
            text: text.into(),
        })
    }

    fn reads() -> Heard {
        Heard::Wants(Use::Page(HOURS.into()))
    }

    /// What the program was told after its question.
    fn told(stub: &Stub) -> Vec<Value> {
        stub.messages().split_off(1)
    }

    fn allowed(request: &str, input: Value) -> Value {
        answer_to(request, json!({"behavior": "allow", "updatedInput": input}))
    }

    fn refused(request: &str) -> Value {
        answer_to(request, json!({"behavior": "deny", "message": NOT_FOUND}))
    }

    fn answer_to(request: &str, answer: Value) -> Value {
        let response = json!({"subtype": "success", "request_id": request, "response": answer});
        json!({"type": "control_response", "response": response})
    }

    #[tokio::test]
    async fn it_has_the_web_and_no_key_and_works_in_an_empty_folder() {
        // No settings: an empty argument follows.
        let started = "-p --input-format stream-json --output-format stream-json --verbose \
                       --tools WebSearch,WebFetch --strict-mcp-config --setting-sources  \
                       --disable-slash-commands --no-session-persistence --permission-prompt-tool stdio \
                       --permission-mode default --settings {\"permissions\":{\"ask\":[\"WebSearch\",\"WebFetch\"]}}";
        for (model, effort, rest) in [
            ("claude-haiku-5-5", None, "--model claude-haiku-5-5 --system-prompt SYS"),
            (
                "",
                Some("low"),
                "--model claude-sonnet-5-6 --effort low --system-prompt SYS",
            ),
        ] {
            let stub = Stub::claude("ls -A | wc -l > \"$seen/files\"; looks; over 'At six.'");
            let lookup = ClaudeLookup::new(ClaudeCode::new(&stub.env()), model, effort, "SYS");
            let (mut rules, used) = (OnlyFound::default(), Cell::default());
            assert_eq!(lookup.ask(QUESTION, &mut rules, &used).await.unwrap(), "At six.");
            assert_eq!(stub.seen("args").join(" "), format!("{started} {rest}"));
            let vars = stub.seen("env");
            assert!(!vars.iter().any(|v| v.contains("sk-ant") || v.starts_with("DARDO")));
            assert_eq!(stub.seen("files")[0].trim(), "0");
            let folder = &stub.seen("folder")[0];
            assert!(folder.contains("dardo-claude-"), "{folder}");
            stub.wait_gone(0).await;
            assert!(!Path::new(folder).exists());
        }
    }

    #[tokio::test]
    async fn it_searches_and_says_what_it_has_found() {
        let stub = Stub::claude(&format!(
            r#"{}; over 'ANSWER \"It closes at six.\" \"{HOURS}\"'"#,
            searches()
        ));
        let mut rules = OnlyFound::default();
        let (answer, used) = ask(&stub, &mut rules).await;
        assert_eq!(answer.unwrap(), format!("ANSWER \"It closes at six.\" \"{HOURS}\""));
        assert_eq!(rules.heard, searched());
        let of_both_models = Tokens {
            input: 19_965,
            cached: 3971,
            output: 858,
            microdollars: 21_539,
            unpriced: 0,
        };
        assert_eq!(used, of_both_models);
        let content = json!([{"type": "text", "text": QUESTION}]);
        let question = json!({"type": "user", "message": {"role": "user", "content": content}});
        assert_eq!(stub.messages()[0], question);
    }

    #[tokio::test]
    async fn it_uses_what_the_rules_have_seen_and_nothing_else() {
        let asks = json!({"url": HOURS, "prompt": "When does it close?", "extra": "x"});
        let only_opens = json!({"url": HOURS, "mode": "raw"});
        let result = json!({"code": 200, "result": "It closes at six.", "url": HOURS});
        let stub = Stub::claude(&format!(
            "{}; asks 2 WebFetch '{asks}'; back 2 '\"It closes at six.\"' '{result}'; \
             asks 3 WebFetch '{only_opens}'; nothing 3 'Too slow.'; over 'At six.'",
            searches()
        ));
        let mut rules = OnlyFound::default();
        assert_eq!(ask(&stub, &mut rules).await.0.unwrap(), "At six.");
        assert_eq!(
            told(&stub),
            [
                allowed("r1", json!({"query": "museum hours"})),
                allowed("r2", json!({"url": HOURS, "prompt": "When does it close?"})),
                allowed("r3", json!({"url": HOURS, "prompt": "What does this page say?"})),
            ]
        );
        let pages = [reads(), came(&[], "It closes at six."), reads(), came(&[], "Too slow.")];
        assert_eq!(rules.heard[..2], searched());
        assert_eq!(rules.heard[2..], pages);
    }

    #[tokio::test]
    async fn a_no_reaches_the_model_and_it_goes_on() {
        let page = json!({"url": HOURS});
        let stub = Stub::claude(&format!(
            "looks; asks 1 WebFetch '{page}'; nothing 1 '{NOT_FOUND}'; over 'Nobody says.'"
        ));
        let mut rules = OnlyFound::default();
        assert_eq!(ask(&stub, &mut rules).await.0.unwrap(), "Nobody says.");
        assert_eq!(told(&stub), [refused("r1")]);
        assert_eq!(rules.heard, [reads()]);
    }

    #[tokio::test]
    async fn two_at_once_each_get_their_own_answer() {
        let (page, search) = (json!({"url": HOURS}), json!({"query": "ferry times"}));
        let stub = Stub::claude(&format!(
            "looks; uses 1 WebFetch '{page}'; uses 2 WebSearch '{search}'; \
             wants 1 WebFetch '{page}'; wants 2 WebSearch '{search}'; hear; hear; \
             back 2 '\"The last one leaves at nine.\"' '{{}}'; nothing 1 '{NOT_FOUND}'; over 'At nine.'"
        ));
        let mut rules = OnlyFound::default();
        assert_eq!(ask(&stub, &mut rules).await.0.unwrap(), "At nine.");
        assert_eq!(told(&stub), [refused("r1"), allowed("r2", search)]);
        let searches = Heard::Wants(Use::Search("ferry times".into()));
        let back = came(&[], "The last one leaves at nine.");
        assert_eq!(rules.heard, [reads(), searches, back]);
    }

    /// Each of them would have an answer in the end, if nobody stopped it.
    #[tokio::test]
    async fn what_does_not_fit_ends_the_question_and_the_process() {
        let starts = |field: &str, value: Value| {
            let mut line = json!({
                "type": "system", "subtype": "init", "tools": ["WebFetch", "WebSearch"], "mcp_servers": [],
                "permissionMode": "default",
            });
            line[field] = value;
            format!("event '{line}'")
        };
        let mode = |mode: Value| starts("permissionMode", mode);
        let search = r#"1 WebSearch '{"query":"museum hours"}'"#;
        let page = format!("1 WebFetch '{}'", json!({"url": HOURS}));
        let back = r#"back 1 '"All of it."' '{}'"#;
        let other_kind = json!({"type": "control_request", "request_id": "r1", "request": {"subtype": "mcp_message"}});
        let (others, asks, early, neither) = (
            "started with other tools or MCP servers on",
            "did not start in the mode in which it asks",
            "did not report how it started",
            "asked for something that is no search and no page",
        );
        for (turn, why) in [
            (starts("tools", json!(["WebFetch", "WebSearch", "Bash"])), others),
            (starts("mcp_servers", json!([{"name": "mail"}])), others),
            (mode(json!("bypassPermissions")), asks),
            (mode(json!("acceptEdits")), asks),
            (mode(json!("plan")), asks),
            (mode(json!("dontAsk")), asks),
            (mode(Value::Null), asks),
            (format!("uses {search}; looks"), early),
            (format!("wants {search}; looks"), early),
            (format!("{back}; looks"), early),
            ("over 'At five.'; looks".into(), early),
            (r#"looks; wants 1 Bash '{"command":"ls"}'"#.into(), neither),
            (
                r#"looks; uses 1 Bash '{"command":"ls"}'"#.into(),
                "tried to use another tool",
            ),
            (format!("looks; event '{other_kind}'"), neither),
            (r#"looks; wants 1 WebSearch '{"words":"museum"}'"#.into(), neither),
            (format!("looks; uses {search}; {back}"), "used something without asking"),
            (format!("looks; asks {page}; {back}"), "used what it was refused"),
        ] {
            let stub = Stub::claude(&format!("{turn}; over 'At six.'; exec sleep 60"));
            let mut rules = OnlyFound::default();
            let error = ask(&stub, &mut rules).await.0.unwrap_err();
            assert_eq!(error, format!("Claude Code {why}; the look-up stops"), "{turn}");
            assert!(
                !rules.heard.iter().any(|heard| matches!(heard, Heard::Came(_))),
                "{turn}"
            );
            stub.wait_gone(0).await;
        }
    }

    #[tokio::test]
    async fn one_that_nobody_waits_for_is_gone_and_its_tokens_are_known() {
        let stub = Stub::claude(r#"looks; asks 1 WebSearch '{"query":"museum hours"}'; exec sleep 60"#);
        let (lookup, mut rules, used) = (lookup(&stub), OnlyFound::default(), Cell::default());
        let is_told = Box::pin(stub.wait_seen("messages", 2));
        let Either::Right((_, asks)) = select(lookup.ask(QUESTION, &mut rules, &used), is_told).await else {
            panic!("it still searches");
        };
        drop(asks);
        stub.wait_gone(0).await;
        let of_the_first_message = Tokens {
            input: 2304,
            cached: 1669,
            output: 17,
            microdollars: 2873,
            unpriced: 0,
        };
        assert_eq!(used.get(), of_the_first_message);
    }

    #[tokio::test]
    async fn says_why_there_is_no_answer_as_a_turn_does() {
        let signed_out =
            "Claude Code is not signed in. Run `claude` once in Terminal and sign in with your Claude account.";
        for (turn, why) in [
            (r#"looks; fail '"result":"Not logged in"'"#, signed_out),
            (r#"fail '"result":"Invalid API key. Please run /login"'"#, signed_out),
            ("echo 'Please run /login' >&2; exit 1", signed_out),
            (
                r#"looks; fail '"subtype":"success","result":"You have hit your limit"'"#,
                "Claude Code error: You have hit your limit",
            ),
            ("looks; exit 1", "Claude Code ended without an answer"),
        ] {
            let stub = Stub::claude(turn);
            let (answer, used) = ask(&stub, &mut OnlyFound::default()).await;
            assert_eq!(answer.unwrap_err(), why, "{turn}");
            assert_eq!(used, Tokens::default(), "{turn}");
        }
    }

    /// Whoever asks says how long that may be.
    #[tokio::test(start_paused = true)]
    async fn it_may_take_as_long_as_it_needs() {
        let stub = Stub::claude("looks; wait_for go; over 'At six.'");
        let mut rules = OnlyFound::default();
        let an_hour = async {
            sleep(Duration::from_secs(3600)).await;
            stub.tell("go");
        };
        let ((answer, _), ()) = join(ask(&stub, &mut rules), an_hour).await;
        assert_eq!(answer.unwrap(), "At six.");
    }
}
