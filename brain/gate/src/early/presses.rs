//! What is pressed while they still talk: a field to write in, which gets the caret, and a file or a note, which is only
//! chosen. It is a list of what may: every button, link, tab, box, menu and switch waits, whatever it is called, for a
//! name is all that anybody knows of what it does.

use std::sync::Arc;

use dardo_lines::Element;
use dardo_text::text::lower;

use crate::fields::{hides, is_terminal, is_text_input, takes_requests};

/// Where a press on one of [`ROWS`] chooses a file or shows a note, and does no more. In a list of mails or of chats it
/// opens one, and the other side can see that it was read.
const ONLY_CHOOSES: [&str; 2] = ["com.apple.finder", "com.apple.notes"];
const ROWS: [&str; 5] = ["AXRow", "AXCell", "AXStaticText", "AXImage", "AXTextField"];

/// All of them are fields to write in: the caret goes there, and nothing else happens.
pub(super) fn puts_the_caret(on: &[Arc<Element>]) -> bool {
    // A password is theirs to write, and in a terminal the program in it gets the click.
    let is_one = |on: &Arc<Element>| takes_the_caret(on) && !hides(on) && !is_terminal(on);
    !on.is_empty() && on.iter().all(is_one)
}

/// It is a field, and its app says nothing against that. The one of Siri takes requests as well.
pub(super) fn takes_the_caret(field: &Element) -> bool {
    is_text_input(field) && field.takes_text != Some(false) && !field.is_disabled && !takes_requests(field)
}

/// All of them are files in the Finder or notes in Notes. In a dialog a file that is pressed gives its name to another one.
pub(super) fn chooses(on: &[Arc<Element>]) -> bool {
    let is_one = |on: &Arc<Element>| {
        let is_there = on.app().is_some_and(|app| ONLY_CHOOSES.contains(&lower(app).as_str()));
        let is_free = !on.is_disabled && on.dialog.is_empty() && on.layer.is_empty();
        is_there && is_free && ROWS.contains(&on.role.as_str())
    };
    !on.is_empty() && on.iter().all(is_one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::element;

    fn of(app: &str, role: &str, title: &str) -> Element {
        Element {
            app: app.into(),
            ..element(role, title)
        }
    }

    fn all(on: &[&Element]) -> Vec<Arc<Element>> {
        on.iter().map(|on| Arc::new((*on).clone())).collect()
    }

    #[test]
    fn a_field_to_write_in_gets_the_caret() {
        const SAFARI: &str = "com.apple.Safari";
        let from = || of(SAFARI, "AXTextField", "From");
        for field in [
            from(),
            of(SAFARI, "AXTextArea", ""),
            of(SAFARI, "AXSearchField", "Search"),
            of(SAFARI, "AXComboBox", "To"),
            // Nobody has to know its app for that, nor what is written there.
            of("", "AXTextArea", "Write a message"),
            Element {
                value: "Bern".into(),
                ..from()
            },
            Element {
                takes_text: Some(true),
                ..of("com.apple.mail", "AXWebArea", "message body")
            },
        ] {
            assert!(puts_the_caret(&all(&[&field])), "{field:?}");
            assert!(puts_the_caret(&all(&[&field, &from()])), "{field:?}");
        }
        for other in [
            of(SAFARI, "AXButton", "From"),
            of(SAFARI, "AXWebArea", "Timetable"),
            of(SAFARI, "AXSecureTextField", "Password"),
            // Its page shows what is in it.
            of(SAFARI, "AXTextField", "Password"),
            of(SAFARI, "AXTextField", "Card number"),
            of("com.apple.Terminal", "AXTextArea", ""),
            of(SAFARI, "AXTextArea", "Terminal"),
            of("com.apple.campo", "AXTextField", "Search"),
            Element {
                takes_text: Some(false),
                ..from()
            },
            Element {
                is_disabled: true,
                ..from()
            },
        ] {
            assert!(!puts_the_caret(&all(&[&other])), "{other:?}");
            assert!(!puts_the_caret(&all(&[&from(), &other])), "{other:?}");
        }
        assert!(!puts_the_caret(&[]));
    }

    #[test]
    fn a_file_and_a_note_are_only_chosen() {
        const FINDER: &str = "com.apple.finder";
        let file = || of(FINDER, "AXRow", "Bread.pdf");
        for role in ROWS {
            for app in [FINDER, "com.apple.Notes"] {
                assert!(chooses(&all(&[&of(app, role, "Trains")])), "{role} in {app}");
            }
        }
        // Its name is only shown.
        let name = Element {
            takes_text: Some(false),
            ..of(FINDER, "AXTextField", "Bread.pdf")
        };
        assert!(chooses(&all(&[&name, &file()])));
        for other in [
            of("com.apple.mail", "AXRow", "Bruno, Lunch"),
            of("net.whatsapp.WhatsApp", "AXRow", "Bruno"),
            of("", "AXRow", "Bread.pdf"),
            of(FINDER, "AXButton", "Eject"),
            of(FINDER, "AXMenuItem", "New Folder"),
            of(FINDER, "AXDisclosureTriangle", ""),
            of("com.apple.Notes", "AXCheckBox", "Milk"),
            Element {
                dialog: "Save as".into(),
                ..file()
            },
            Element {
                layer: "sheet".into(),
                ..file()
            },
            Element {
                is_disabled: true,
                ..file()
            },
        ] {
            assert!(!chooses(&all(&[&other])), "{other:?}");
            assert!(!chooses(&all(&[&file(), &other])), "{other:?}");
        }
        assert!(!chooses(&[]));
    }
}
