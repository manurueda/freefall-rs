//! What may begin while the user still talks: only what the gate lets go without
//! a question, what can be taken back, and what the rules here know to be
//! harmless. They are a list of what may, with a file for each kind of line.
//! Whatever nobody knows waits until they have finished.

use std::sync::Arc;

use dardo_lines::keys::{closes, unside};
use dardo_lines::links::is_link;
use dardo_lines::paths::is_path;
use dardo_lines::{Button, Command, Deed, Element, Reach, Verb};

use crate::effect::{Effect, Effects};
use crate::fields::sends_with_return;
use crate::keys::Held;
use crate::words::effects;

pub mod address;
mod keys;
mod opens;
mod presses;
mod said;
mod warm;
mod writes;

pub use dardo_undo::Way;
pub use said::of_words;
pub use warm::warm;
pub use writes::may_grow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Early {
    /// It may, and is taken back like this.
    Yes(Way),
    Waits(Why),
}

/// Why something waits until they have finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Why {
    Sends,
    Pays,
    Deletes,
    Calls,
    Publishes,
    SignsIn,
    Overwrites,
    Closes,
    Changes,
    Unknown,
}

impl Why {
    pub const ALL: &[Why] = &[
        Why::Sends,
        Why::Pays,
        Why::Deletes,
        Why::Calls,
        Why::Publishes,
        Why::SignsIn,
        Why::Overwrites,
        Why::Closes,
        Why::Changes,
        Why::Unknown,
    ];

    /// For whoever counts them, and behind the reason of a line that waits.
    pub const fn as_str(self) -> &'static str {
        match self {
            Why::Sends => "sends",
            Why::Pays => "pays",
            Why::Deletes => "deletes",
            Why::Calls => "calls",
            Why::Publishes => "publishes",
            Why::SignsIn => "signs_in",
            Why::Overwrites => "overwrites",
            Why::Closes => "closes",
            Why::Changes => "changes",
            Why::Unknown => "unknown",
        }
    }

    pub fn of(code: &str) -> Option<Why> {
        Why::ALL.iter().copied().find(|why| why.as_str() == code)
    }
}

/// What a line meets at the moment when it would go out. What nobody knows is
/// left out, and then it waits.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    /// What it lands on: what it names, what is under the pointer, what has the
    /// keys. All of them have to agree.
    pub on: &'a [Arc<Element>],
    /// The one in front, by its name.
    pub app: Option<&'a str>,
    /// The keys and buttons that are down.
    pub held: &'a Held,
    /// What went out for the same order before this one, and before its end.
    pub before: &'a [Ran],
}

/// A line that ran before they had finished.
#[derive(Debug, Clone)]
pub struct Ran {
    pub cmd: Command,
    pub on: Vec<Arc<Element>>,
}

/// Whether a text may be seen growing in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grows {
    Here,
    /// Half of it could do harm there. Why, in a few words.
    OutOfSight(&'static str),
}

/// A wheel turns these, and not the page that they are on: a number, a color, what is chosen in a list. The last ones are
/// those of a PC.
#[rustfmt::skip]
const TURNED_BY_A_WHEEL: &[&str] = &[
    "AXSlider", "AXIncrementor", "AXStepper", "AXPopUpButton", "AXComboBox", "AXDateField", "AXTimeField",
    "AXValueIndicator", "AXLevelIndicator", "AXColorWell", "AXMenu", "AXMenuItem", "slider", "spinner", "combobox",
];

/// Whether this line may go out now. This one counts.
pub fn of_line(cmd: &Command, seen: &Seen) -> Early {
    if seen.on.iter().any(|on| on.is_own()) {
        return Early::Waits(Why::Changes);
    }
    // Each verb has its name here, so that whoever adds one has to say whether it may.
    let way = match &cmd.verb {
        // Nothing happens to the computer, whatever is held.
        Verb::Say(_) | Verb::Done(_) | Verb::Note(_) | Verb::Task(_) => return Early::Yes(Way::Looks),
        Verb::Wait(_) | Verb::Inspect(_) => return Early::Yes(Way::Looks),
        Verb::Point(..) | Verb::Draw(_) | Verb::Erase(_) | Verb::Clear => return Early::Yes(Way::Looks),
        Verb::Move(_) => Some(Way::Looks),
        Verb::Tab(_) => Some(Way::GoesTo),
        Verb::Open { name, to_read } => opens::way(name, *to_read),
        Verb::Press(pressed) => keys::way(pressed, seen),
        Verb::Scroll { by, .. } => scrolls(by, seen.on).then_some(Way::Scrolls),
        Verb::Type(text) | Verb::Use(_, Deed::Type(text)) => writes::way(text, seen),
        Verb::Use(_, Deed::Focus) => presses::puts_the_caret(seen.on).then_some(Way::GoesTo),
        Verb::Use(_, Deed::Press)
        | Verb::Click {
            button: Button::Left,
            times: 1,
            ..
        } => (presses::puts_the_caret(seen.on) || presses::chooses(seen.on)).then_some(Way::GoesTo),
        Verb::Click { .. } | Verb::Double(_) | Verb::Drag { .. } | Verb::Hold(_) | Verb::Release(_) => None,
        Verb::Choose(_) | Verb::Cancel { .. } | Verb::Copy(_) | Verb::Report => None,
    };
    match way {
        // It makes a shortcut of a letter, and another click of a click.
        _ if !seen.held.is_empty() => Early::Waits(Why::Unknown),
        Some(way) => Early::Yes(way),
        None => Early::Waits(why(cmd, seen.on)),
    }
}

/// Whether this text may appear now in a field, while they still dictate it. Whoever types it has read the field itself,
/// right before: nothing stands there but what it wrote. So here only the kind of field counts, and the text.
pub fn of_growing(cmd: &Command, seen: &Seen) -> Early {
    match &cmd.verb {
        Verb::Type(text) | Verb::Use(_, Deed::Type(text)) if writes::grows(text, seen) => Early::Yes(Way::Writes),
        _ => Early::Waits(why(cmd, seen.on)),
    }
}

/// It goes up or down, over something that is there and that no wheel turns.
fn scrolls(by: &Reach, on: &[Arc<Element>]) -> bool {
    let is_upright = match by {
        // Sideways it archives a mail in a list of them.
        Reach::Pixels(right, _) => *right == 0,
        Reach::Pages(_) | Reach::Top | Reach::Bottom => true,
        Reach::NextSection | Reach::PreviousSection | Reach::Words(_) => true,
    };
    let is_turned = |on: &Arc<Element>| TURNED_BY_A_WHEEL.contains(&on.role.as_str());
    is_upright && !on.is_empty() && !on.iter().any(is_turned)
}

/// Why it waits, for the list and for the user. Nothing depends on it, so what its keys and its names say is enough.
fn why(cmd: &Command, on: &[Arc<Element>]) -> Why {
    let is_down = |wanted: &str| cmd.keys().iter().any(|key| unside(key) == wanted);
    match &cmd.verb {
        Verb::Cancel { .. } => Why::Closes,
        // What they had copied is gone.
        Verb::Copy(_) => Why::Overwrites,
        Verb::Type(_) | Verb::Use(_, Deed::Type(_)) => match on.iter().any(|on| sends_with_return(on)) {
            // The other side sees that somebody is typing.
            true => Why::Sends,
            false => Why::Unknown,
        },
        _ if is_down("return") => Why::Sends,
        _ if is_down("delete") || is_down("forwarddelete") => Why::Deletes,
        _ if is_down("escape") || closes(cmd.keys()).is_some() => Why::Closes,
        _ if is_down("cmd") && is_down("s") => Why::Overwrites,
        _ => by_its_names(cmd, on),
    }
}

/// What the names say of what it lands on, and the one of the command or the app that it names itself.
fn by_its_names(cmd: &Command, on: &[Arc<Element>]) -> Why {
    const GRAVEST_FIRST: [(Effect, Why); 5] = [
        (Effect::Pays, Why::Pays),
        (Effect::Sends, Why::Sends),
        (Effect::Deletes, Why::Deletes),
        (Effect::SignsIn, Why::SignsIn),
        (Effect::Closes, Why::Closes),
    ];
    let own = match &cmd.verb {
        Verb::Choose(way) => Some(way.as_str()),
        // An address and a path say where something lies, and not what it does.
        Verb::Open { name, .. } if !is_link(name) && !is_path(name) => Some(name.as_str()),
        _ => None,
    };
    let names = on.iter().flat_map(|on| on.names()).chain(own);
    let does: Effects = names.flat_map(effects).collect();
    match GRAVEST_FIRST.iter().find(|(effect, _)| does.contains(effect)) {
        Some((_, why)) => *why,
        None if does.is_empty() => Why::Unknown,
        None => Why::Changes,
    }
}

#[cfg(test)]
mod tests {
    use dardo_lines::itself;

    use super::*;
    use crate::testing::{element, line_on, seen};

    const SAFARI: &str = "com.apple.Safari";

    fn of(app: &str, role: &str, title: &str) -> Element {
        Element {
            app: app.into(),
            ..element(role, title)
        }
    }

    /// What comes of a line on this, which it calls `#1`, while these are held.
    fn holding(held: &[&str], text: &str, on: &Element) -> Early {
        let held: Held = held.iter().collect();
        of_line(&line_on(text, on), &seen(&[Arc::new(on.clone())], &held))
    }

    fn early(text: &str, on: &Element) -> Early {
        holding(&[], text, on)
    }

    #[test]
    fn a_reason_is_known_by_its_code() {
        for why in Why::ALL {
            assert_eq!(Why::of(why.as_str()), Some(*why));
        }
        assert_eq!(Why::of("sends: a letter"), None);
    }

    #[test]
    fn a_line_begins_by_the_rule_for_its_verb() {
        let page = || of(SAFARI, "AXWebArea", "Timetable");
        let field = || of(SAFARI, "AXTextField", "From");
        let note = || of("com.apple.Notes", "AXTextArea", "Note");
        let file = || of("com.apple.finder", "AXRow", "Bread.pdf");
        for (text, on, way) in [
            ("move 5 5", page(), Some(Way::Looks)),
            ("open \"Notes\"", page(), Some(Way::Opens)),
            ("open \"~/tidy.command\"", page(), None),
            ("tab \"Timetable\"", page(), Some(Way::GoesTo)),
            ("tab 3", page(), Some(Way::GoesTo)),
            ("tab last", page(), Some(Way::GoesTo)),
            ("press playpause", page(), Some(Way::Plays)),
            ("press cmd+2", page(), Some(Way::GoesTo)),
            ("press cmd+2", note(), None),
            ("press #1", field(), Some(Way::GoesTo)),
            ("focus #1", field(), Some(Way::GoesTo)),
            ("click 5 5", field(), Some(Way::GoesTo)),
            ("press #1", file(), Some(Way::GoesTo)),
            ("click 5 5", file(), Some(Way::GoesTo)),
            ("focus #1", file(), None),
            ("press #1", page(), None),
            ("type \"Milk\"", note(), Some(Way::Writes)),
            ("type #1 \"Milk\"", note(), Some(Way::Writes)),
            ("type \"Milk\"", field(), None),
            // Any other click.
            ("click 5 5 right", field(), None),
            ("click 5 5 middle", field(), None),
            ("click 5 5 x2", field(), None),
            ("double 5 5", field(), None),
        ] {
            let early = early(text, &on);
            match way {
                Some(way) => assert_eq!(early, Early::Yes(way), "{text} on {on:?}"),
                None => assert!(matches!(early, Early::Waits(_)), "{text} on {on:?}"),
            }
        }
    }

    #[test]
    fn a_page_scrolls_up_and_down_and_nothing_else_turns() {
        let page = of(SAFARI, "AXWebArea", "Timetable");
        for far in [
            "down",
            "up 3",
            "top",
            "bottom",
            "next section",
            "previous section",
            "to \"Arrivals\"",
            "0 400",
        ] {
            let text = format!("scroll 5 5 {far}");
            assert_eq!(early(&text, &page), Early::Yes(Way::Scrolls), "{text}");
            for role in TURNED_BY_A_WHEEL {
                let turned = of(SAFARI, role, "Platform");
                assert_eq!(early(&text, &turned), Early::Waits(Why::Unknown), "{text} on {role}");
            }
        }
        for far in ["400 0", "-400 200"] {
            let text = format!("scroll 5 5 {far}");
            assert_eq!(early(&text, &page), Early::Waits(Why::Unknown), "{text}");
        }
        // One of two is turned, or nobody knows what is there.
        let down = line_on("scroll 5 5 down", &page);
        let both = [page, of(SAFARI, "AXSlider", "Volume")].map(Arc::new);
        let held = Held::default();
        assert_eq!(of_line(&down, &seen(&both, &held)), Early::Waits(Why::Unknown));
        assert_eq!(of_line(&down, &seen(&[], &held)), Early::Waits(Why::Unknown));
    }

    #[test]
    fn while_something_is_held_only_what_looks_begins() {
        let field = of(SAFARI, "AXTextField", "From");
        for held in ["cmd", "shift", "a", "mouse"] {
            for text in ["say \"One moment\"", "point 5 5 \"here\"", "circle 5 5 3", "wait 100"] {
                assert_eq!(holding(&[held], text, &field), Early::Yes(Way::Looks), "{held} {text}");
            }
            for text in [
                "move 5 5",
                "open \"Notes\"",
                "tab 3",
                "press playpause",
                "click 5 5",
                "scroll 5 5 down",
                "press return",
            ] {
                let waits = Early::Waits(Why::Unknown);
                assert_eq!(holding(&[held], text, &field), waits, "{held} {text}");
            }
        }
    }

    #[test]
    fn nothing_begins_in_a_window_of_dardo() {
        let own = of(itself::BUNDLE, "AXTextField", "Search");
        let theirs = of(SAFARI, "AXTextField", "From");
        let held = Held::default();
        for text in [
            "click 5 5",
            "scroll 5 5 down",
            "press playpause",
            "tab 3",
            "say \"Hello\"",
        ] {
            assert_eq!(early(text, &own), Early::Waits(Why::Changes), "{text}");
            let both = [theirs.clone(), own.clone()].map(Arc::new);
            let early = of_line(&line_on(text, &theirs), &seen(&both, &held));
            assert_eq!(early, Early::Waits(Why::Changes), "{text}");
        }
    }

    #[test]
    fn a_line_that_waits_says_why() {
        let button = |title: &str| of(SAFARI, "AXButton", title);
        let nothing = || of(SAFARI, "AXGroup", "");
        for (text, on, why) in [
            ("cancel", nothing(), Why::Closes),
            ("cancel any", button("Send"), Why::Closes),
            ("copy 0 0 50 50", button("Send"), Why::Overwrites),
            ("press return", nothing(), Why::Sends),
            ("press cmd+return", nothing(), Why::Sends),
            ("press cmd+delete", nothing(), Why::Deletes),
            ("press shift+forwarddelete", nothing(), Why::Deletes),
            ("press escape", button("Send"), Why::Closes),
            ("press cmd+w", nothing(), Why::Closes),
            ("press rightcmd+q", nothing(), Why::Closes),
            ("press cmd+s", nothing(), Why::Overwrites),
            ("press cmd+k", nothing(), Why::Unknown),
            // It says what a button does, and Space presses it.
            ("press space", button("Send"), Why::Sends),
            ("press #1", button("Pay now"), Why::Pays),
            ("press #1", button("Submit payment"), Why::Pays),
            ("press #1", button("Send & delete"), Why::Sends),
            ("click 5 5", button("Delete the old login"), Why::Deletes),
            ("click 5 5", button("Sign in"), Why::SignsIn),
            ("double 5 5", button("Unsubscribe"), Why::Changes),
            ("press #1", button("Night trains"), Why::Unknown),
            ("choose \"File > Delete Note\"", nothing(), Why::Deletes),
            ("choose \"File > Save\"", nothing(), Why::Unknown),
            ("open \"Send to Ana\"", nothing(), Why::Sends),
            ("open \"Siri\"", nothing(), Why::Unknown),
            ("open \"~/to send/tidy.command\"", nothing(), Why::Unknown),
            ("open \"https://example.org/unsubscribe\"", nothing(), Why::Unknown),
            (
                "type \"Late\"",
                of("net.whatsapp.WhatsApp", "AXTextArea", "Write a message"),
                Why::Sends,
            ),
            ("type \"ls\"", of("com.apple.Terminal", "AXTextArea", ""), Why::Sends),
            ("type \"Ana\"", of(SAFARI, "AXTextField", "Name"), Why::Unknown),
            ("report", nothing(), Why::Unknown),
        ] {
            assert_eq!(early(text, &on), Early::Waits(why), "{text} on {on:?}");
        }
    }

    /// Each verb, where nobody knows anything, and on something of which only its role is known: one that no caret goes to,
    /// and that a wheel turns.
    #[test]
    fn where_nothing_is_known_only_what_looks_goes_or_plays_begins() {
        #[rustfmt::skip]
        const BEGIN: &[&str] = &[
            "say \"Hello\"", "done \"Hello\"", "note \"Hello\"", "task add \"Hello\"", "task activate 1", "task done 1",
            "wait 100", "inspect 0 0 50 50", "point 5 5 \"here\"", "point #1", "box #1 \"here\"", "erase @a", "clear",
            "move 5 5", "open \"Notes\"", "tab \"Notes\"", "tab 3", "tab last", "press volumeup",
        ];
        #[rustfmt::skip]
        const WAIT: &[&str] = &[
            "click 5 5", "click 5 5 right", "click 5 5 x3", "double 5 5", "drag 5 5 50 50", "scroll 5 5 down",
            "type \"Hello\"", "press a", "press cmd+1", "press pagedown", "press return", "hold cmd", "hold mouse",
            "release cmd", "release mouse", "release all", "press #1", "focus #1", "type #1 \"Hello\"",
            "open \"~/tidy.command\"", "choose \"File > Save\"", "cancel", "cancel any", "copy 0 0 50 50", "report",
        ];
        let held = Held::default();
        for role in ["AXPopUpButton", "AXMenuItem", "AXSlider"] {
            let it = element(role, "");
            let there = [Arc::new(it.clone())];
            for (texts, begins) in [(BEGIN, true), (WAIT, false)] {
                for text in texts {
                    for on in [&there[..], &[]] {
                        let early = of_line(&line_on(text, &it), &seen(on, &held));
                        assert_eq!(matches!(early, Early::Yes(_)), begins, "{text} on {on:?}: {early:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_cannot_be_taken_back_never_begins() {
        #[rustfmt::skip]
        const ROLES: [&str; 28] = [
            "AXButton", "AXCell", "AXCheckBox", "AXComboBox", "AXDisclosureTriangle", "AXGroup", "AXImage", "AXLink",
            "AXMenu", "AXMenuItem", "AXOutline", "AXPopUpButton", "AXRadioButton", "AXRow", "AXScrollArea",
            "AXSearchField", "AXSecureTextField", "AXSlider", "AXStaticText", "AXTable", "AXTextArea", "AXTextField",
            "AXUnknown", "AXWebArea", "AXWindow", "button", "document", "field",
        ];
        #[rustfmt::skip]
        const NAMES: [&str; 7] = [
            "", "Notes", "Send", "Search", "Address and search bar", "Message body", "Subject",
        ];
        #[rustfmt::skip]
        const APPS: [&str; 7] = [
            "", SAFARI, "com.apple.Terminal", "com.apple.finder", "com.apple.mail", "com.apple.Notes",
            "net.whatsapp.WhatsApp",
        ];
        #[rustfmt::skip]
        const LINES: [&str; 11] = [
            "press return", "press space", "press escape", "hold cmd", "release all", "drag 5 5 50 50", "double 5 5",
            "cancel", "cancel any", "copy 0 0 50 50", "choose \"File > New\"",
        ];
        let with_cmd = ["q", "w", "s", "z", "x", "v", "c", "a", "r", "return", "delete"];
        let with_cmd = with_cmd.map(|key| format!("press cmd+{key}"));
        let texts = LINES.into_iter().chain(with_cmd.iter().map(String::as_str));
        let lines: Vec<Command> = texts.map(|text| line_on(text, &Element::default())).collect();
        let held = Held::default();
        for (role, name) in ROLES.iter().flat_map(|role| NAMES.map(|name| (role, name))) {
            for app in APPS {
                // As one says it that is there to write in.
                for takes_text in [None, Some(true)] {
                    let on = Arc::new(Element {
                        takes_text,
                        ..of(app, role, name)
                    });
                    for line in &lines {
                        let early = of_line(line, &seen(std::slice::from_ref(&on), &held));
                        assert!(matches!(early, Early::Waits(_)), "{line} on {on:?}: {early:?}");
                    }
                }
            }
        }
    }
}
