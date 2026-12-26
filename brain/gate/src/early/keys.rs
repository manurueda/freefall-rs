//! What a key does where the keys are. That is known of a few keys in a few apps, and this is the list of them: every
//! other key waits, and so does each of these in another app.

use std::sync::Arc;

use dardo_lines::Element;
use dardo_lines::apps::{is_browser, is_terminal, is_terminal_by_name};
use dardo_lines::keys::{Key, is_media, unside};
use dardo_text::text::{lower, strip};

use super::{Seen, Way};

/// By their whole ids, in small letters. That of a page which somebody has installed begins like that of its browser
/// ("com.google.chrome.app.…"), and such a page has keys of its own.
#[rustfmt::skip]
const BROWSERS: &[&str] = &[
    "com.apple.safari", "com.apple.safaritechnologypreview", "com.google.chrome", "com.google.chrome.beta",
    "com.google.chrome.canary", "org.chromium.chromium", "org.mozilla.firefox", "org.mozilla.firefoxdeveloperedition",
    "com.microsoft.edgemac", "com.brave.browser", "company.thebrowser.browser", "company.thebrowser.dia",
    "com.operasoftware.opera", "com.vivaldi.vivaldi", "com.duckduckgo.macos.browser", "com.kagi.kagimacos",
    "app.zen-browser.zen", "ai.perplexity.comet",
];

/// Terminals without keys for tabs, by their ids and by their names. Alacritty has no tabs, and the program in it gets
/// such a key.
const WITHOUT_TABS: [&str; 4] = ["org.alacritty", "alacritty", "co.zeit.hyper", "hyper"];

const FINDER: &str = "com.apple.finder";

/// Where Cmd+N opens a window, a note, a mail or a message with nothing in it. In a calendar and in an address book it
/// makes an entry, and others see that at once.
#[rustfmt::skip]
const OPENS_AN_EMPTY_ONE: &[&str] = &[
    FINDER, "com.apple.mail", "com.apple.notes", "com.apple.textedit", "com.apple.iwork.pages", "com.microsoft.word",
    "com.apple.mobilesms", "com.microsoft.outlook", "com.tinyspeck.slackmacgap",
];

/// Where Page Down shows the next slide, to everybody who watches.
const SHOWS_SLIDES: &[&str] = &["com.apple.iwork.keynote", "com.microsoft.powerpoint"];

/// Who gets the keys.
#[derive(PartialEq)]
enum App {
    Browser,
    Terminal {
        has_tabs: bool,
    },
    /// By its id, in small letters.
    Other(String),
}

impl App {
    /// `None`: nobody knows, or it can be one of two.
    fn of(seen: &Seen) -> Option<App> {
        let Some(first) = seen.on.first() else {
            return App::by_name(seen.app?);
        };
        let is_one = seen.on.iter().all(|on| on.app() == first.app());
        let id = lower(first.app().filter(|_| is_one)?);
        Some(match () {
            () if BROWSERS.contains(&id.as_str()) => App::Browser,
            () if is_terminal(&id) => App::terminal(&id),
            () => App::Other(id),
        })
    }

    /// Of the one in front, when nobody knows what in it has the keys. These two hear theirs before anything in them does.
    fn by_name(name: &str) -> Option<App> {
        match () {
            () if is_browser(name) => Some(App::Browser),
            () if is_terminal_by_name(name) => Some(App::terminal(&lower(strip(name)))),
            () => None,
        }
    }

    /// `called`: its id or its name, in small letters.
    fn terminal(called: &str) -> App {
        App::Terminal {
            has_tabs: !WITHOUT_TABS.contains(&called),
        }
    }

    fn has_tabs(&self) -> bool {
        matches!(self, App::Browser | App::Terminal { has_tabs: true })
    }

    fn is_one_of(&self, ids: &[&str]) -> bool {
        matches!(self, App::Other(id) if ids.contains(&id.as_str()))
    }
}

/// `None`: it waits. Many keys are not here for a reason: Return sends, Space presses what has the keys, Escape throws a
/// draft away, an arrow turns up a number, Cmd+K clears a terminal, and Cmd+L does so in Apple's and makes a copy among
/// files.
pub(super) fn way(pressed: &[Key], seen: &Seen) -> Option<Way> {
    // It goes to the computer, whatever has the keys. "volumeup+volumeup" is two steps.
    if let [key, more @ ..] = pressed
        && is_media(key)
        && more.iter().all(|other| other == key)
    {
        return Some(Way::Plays);
    }
    // A question and a menu take the keys for themselves.
    let takes_them = |on: &Arc<Element>| {
        !on.dialog.is_empty() || !on.layer.is_empty() || matches!(on.role.as_str(), "AXMenu" | "AXMenuItem")
    };
    if seen.on.iter().any(takes_them) {
        return None;
    }
    let app = App::of(seen)?;
    let is_a_page = |on: &Arc<Element>| matches!(on.role.as_str(), "AXWebArea" | "AXScrollArea");
    let moves_a_page = || {
        let is_there = !seen.on.is_empty() && seen.on.iter().all(is_a_page);
        is_there && !matches!(app, App::Terminal { .. }) && !app.is_one_of(SHOWS_SLIDES)
    };
    let mut down: Vec<&str> = pressed.iter().map(|key| unside(key)).collect();
    down.sort_unstable();
    match down[..] {
        ["1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9", "cmd"] if app.has_tabs() => Some(Way::GoesTo),
        ["control", "tab"] | ["control", "shift", "tab"] if app.has_tabs() => Some(Way::GoesTo),
        ["[" | "]", "cmd", "shift"] if app.has_tabs() => Some(Way::GoesTo),
        ["cmd", "l"] if app == App::Browser => Some(Way::GoesTo),
        ["cmd", "t"] if app.has_tabs() || app.is_one_of(&[FINDER]) => Some(Way::Opens),
        ["cmd", "n"] if app.is_one_of(OPENS_AN_EMPTY_ONE) || !matches!(app, App::Other(_)) => Some(Way::Opens),
        ["pagedown"] | ["pageup"] if moves_a_page() => Some(Way::Scrolls),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use dardo_lines::keys::combo;

    use super::*;
    use crate::keys::Held;
    use crate::testing::{element, seen};

    const CHROME: &str = "com.google.Chrome";
    const TERMINAL: &str = "com.apple.Terminal";
    /// Of a page that was installed as an app.
    const INSTALLED: &str = "com.google.Chrome.app.board";
    /// Every row of the table but the one for sound and music, in a browser.
    const KNOWN: [&str; 9] = [
        "cmd+1",
        "control+tab",
        "control+shift+tab",
        "cmd+shift+[",
        "cmd+shift+]",
        "cmd+l",
        "cmd+t",
        "cmd+n",
        "pagedown",
    ];

    fn page(app: &str) -> Element {
        Element {
            app: app.into(),
            ..element("AXWebArea", "Timetable")
        }
    }

    /// What the keys do when all of these may have them.
    fn on(keys: &str, on: &[Element]) -> Option<Way> {
        let on: Vec<Arc<Element>> = on.iter().cloned().map(Arc::new).collect();
        way(&combo(keys, false).unwrap(), &seen(&on, &Held::default()))
    }

    /// What they do when nobody knows what has them.
    fn in_front(keys: &str, app: Option<&str>) -> Option<Way> {
        let held = Held::default();
        way(
            &combo(keys, false).unwrap(),
            &Seen {
                app,
                ..seen(&[], &held)
            },
        )
    }

    #[test]
    fn a_key_for_the_sound_or_the_music_works_everywhere() {
        let question = Element {
            dialog: "Delete the note?".into(),
            ..page("com.apple.Notes")
        };
        for keys in [
            "volumeup",
            "volumedown",
            "mute",
            "brightnessup",
            "brightnessdown",
            "playpause",
            "nexttrack",
            "previoustrack",
            "volumeup+volumeup",
        ] {
            assert_eq!(on(keys, std::slice::from_ref(&question)), Some(Way::Plays), "{keys}");
            assert_eq!(in_front(keys, None), Some(Way::Plays), "{keys}");
        }
        for keys in [
            "cmd+volumeup",
            "shift+option+volumeup",
            "playpause+nexttrack",
            "volumeup+a",
        ] {
            assert_eq!(on(keys, &[page(CHROME)]), None, "{keys}");
        }
    }

    #[test]
    fn a_key_is_known_in_the_apps_of_its_row_and_in_no_other() {
        let tabs = [
            "cmd+1",
            "9+cmd",
            "rightcmd+5",
            "control+tab",
            "rightcontrol+shift+tab",
            "cmd+shift+[",
            "shift+rightcmd+]",
        ];
        let empty = [
            CHROME,
            TERMINAL,
            "org.alacritty",
            "co.zeit.hyper",
            "com.apple.finder",
            "com.apple.mail",
            "com.apple.Notes",
            "com.apple.TextEdit",
            "com.apple.iWork.Pages",
            "com.microsoft.Word",
            "com.apple.MobileSMS",
            "com.microsoft.Outlook",
            "com.tinyspeck.slackmacgap",
        ];
        type Row<'a> = (&'a [&'a str], Way, &'a [&'a str], &'a [&'a str]);
        let rows: [Row; 4] = [
            (
                &tabs,
                Way::GoesTo,
                &[CHROME, "com.apple.Safari", TERMINAL, "com.mitchellh.ghostty"],
                &["org.alacritty", "co.zeit.hyper", "com.apple.finder", INSTALLED, ""],
            ),
            (
                &["cmd+l", "l+rightcmd"],
                Way::GoesTo,
                &[CHROME, "org.mozilla.firefox"],
                &[TERMINAL, "com.apple.finder", "com.apple.Music", INSTALLED, ""],
            ),
            (
                &["cmd+t"],
                Way::Opens,
                &[CHROME, TERMINAL, "com.apple.finder"],
                &["org.alacritty", "co.zeit.hyper", "com.apple.TextEdit", INSTALLED, ""],
            ),
            (
                &["cmd+n"],
                Way::Opens,
                &empty,
                &[
                    "com.apple.iCal",
                    "com.apple.AddressBook",
                    "com.apple.reminders",
                    INSTALLED,
                    "",
                ],
            ),
        ];
        for (keys, way, there, elsewhere) in rows {
            for keys in keys {
                for app in there {
                    assert_eq!(on(keys, &[page(app)]), Some(way), "{keys} in {app}");
                }
                for app in elsewhere {
                    assert_eq!(on(keys, &[page(app)]), None, "{keys} in {app}");
                }
            }
        }
        for browser in BROWSERS {
            assert_eq!(on("cmd+l", &[page(browser)]), Some(Way::GoesTo), "{browser}");
        }
    }

    #[test]
    fn any_other_key_waits() {
        #[rustfmt::skip]
        const OTHERS: &[&str] = &[
            "return", "space", "escape", "tab", "up", "down", "home", "end", "delete", "a", "1", "cmd", "cmd+0",
            "cmd+shift+1", "cmd+option+1", "control+1", "cmd+tab", "cmd+[", "cmd+shift+t", "cmd+shift+n",
            "cmd+option+l", "cmd+k", "cmd+r", "cmd+a", "cmd+z", "cmd+w", "cmd+pagedown", "shift+pagedown",
            "cmd+rightcmd+1",
        ];
        for keys in OTHERS {
            for app in [CHROME, TERMINAL, "com.apple.finder", "com.apple.Notes"] {
                assert_eq!(on(keys, &[page(app)]), None, "{keys} in {app}");
            }
        }
        assert_eq!(way(&[], &seen(&[Arc::new(page(CHROME))], &Held::default())), None);
    }

    #[test]
    fn a_page_moves_where_it_is_one() {
        let of = |role: &str, app: &str| Element {
            role: role.into(),
            ..page(app)
        };
        for keys in ["pagedown", "pageup"] {
            for on_it in [of("AXWebArea", CHROME), of("AXScrollArea", "com.apple.Preview")] {
                assert_eq!(on(keys, std::slice::from_ref(&on_it)), Some(Way::Scrolls), "{on_it:?}");
            }
            for on_it in [
                // The caret moves with it, or a list goes on to another row.
                of("AXTextArea", CHROME),
                of("AXTable", "com.apple.mail"),
                of("AXScrollArea", TERMINAL),
                of("AXScrollArea", "com.apple.iWork.Keynote"),
                of("AXScrollArea", "com.microsoft.Powerpoint"),
                // It may be one of these.
                of("AXScrollArea", ""),
            ] {
                assert_eq!(on(keys, std::slice::from_ref(&on_it)), None, "{on_it:?}");
            }
            let both = [of("AXWebArea", CHROME), of("AXTextField", CHROME)];
            assert_eq!(on(keys, &both), None);
            assert_eq!(in_front(keys, Some("Safari")), None, "nobody knows what moves");
        }
    }

    #[test]
    fn all_that_may_have_the_keys_is_of_one_app() {
        for keys in KNOWN {
            assert!(on(keys, &[page(CHROME), page(CHROME)]).is_some(), "{keys}");
            assert_eq!(on(keys, &[page(CHROME), page("com.apple.Safari")]), None, "{keys}");
            assert_eq!(on(keys, &[page(CHROME), page("")]), None, "{keys}");
        }
    }

    #[test]
    fn a_question_and_a_menu_take_the_keys() {
        let with = |change: fn(&mut Element)| {
            let mut on = page(CHROME);
            change(&mut on);
            on
        };
        for keys in KNOWN {
            assert!(on(keys, &[page(CHROME)]).is_some(), "{keys}");
            for in_the_way in [
                with(|on| on.dialog = "Leave this page?".into()),
                with(|on| on.layer = "popover".into()),
                with(|on| on.role = "AXMenu".into()),
                with(|on| on.role = "AXMenuItem".into()),
            ] {
                assert_eq!(on(keys, &[page(CHROME), in_the_way]), None, "{keys}");
            }
        }
    }

    #[test]
    fn by_its_name_only_a_browser_or_a_terminal_counts() {
        for (app, keys, way) in [
            ("Safari", "cmd+2", Some(Way::GoesTo)),
            ("Google Chrome", "cmd+l", Some(Way::GoesTo)),
            ("Firefox Developer Edition", "cmd+t", Some(Way::Opens)),
            ("Terminal", "control+tab", Some(Way::GoesTo)),
            (" iTerm2 ", "cmd+n", Some(Way::Opens)),
            ("Alacritty", "cmd+n", Some(Way::Opens)),
            ("Terminal", "cmd+l", None),
            ("Alacritty", "cmd+2", None),
            ("Hyper", "cmd+t", None),
            ("Finder", "cmd+t", None),
            ("Mail", "cmd+n", None),
            ("Figma", "cmd+2", None),
        ] {
            assert_eq!(in_front(keys, Some(app)), way, "{keys} in {app}");
        }
        assert_eq!(in_front("cmd+2", None), None);
    }
}
