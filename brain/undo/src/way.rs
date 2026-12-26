//! Which lines can be taken back, and how. What nobody can promise here never
//! begins before the user has finished.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use dardo_lines::apps::{self, is_terminal};
use dardo_lines::itself::part_of;
use dardo_lines::keys::{Key, is_media, is_modifier, unside};
use dardo_lines::links::link_error;
use dardo_lines::{Button, Command, Deed, Element, TEXT_FIELDS, Verb};
use dardo_text::text::lower;

/// What leads somewhere, on a Mac and then on a PC.
const PLACES: [&str; 8] = ["AXCell", "AXLink", "AXRow", "AXTab", "cell", "link", "row", "tab"];

/// What the same press turns back. Nobody can tell whether a radio button is a tab.
const SWITCHES: [&str; 5] = [
    "AXCheckBox",
    "AXDisclosureTriangle",
    "AXRadioButton",
    "checkbox",
    "radio",
];

/// The role of a password, on every system.
const PASSWORD: &str = "AXSecureTextField";

/// Browsers by their bundle ids, which is all that an element of a Mac says of its
/// app: `apps::is_browser` goes by the name. Whole ids: a page that Chrome made an
/// app of has Chrome's with more behind it, and no tabs.
const BROWSERS: [&str; 20] = [
    "ai.perplexity.comet",
    "app.zen-browser.zen",
    "com.apple.safari",
    "com.apple.safaritechnologypreview",
    "com.brave.browser",
    "com.duckduckgo.macos.browser",
    "com.google.chrome",
    "com.google.chrome.beta",
    "com.google.chrome.canary",
    "com.google.chrome.dev",
    "com.kagi.kagimacos",
    "com.microsoft.edgemac",
    "com.operasoftware.opera",
    "com.vivaldi.vivaldi",
    "company.thebrowser.browser",
    "company.thebrowser.dia",
    "org.chromium.chromium",
    "org.mozilla.firefox",
    "org.mozilla.firefoxdeveloperedition",
    "org.mozilla.nightly",
];

/// How a line is taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    /// It changes nothing.
    Looks,
    /// What was in front comes there again: an app, a window, a tab, a page.
    GoesTo,
    /// What it opened closes.
    Opens,
    /// The field holds what it held.
    Writes,
    /// The sound, the brightness or the music is as it was.
    Plays,
    /// The same press again.
    Turns,
    /// The place where they were in it.
    Scrolls,
    /// The clipboard has what it had.
    Copies,
}

/// How that line is taken back. `on`: what it lands on, one or several that may
/// take it, and all of them have to agree. `None`: nobody can promise it.
pub fn way(cmd: &Command, on: &[Arc<Element>]) -> Option<Way> {
    match &cmd.verb {
        Verb::Say(_) | Verb::Done(_) | Verb::Note(_) | Verb::Report | Verb::Wait(_) | Verb::Inspect(_) => {
            Some(Way::Looks)
        }
        Verb::Move(_) | Verb::Point(..) | Verb::Draw(_) | Verb::Erase(_) | Verb::Clear => Some(Way::Looks),
        Verb::Open { to_read: true, .. } => Some(Way::Looks),
        Verb::Open { name, .. } => (link_error(name).is_none() && part_of(name).is_none()).then_some(Way::Opens),
        Verb::Tab(_) => Some(Way::GoesTo),
        Verb::Click {
            button: Button::Left,
            times: 1,
            ..
        }
        | Verb::Use(_, Deed::Press) => agreed(on, pressed),
        // The hands click on what does not take the keys by itself, and that would press a button.
        Verb::Use(_, Deed::Focus) => agreed(on, pressed).filter(|way| *way == Way::GoesTo),
        Verb::Type(text) | Verb::Use(_, Deed::Type(text)) => {
            // A tab in it goes on into the next field, and nobody knows which that is.
            let stays_there = !cmd.presses_return() && !text.contains(char::is_control);
            agreed(on, |on| (stays_there && can_be_read(on)).then_some(Way::Writes))
        }
        Verb::Press(keys) => with_keys(keys, on),
        Verb::Scroll { .. } => Some(Way::Scrolls),
        Verb::Copy(_) => Some(Way::Copies),
        _ => None,
    }
}

/// What each of them says. `None`: there is none, nobody can use one of them, or two
/// say different things.
fn agreed(on: &[Arc<Element>], says: impl Fn(&Element) -> Option<Way>) -> Option<Way> {
    let mut ways = on.iter().map(|on| says(on).filter(|_| !on.is_disabled));
    let first = ways.next()??;
    ways.all(|way| way == Some(first)).then_some(first)
}

/// By a click or by its number.
fn pressed(on: &Element) -> Option<Way> {
    match on.role.as_str() {
        role if PLACES.contains(&role) || TEXT_FIELDS.contains(&role) => Some(Way::GoesTo),
        role if SWITCHES.contains(&role) => Some(Way::Turns),
        _ => None,
    }
}

/// All of them down together, whichever side they are on.
fn with_keys(keys: &[Key], on: &[Arc<Element>]) -> Option<Way> {
    let mut down: Vec<&str> = keys.iter().map(|key| unside(key)).collect();
    down.sort_unstable();
    // By the ids of a Mac alone: on a PC cmd is a key of the system, and with L it locks the computer.
    let is_browser = |on: &Element| BROWSERS.contains(&lower(&on.app).as_str());
    let has_tabs = |on: &Element| is_browser(on) || is_terminal(&on.app);
    let goes_to = |goes: bool| goes.then_some(Way::GoesTo);
    match down[..] {
        ["cmd", "n" | "t"] => Some(Way::Opens),
        ["c", "cmd"] => Some(Way::Copies),
        ["1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9", "cmd"] | ["[" | "]", "cmd", "shift"] => {
            agreed(on, |on| goes_to(has_tabs(on)))
        }
        // In a terminal it can clear what is written.
        ["cmd", "l"] => agreed(on, |on| goes_to(is_browser(on))),
        ["control", "tab"] | ["control", "shift", "tab"] => {
            agreed(on, |on| goes_to(has_tabs(on) || apps::is_browser(&on.app)))
        }
        // Where a text is they move the caret.
        ["end" | "home" | "pagedown" | "pageup"] => agreed(on, |on| (!takes_text(on)).then_some(Way::Scrolls)),
        _ => {
            let is_with_them = |&key: &Key| is_media(key) || is_modifier(key);
            let plays = keys.iter().any(|key| is_media(key)) && keys.iter().all(is_with_them);
            plays.then_some(Way::Plays)
        }
    }
}

/// It is a field, and what is in it can be read before and afterwards.
fn can_be_read(on: &Element) -> bool {
    let is_field = TEXT_FIELDS.contains(&on.role.as_str()) && on.takes_text != Some(false);
    is_field && on.hidden.is_none() && !is_in_a_terminal(on)
}

/// What is typed while it has the keys goes into a text.
fn takes_text(on: &Element) -> bool {
    let is_field = TEXT_FIELDS.contains(&on.role.as_str()) || on.role == PASSWORD;
    is_field || on.takes_text == Some(true) || is_in_a_terminal(on)
}

/// By its id on a Mac, and by its role or the name of its program on a PC.
fn is_in_a_terminal(on: &Element) -> bool {
    on.role == "terminal" || is_terminal(&on.app) || apps::is_terminal_by_name(&on.app)
}
