use std::slice::from_ref;

use dardo_lines::testing::{element, line_in, listed};

use super::*;

fn of(app: &str, role: &str) -> Element {
    Element {
        app: app.into(),
        ..element(role, "")
    }
}

fn says(text: &str, on: &[Element]) -> Option<Way> {
    let cmd = line_in(text, &listed(on.iter().cloned()));
    let on: Vec<Arc<Element>> = on.iter().cloned().map(Arc::new).collect();
    way(&cmd, &on)
}

/// One of each role alone.
fn each(roles: &[&str]) -> Vec<Vec<Element>> {
    roles.iter().map(|role| vec![element(role, "")]).collect()
}

/// Of each row: all of its lines on all that it names, on a Mac and then on a PC.
#[test]
fn a_line_that_can_be_taken_back_says_how() {
    let safari = || of("com.apple.Safari", "AXWebArea");
    let chrome = || of("com.google.Chrome", "AXTextField");
    let terminal = || of("com.apple.Terminal", "AXTextArea");
    let to_read = Element {
        takes_text: Some(false),
        ..safari()
    };
    // Nothing, and what nobody may press.
    let anything = vec![vec![], vec![element("AXButton", "Send")]];
    let fields = [
        "AXTextField",
        "AXTextArea",
        "AXSearchField",
        "AXComboBox",
        "field",
        "combobox",
    ];
    let places = ["AXLink", "AXTab", "AXRow", "AXCell", "link", "tab", "row", "cell"];
    let switches = [
        "AXCheckBox",
        "AXRadioButton",
        "AXDisclosureTriangle",
        "checkbox",
        "radio",
    ];
    let browsers = vec![vec![safari()], vec![chrome()], vec![safari(), chrome()]];
    let with_tabs = [browsers.clone(), vec![vec![terminal()], vec![terminal(), safari()]]].concat();
    let on_a_pc = vec![vec![of("firefox", "document")], vec![of("msedge", "link")]];
    let two = |one: &str, other: &str| vec![element(one, ""), element(other, "")];
    for (expected, lines, on) in [
        (
            Way::Looks,
            &[
                "say \"It leaves at nine\"",
                "done \"It is open\"",
                "note \"The page is slow\"",
                "report",
                "wait 100",
                "inspect 0 0 50 50",
                "point 5 5 \"here\"",
                "circle 5 5 3",
                "answer \"At nine\"",
                "erase 0 0 50 50",
                "clear",
                "move 5 5",
                "open \"https://example.org/trains\" to read",
            ][..],
            anything.clone(),
        ),
        (Way::GoesTo, &["tab \"Trains\"", "tab 3", "tab last"], anything.clone()),
        (
            Way::GoesTo,
            &["click 5 5", "press #1", "focus #1"],
            [each(&fields), each(&places), vec![two("AXTextField", "AXLink")]].concat(),
        ),
        (
            Way::Turns,
            &["click 5 5", "press #1"],
            [each(&switches), vec![two("AXCheckBox", "AXRadioButton")]].concat(),
        ),
        (
            Way::GoesTo,
            &[
                "press cmd+1",
                "press 5+rightcmd",
                "press cmd+9",
                "press cmd+shift+[",
                "press ]+rightshift+cmd",
            ],
            with_tabs.clone(),
        ),
        (
            Way::GoesTo,
            &["press control+tab", "press rightcontrol+tab", "press shift+control+tab"],
            [with_tabs, on_a_pc].concat(),
        ),
        (Way::GoesTo, &["press cmd+l", "press l+rightcmd"], browsers),
        (
            Way::Opens,
            &[
                "open \"Notes\"",
                "open \"Music folder\"",
                "open \"/Applications\"",
                "open \"~/notes/trains.pdf\"",
                "open \"https://example.org/trains\"",
                "open \"http://example.org\"",
                "open \"mailto:ana@example.org?subject=Trains\"",
                "open \"Bluetooth settings\"",
                "press cmd+n",
                "press cmd+t",
                "press t+rightcmd",
            ],
            anything.clone(),
        ),
        (
            Way::Writes,
            &["type \"Dear Ana\"", "type #1 \"Dear Ana\""],
            [each(&fields), vec![two("AXTextField", "AXTextArea")]].concat(),
        ),
        (
            Way::Plays,
            &[
                "press volumeup",
                "press volumedown+volumedown",
                "press mute",
                "press brightnessup",
                "press playpause",
                "press nexttrack",
                "press shift+option+volumeup",
            ],
            anything.clone(),
        ),
        (
            Way::Scrolls,
            &["scroll 5 5 down", "scroll 5 5 up 2", "scroll 5 5 0 300"],
            anything.clone(),
        ),
        (
            Way::Scrolls,
            &["press pageup", "press pagedown", "press home", "press end"],
            [
                each(&["AXOutline", "AXRow", "AXButton", "row"]),
                vec![vec![to_read], two("AXRow", "AXTable")],
            ]
            .concat(),
        ),
        (
            Way::Copies,
            &["copy 0 0 50 50", "press cmd+c", "press c+rightcmd"],
            anything,
        ),
    ] {
        for line in lines {
            for on in &on {
                assert_eq!(says(line, on), Some(expected), "{line} on {on:?}");
            }
        }
    }
}

#[test]
fn some_lines_are_never_taken_back() {
    let field = || element("AXTextField", "To");
    let page = || of("com.apple.Safari", "AXWebArea");
    for line in [
        "press return",
        "press space",
        "press escape",
        "press delete",
        "press forwarddelete",
        "press up",
        "press down",
        "press left",
        "press right",
        "press tab",
        "press cmd+a",
        "press cmd+w",
        "press cmd+q",
        "press cmd+z",
        "press cmd+x",
        "press cmd+v",
        "press cmd+s",
        "press cmd+0",
        "press cmd+shift+n",
        "press cmd+shift+l",
        "press shift+pagedown",
        "press cmd",
        "press volumeup+a",
        "hold shift",
        "hold mouse",
        "release shift",
        "release all",
        "drag 1 1 5 5",
        "double 5 5",
        "click 5 5 right",
        "click 5 5 middle",
        "click 5 5 x2",
        "click 5 5 x3",
        "cancel",
        "cancel any",
        "choose \"File > New Window\"",
        "task add \"Buy the tickets\"",
        "task done 1",
        // The windows of Dardo itself.
        "open \"Dardo\"",
        "open \"Dardo settings\"",
        "open \"el historial de Dardo\"",
    ] {
        for on in [vec![], vec![field()], vec![page()], vec![element("AXLink", "Trains")]] {
            assert_eq!(says(line, &on), None, "{line} on {on:?}");
        }
    }
    // The grammar refuses such a link before.
    for link in ["file:///etc/hosts", "javascript:alert(1)", "https://ana@example.org"] {
        let open = Command::new(Verb::Open {
            name: link.into(),
            to_read: false,
        });
        assert_eq!(way(&open, &[]), None, "{link}");
    }
}

#[test]
fn what_it_lands_on_can_be_what_nobody_takes_back() {
    // A menu, a list that pops up, a password, a button, and what is no control.
    for on in each(&[
        "AXMenuItem",
        "AXMenuBarItem",
        "AXMenuButton",
        "AXPopUpButton",
        "AXSecureTextField",
        "AXButton",
        "AXSlider",
        "AXStaticText",
        "AXWebArea",
        "AXTable",
        "menuitem",
        "button",
        "slider",
        "document",
        "terminal",
        "",
    ]) {
        for line in ["click 5 5", "press #1", "focus #1", "type \"Ana\"", "type #1 \"Ana\""] {
            assert_eq!(says(line, &on), None, "{line} on {on:?}");
        }
    }
    // What does not take the keys is clicked, and that would turn it.
    for role in SWITCHES {
        assert_eq!(says("focus #1", &[element(role, "")]), None, "{role}");
    }
}

#[test]
fn a_text_goes_where_it_can_be_read_again() {
    let card = Element {
        hidden: serde_json::from_str("\"filled\"").unwrap(),
        ..element("AXTextField", "Card number")
    };
    assert!(card.hidden.is_some());
    let only_shown = Element {
        takes_text: Some(false),
        ..element("field", "Total")
    };
    for on in [
        card,
        only_shown,
        of("com.googlecode.iterm2", "AXTextArea"),
        of("kitty", "field"),
    ] {
        assert_eq!(says("type \"Ana\"", from_ref(&on)), None, "{on:?}");
    }
    // It goes out, or on into another field.
    for line in ["type \"Dear Ana\\n\"", "type \"Dear\\nAna\"", "type \"Ana\\tTheo\""] {
        assert_eq!(says(line, &[element("AXTextArea", "")]), None, "{line}");
    }
}

#[test]
fn a_page_key_moves_the_caret_where_a_text_is() {
    let letter = Element {
        takes_text: Some(true),
        ..element("AXWebArea", "")
    };
    let terminal = of("com.mitchellh.ghostty", "AXGroup");
    for on in [
        letter,
        terminal,
        element("AXTextArea", ""),
        element("AXSecureTextField", ""),
        element("terminal", ""),
    ] {
        for line in ["press pagedown", "press home"] {
            assert_eq!(says(line, from_ref(&on)), None, "{line} on {on:?}");
            let two = [element("AXRow", ""), on.clone()];
            assert_eq!(says(line, &two), None, "{line}, and nobody knows on which");
        }
    }
}

#[test]
fn keys_for_tabs_need_an_app_that_has_some() {
    let page = |app: &str| vec![of(app, "AXWebArea")];
    for on in [
        page("com.apple.Notes"),
        page(""),
        // A page that Chrome made an app of.
        page("com.google.Chrome.app.abcdefgh"),
        [page("com.apple.Safari"), page("com.apple.Notes")].concat(),
    ] {
        for line in ["press cmd+1", "press cmd+shift+]", "press control+tab", "press cmd+l"] {
            assert_eq!(says(line, &on), None, "{line} on {on:?}");
        }
    }
    for terminal in ["com.apple.Terminal", "com.googlecode.iterm2"] {
        assert_eq!(says("press cmd+l", &page(terminal)), None, "it clears what is written");
    }
    // There cmd is a key of the system: with L it locks the computer.
    for line in ["press cmd+1", "press cmd+l"] {
        assert_eq!(says(line, &[of("firefox", "document")]), None, "{line} on a PC");
    }
}

#[test]
fn who_does_not_know_what_a_line_lands_on_promises_nothing() {
    for line in [
        "click 5 5",
        "type \"Ana\"",
        "press cmd+1",
        "press cmd+l",
        "press control+tab",
        "press pagedown",
    ] {
        assert_eq!(says(line, &[]), None, "{line}");
    }
    for (line, on) in [
        ("click 5 5", element("AXTextField", "")),
        ("click 5 5", element("AXCheckBox", "")),
        ("focus #1", element("AXTextField", "")),
        ("type \"Ana\"", element("field", "")),
        ("press cmd+1", of("com.apple.Safari", "AXWebArea")),
        ("press pagedown", element("AXRow", "")),
    ] {
        assert!(says(line, from_ref(&on)).is_some(), "{line} on {on:?}");
        let off = Element {
            is_disabled: true,
            ..on
        };
        assert_eq!(says(line, from_ref(&off)), None, "{line} on {off:?}");
    }
    for (line, one, other) in [
        ("click 5 5", "AXTextField", "AXButton"),
        ("click 5 5", "AXTextField", "AXCheckBox"),
        ("click 5 5", "row", "checkbox"),
        ("focus #1", "AXTextField", "AXCheckBox"),
        ("type \"Ana\"", "AXTextField", "AXLink"),
        ("type \"Ana\"", "field", "AXSecureTextField"),
    ] {
        let (one, other) = (element(one, ""), element(other, ""));
        for on in [[one.clone(), other.clone()], [other, one]] {
            assert_eq!(says(line, &on), None, "{line} on {on:?}");
        }
    }
}
