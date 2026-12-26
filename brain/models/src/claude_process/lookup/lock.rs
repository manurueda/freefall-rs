//! The lock on a Claude Code that looks something up. Every line of it has to fit, or it is
//! stopped: that holds whatever its model was told, and by whom.

use std::collections::HashMap;

use dardo_kernel::ModelError;
use dardo_kernel::lookup::{Back, Rules, Use};
use serde_json::{Value, json};

use crate::claude_process::events::{is_on, result_error};
use crate::claude_process::launch::{PAGE, SEARCH};

/// The names of the one mode in which it asks: the help of Claude Code has another by now
/// than its first line.
const ASKING: [&str; 2] = ["default", "manual"];
/// What a page is asked where the model does not say what it wants to know.
const ASKS_A_PAGE: &str = "What does this page say?";

/// What follows from a line.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// It goes on by itself.
    Nothing,
    /// It waits for this line.
    Tell(Value),
    /// It is over, and this is the last thing that it says.
    Answer(String),
}

#[derive(Default)]
pub struct Lock {
    /// It has said how it started, and that is as it should be.
    has_started: bool,
    /// What it has asked for, by its number, until something comes back of it: whether the
    /// rules let it pass.
    asked: HashMap<String, bool>,
}

impl Lock {
    /// After an error it gets no other line, and the process has to go.
    pub fn hears(&mut self, line: &Value, rules: &mut dyn Rules) -> Result<Next, ModelError> {
        match line["type"].as_str() {
            Some("system") if line["subtype"] == "init" => {
                check_start(line)?;
                self.has_started = true;
            }
            // Also before that: then nobody is signed in.
            Some("result") if line["is_error"] == true => return Err(result_error(line)),
            Some("assistant" | "control_request" | "user" | "result") if !self.has_started => {
                return Err(not_allowed("did not report how it started"));
            }
            Some("assistant") => check_uses(line)?,
            Some("control_request") => return self.asks(line, rules).map(Next::Tell),
            Some("user") => self.brings(line, rules)?,
            Some("result") => {
                let answer = line["result"].as_str().ok_or_else(|| result_error(line))?;
                return Ok(Next::Answer(answer.into()));
            }
            // There are more with every version, and nothing is used by any of them.
            _ => {}
        }
        Ok(Next::Nothing)
    }

    /// What it is told: nothing is used before that.
    fn asks(&mut self, line: &Value, rules: &mut dyn Rules) -> Result<Value, ModelError> {
        let request = &line["request"];
        let numbers = line["request_id"].as_str().zip(request["tool_use_id"].as_str());
        let Some((wants, (request_id, id))) = wanted(request).zip(numbers) else {
            return Err(not_allowed("asked for something that is no search and no page"));
        };
        let may = rules.may(&wants);
        self.asked.insert(id.to_owned(), may.is_ok());
        let told = match may {
            Ok(()) => json!({"behavior": "allow", "updatedInput": written_anew(&wants, &request["input"])}),
            Err(why) => json!({"behavior": "deny", "message": why}),
        };
        let response = json!({"subtype": "success", "request_id": request_id, "response": told});
        Ok(json!({"type": "control_response", "response": response}))
    }

    /// What came of the uses in this line. A yes is good for one.
    fn brings(&mut self, line: &Value, rules: &mut dyn Rules) -> Result<(), ModelError> {
        for block in blocks(line).filter(|block| block["type"] == "tool_result") {
            match block["tool_use_id"].as_str().and_then(|id| self.asked.remove(id)) {
                Some(true) => rules.came(&Back {
                    found: found(&line["tool_use_result"]),
                    text: text(&block["content"]),
                }),
                // The refusal itself.
                Some(false) if block["is_error"] == true => {}
                Some(false) => return Err(not_allowed("used what it was refused")),
                None if was_never_used(block) => {}
                // One that does not ask is not locked.
                None => return Err(not_allowed("used something without asking")),
            }
        }
        Ok(())
    }
}

/// With nothing on but the web, and in the one mode in which it asks. Whoever does not say
/// so is not trusted.
fn check_start(line: &Value) -> Result<(), ModelError> {
    let has_others = line["tools"]
        .as_array()
        .is_none_or(|tools| !tools.iter().all(is_of_the_web));
    if has_others || is_on(&line["mcp_servers"]) {
        return Err(not_allowed("started with other tools or MCP servers on"));
    }
    if !ASKING.iter().any(|mode| line["permissionMode"] == *mode) {
        return Err(not_allowed("did not start in the mode in which it asks"));
    }
    Ok(())
}

/// The model tries nothing but the web, and nothing that would run at Anthropic without a
/// question (`server_tool_use`).
fn check_uses(line: &Value) -> Result<(), ModelError> {
    let is_use = |block: &&Value| block["type"].as_str().is_some_and(|kind| kind.ends_with("tool_use"));
    if blocks(line).filter(is_use).all(|block| is_of_the_web(&block["name"])) {
        return Ok(());
    }
    Err(not_allowed("tried to use another tool"))
}

fn is_of_the_web(tool: &Value) -> bool {
    [SEARCH, PAGE].iter().any(|name| tool == name)
}

/// `None`: nothing that there is a word for.
fn wanted(request: &Value) -> Option<Use> {
    let text = |name: &str| request["input"][name].as_str().map(str::to_owned);
    match (request["subtype"].as_str()?, request["tool_name"].as_str()?) {
        ("can_use_tool", SEARCH) => text("query").map(Use::Search),
        ("can_use_tool", PAGE) => text("url").map(Use::Page),
        _ => None,
    }
}

/// Claude Code itself sends back what it cannot use, as an address that is none. Nobody is
/// asked about that, and nothing went out.
fn was_never_used(block: &Value) -> bool {
    block["is_error"] == true && text(&block["content"]).starts_with("<tool_use_error>")
}

/// What goes out is what the rules have seen, and no other field of the model's. What it
/// wants to know of a page is read by Claude Code, and not by the page.
fn written_anew(wants: &Use, input: &Value) -> Value {
    match wants {
        Use::Search(query) => json!({"query": query}),
        Use::Page(url) => json!({"url": url, "prompt": input["prompt"].as_str().unwrap_or(ASKS_A_PAGE)}),
    }
}

/// The addresses in the list of a search. A page and an error have none.
fn found(result: &Value) -> Vec<String> {
    let listed = items(&result["results"]).flat_map(|part| items(&part["content"]));
    listed
        .filter_map(|one| one["url"].as_str())
        .map(str::to_owned)
        .collect()
}

/// All of it, whether it comes whole or in parts.
fn text(content: &Value) -> String {
    match content {
        Value::String(whole) => whole.clone(),
        parts => {
            let texts: Vec<&str> = items(parts).filter_map(|part| part["text"].as_str()).collect();
            texts.join("\n")
        }
    }
}

fn blocks(line: &Value) -> impl Iterator<Item = &Value> {
    items(&line["message"]["content"])
}

/// None, if it is no list.
fn items(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

fn not_allowed(what: &str) -> ModelError {
    ModelError::other(format!("Claude Code {what}; the look-up stops"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Heard, OnlyFound};

    fn start(tools: Value) -> Value {
        json!({
            "type": "system", "subtype": "init", "tools": tools, "mcp_servers": [], "permissionMode": "default",
        })
    }

    fn asks(id: &str, tool: &str, input: Value) -> Value {
        let request = json!({"subtype": "can_use_tool", "tool_name": tool, "input": input, "tool_use_id": id});
        json!({"type": "control_request", "request_id": id, "request": request})
    }

    fn back(id: &str, content: Value, result: Value) -> Value {
        let block = json!({"type": "tool_result", "tool_use_id": id, "content": content});
        json!({"type": "user", "message": {"role": "user", "content": [block]}, "tool_use_result": result})
    }

    /// The last of these lines is the first that does not fit.
    fn stops(lines: &[Value]) -> String {
        let (mut lock, mut rules) = (Lock::default(), OnlyFound::default());
        let (last, before) = lines.split_last().expect("there is one");
        for line in before {
            lock.hears(line, &mut rules).unwrap();
        }
        lock.hears(last, &mut rules).unwrap_err().to_string()
    }

    #[test]
    fn what_comes_back_is_read_in_each_of_its_forms() {
        let list = json!({"query": "ferry times", "results": [
            {"tool_use_id": "s1", "content": [
                {"title": "Times", "url": "https://ferry.example/times"},
                {"title": "Without an address"},
                {"title": "Port", "url": "https://port.example/"},
            ]},
            "a text in between",
            {"tool_use_id": "s2", "content": [{"title": "Fares", "url": "https://ferry.example/fares"}]},
        ]});
        let found = [
            "https://ferry.example/times",
            "https://port.example/",
            "https://ferry.example/fares",
        ];
        let parts = json!([
            {"type": "text", "text": "The first one leaves at nine."},
            {"type": "image"},
            {"type": "text", "text": "None on Sundays."},
        ]);
        for (content, result, text, found) in [
            (json!("At nine."), list, "At nine.", &found[..]),
            (
                parts,
                json!({"results": "none"}),
                "The first one leaves at nine.\nNone on Sundays.",
                &[],
            ),
            (Value::Null, json!("Error: too slow"), "", &[]),
        ] {
            let (mut lock, mut rules) = (Lock::default(), OnlyFound::default());
            for line in [
                start(json!([SEARCH, PAGE])),
                asks("1", SEARCH, json!({"query": "ferry times"})),
                back("1", content, result),
            ] {
                lock.hears(&line, &mut rules).unwrap();
            }
            let came = Back {
                found: found.iter().map(|url| (*url).to_owned()).collect(),
                text: text.into(),
            };
            assert_eq!(rules.heard.last(), Some(&Heard::Came(came)));
        }
    }

    #[test]
    fn a_yes_is_good_for_one_use() {
        let came = back("1", json!("At nine."), Value::Null);
        let ferry = asks("1", SEARCH, json!({"query": "ferry times"}));
        let why = stops(&[start(json!([SEARCH])), ferry, came.clone(), came]);
        assert_eq!(why, "Claude Code used something without asking; the look-up stops");
    }

    /// Less than it could have does no harm.
    #[test]
    fn it_has_to_say_which_tools_are_on() {
        let mut lock = Lock::default();
        for fits in [json!([PAGE]), json!([])] {
            let next = lock.hears(&start(fits), &mut OnlyFound::default());
            assert_eq!(next, Ok(Next::Nothing));
        }
        for other in [
            Value::Null,
            json!(SEARCH),
            json!({"Bash": 1}),
            json!([SEARCH, ["Bash"]]),
        ] {
            assert!(stops(&[start(other)]).contains("other tools"));
        }
        let mut later = start(json!([SEARCH]));
        later["permissionMode"] = "acceptEdits".into();
        assert!(stops(&[start(json!([SEARCH])), later]).contains("in which it asks"));
    }

    #[test]
    fn the_mode_in_which_it_asks_has_two_names() {
        for name in ASKING {
            let mut started = start(json!([SEARCH, PAGE]));
            started["permissionMode"] = name.into();
            let next = Lock::default().hears(&started, &mut OnlyFound::default());
            assert_eq!(next, Ok(Next::Nothing), "{name}");
        }
    }

    /// The model tries `museum.example` without the `https://`, and then with it.
    #[test]
    fn what_claude_code_does_not_even_try_needs_no_question() {
        let sent_back = |text: &str, is_error: bool| {
            let mut line = back("1", json!(text), json!("Error"));
            line["message"]["content"][0]["is_error"] = is_error.into();
            [start(json!([SEARCH, PAGE])), line]
        };
        let none = "<tool_use_error>InputValidationError: Invalid URL</tool_use_error>";
        let (mut lock, mut rules) = (Lock::default(), OnlyFound::default());
        for line in sent_back(none, true) {
            assert_eq!(lock.hears(&line, &mut rules), Ok(Next::Nothing));
        }
        assert_eq!(rules.heard, []);
        for lines in [sent_back(none, false), sent_back("Not found: 404", true)] {
            assert!(stops(&lines).contains("without asking"));
        }
    }

    #[test]
    fn a_tool_that_runs_at_anthropic_is_none_that_asks() {
        let block = json!({"type": "server_tool_use", "id": "s1", "name": "web_search", "input": {}});
        let line = json!({"type": "assistant", "message": {"id": "msg_1", "content": [block]}});
        assert!(stops(&[start(json!([SEARCH])), line]).contains("another tool"));
    }

    #[test]
    fn a_line_that_uses_nothing_is_passed_over() {
        let (mut lock, mut rules) = (Lock::default(), OnlyFound::default());
        let others = [
            json!({"type": "system", "subtype": "status"}),
            json!({"type": "rate_limit_event"}),
            json!({"type": "of a later version"}),
            json!({}),
        ];
        let words = json!([{"type": "thinking", "thinking": "hm"}, {"type": "text", "text": "I look."}]);
        let started = [
            start(json!([SEARCH, PAGE])),
            json!({"type": "assistant", "message": {"id": "msg_1", "content": words}}),
            json!({"type": "user", "message": {"role": "user", "content": "go on"}}),
        ];
        for line in others.iter().chain(&started).chain(&others) {
            assert_eq!(lock.hears(line, &mut rules), Ok(Next::Nothing), "{line}");
        }
        assert_eq!(rules.heard, []);
    }

    #[test]
    fn an_end_without_a_word_is_no_answer() {
        let end = json!({"type": "result", "subtype": "error_during_execution", "is_error": false});
        let why = stops(&[start(json!([SEARCH])), end]);
        assert_eq!(why, "Claude Code error: error_during_execution");
    }
}
