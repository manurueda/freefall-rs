//! What a line of Claude Code's output says.

use dardo_kernel::model::Cause;
use dardo_kernel::{ModelError, StreamTiming};
use serde_json::Value;

use super::limits::{full_until, now};
use crate::anthropic::{self, Said};

#[derive(Debug, PartialEq)]
pub enum Event {
    /// A turn begins, with every tool off.
    Started,
    /// The model's message does.
    Begins,
    Text(String),
    /// The model does not go on with its message. Claude Code may ask another one.
    Refused(ModelError),
    /// The model's message is complete. Only bookkeeping follows.
    Answered,
    /// How much of the user's plan is used. When nothing is left: until when, in seconds
    /// since 1970.
    Plan {
        full_until: Option<f64>,
    },
    /// The turn is over, and how it went: when it failed, in its own words. Of one that was
    /// interrupted nobody reads them.
    Over(Result<(), String>),
    Other,
}

/// An error here is a process that is not locked down, or that makes no
/// sense: it takes no other turn.
pub fn read(line: &Value, timing: &StreamTiming) -> Result<Event, ModelError> {
    match line["type"].as_str() {
        Some("system") if line["subtype"] == "init" => {
            if is_on(&line["tools"]) || is_on(&line["mcp_servers"]) {
                return Err(ModelError::other(
                    "Claude Code started with tools or MCP servers on; refusing to plan",
                ));
            }
            Ok(Event::Started)
        }
        Some("stream_event") => {
            let event = &line["event"];
            if event["content_block"]["type"] == "tool_use" {
                return Err(ModelError::other("Claude Code tried to use a tool; the step stops"));
            }
            Ok(match anthropic::read(event, timing) {
                Err(why) if why.cause == Cause::Refused => Event::Refused(why),
                said => match said? {
                    Said::Text(text) => Event::Text(text),
                    Said::End => Event::Answered,
                    Said::Nothing if event["type"] == "message_start" => Event::Begins,
                    Said::Nothing => Event::Other,
                },
            })
        }
        Some("rate_limit_event") => Ok(Event::Plan {
            full_until: full_until(&line["rate_limit_info"], now()),
        }),
        Some("result") if line["is_error"] == true => Ok(Event::Over(Err(why(line)))),
        Some("result") => Ok(Event::Over(Ok(()))),
        _ => Ok(Event::Other),
    }
}

/// Anything but nothing, `false` or an empty list.
fn is_on(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

fn why(line: &Value) -> String {
    let text = ["result", "subtype"]
        .iter()
        .find_map(|k| line[*k].as_str().filter(|t| !t.is_empty()));
    text.unwrap_or("error").to_owned()
}
