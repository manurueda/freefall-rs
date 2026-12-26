//! What a line or a whole step needs for itself while it runs. Two that need the same go one after another.

use std::slice;

use crate::called::fit;
use crate::command::{Command, Effect, Hold, Verb};
use crate::folders::folder_of;
use crate::itself::part_of;
use crate::keys::{are_media, copies_the_screen, is_screenshot, unside};
use crate::links::is_link;
use crate::paths::is_path;
use crate::settings::page_of;

/// Something that only one can use at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// The pointer, the keyboard and what is in front of the user are one: who clicks needs that nothing else comes to
    /// the front, and who types that nobody clicks.
    Front,
    Clipboard,
    /// What plays, how loud it is, and how bright the screen.
    Sound,
    /// By the name that it shows. It has one caret and one dialog at a time, however many windows it has.
    App(String),
    /// By its path, whichever app shows it.
    File(String),
    /// In an app, and nobody knows in which.
    Somewhere,
}

/// Where a line works, or a whole step. A [`Place`](crate::Place) is another thing: a spot on the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Where<'a> {
    /// Behind the windows of the user: no pointer moves, and nothing comes to the front.
    pub is_behind: bool,
    /// By the name that it shows. `None`: nobody knows which.
    pub app: Option<&'a str>,
}

/// What a line or a step needs for itself while it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touches(Vec<Thing>);

impl Touches {
    /// One line.
    pub fn of(cmd: &Command, place: Where) -> Touches {
        let keys = match &cmd.verb {
            // No app sees `volumeup` go up either.
            Verb::Release(Some(Hold::Key(key))) => slice::from_ref(key),
            _ => cmd.keys(),
        };
        Touches(match (cmd.effect(), &cmd.verb) {
            (Effect::None | Effect::Shows, _) => vec![],
            _ if are_media(keys) => vec![Thing::Sound],
            // What is in front is in that picture.
            _ if copies_the_screen(keys) => vec![Thing::Front, Thing::Clipboard],
            _ if is_screenshot(keys) => vec![Thing::Front],
            // And this one is a part of a picture that is there already.
            (_, Verb::Copy(_)) => vec![Thing::Clipboard],
            _ => in_an_app(cmd, place),
        })
    }

    /// All of a step, for as long as somebody is at it.
    pub fn step(place: Where) -> Touches {
        Touches(match (place.is_behind, place.app) {
            (true, _) => vec![app_of(place)],
            (false, Some(_)) => vec![Thing::Front, app_of(place)],
            // Each of its lines takes its app as it comes.
            (false, None) => vec![Thing::Front],
        })
    }

    pub fn nothing(&self) -> bool {
        self.0.is_empty()
    }

    /// Neither needs what the other has. So one may work in front while another works behind, in another app.
    ///
    /// The same app is one after another also with two of its windows: it has one place where its keys go, and whoever
    /// types behind sets that place.
    pub fn may_run_beside(&self, other: &Touches) -> bool {
        let is_free = |thing: &Thing| !other.0.iter().any(|taken| thing.overlaps(taken));
        self.0.iter().all(is_free)
    }
}

impl Thing {
    fn overlaps(&self, other: &Thing) -> bool {
        self == other
            || match (self, other) {
                // "Chrome" is "Google Chrome", and either of the two may have the whole name.
                (Thing::App(a), Thing::App(b)) => fit(a, b).is_some() || fit(b, a).is_some(),
                (Thing::Somewhere, it) | (it, Thing::Somewhere) => matches!(it, Thing::App(_) | Thing::File(_)),
                _ => false,
            }
    }
}

/// What a line needs that is done in an app.
fn in_an_app(cmd: &Command, place: Where) -> Vec<Thing> {
    let apps = match &cmd.verb {
        Verb::Open { name, .. } if is_path(name) => vec![Thing::File(name.clone()), app_of(place)],
        Verb::Open { name, .. } if is_shown_by_another(name) => vec![Thing::Somewhere],
        Verb::Open { name, .. } if !is_link(name) => vec![Thing::App(name.clone())],
        // There it lets go of the pointer and the keyboard, whichever app had them.
        Verb::Release(_) if !place.is_behind => vec![],
        _ => vec![app_of(place)],
    };
    let front = (!place.is_behind).then_some(Thing::Front);
    let clipboard = may_use_the_clipboard(cmd).then_some(Thing::Clipboard);
    front.into_iter().chain(apps).chain(clipboard).collect()
}

fn app_of(place: Where) -> Thing {
    place.app.map_or(Thing::Somewhere, |name| Thing::App(name.to_owned()))
}

/// It is no app of that name: a folder, a page of the settings of the Mac, a window of Dardo. The app that shows it has
/// another name, in the language of the user.
fn is_shown_by_another(name: &str) -> bool {
    folder_of(name).is_some() || page_of(name).is_some() || part_of(name).is_some()
}

/// Its keys copy, cut or paste, with Cmd on a Mac and with Control elsewhere. One of those that stays down lets the
/// next line do so. And any command of a menu may, too: its name is in the language of the app.
fn may_use_the_clipboard(cmd: &Command) -> bool {
    let is_down = |key: &str| cmd.keys().iter().any(|down| unside(down) == key);
    let with_it = matches!(cmd.verb, Verb::Hold(_)) || is_down("c") || is_down("x") || is_down("v");
    let by_keys = (is_down("cmd") || is_down("control")) && with_it;
    by_keys || matches!(cmd.verb, Verb::Choose(_))
}

#[cfg(test)]
mod tests {
    use super::Thing::{App, Clipboard, File, Front, Somewhere, Sound};
    use super::*;
    use crate::testing::{element, line_on};

    fn in_front(app: Option<&str>) -> Where<'_> {
        Where { is_behind: false, app }
    }

    fn behind(app: Option<&str>) -> Where<'_> {
        Where { is_behind: true, app }
    }

    /// `#1` is a field.
    fn of(text: &str, place: Where) -> Touches {
        Touches::of(&line_on(text, &element("AXTextField", "Search")), place)
    }

    /// The app of a place, if anybody knows it, and what a line needs that is done there.
    fn apps() -> [(Option<&'static str>, Thing); 2] {
        [(Some("Mail"), App("Mail".into())), (None, Somewhere)]
    }

    /// Lines, what they need in front of the user, and what behind their windows.
    type Kind = (&'static [&'static str], Vec<Thing>, Vec<Thing>);

    /// Every kind of line. `there`: see [`apps`].
    fn kinds(there: &Thing) -> Vec<Kind> {
        let there = || there.clone();
        let notes = || App("Notes".into());
        let trip = || File("~/plans/trip.pdf".into());
        vec![
            (
                &[
                    "click 5 5",
                    "rightclick 5 5",
                    "double 5 5",
                    "drag 1 2 3 4",
                    "scroll 5 5 down",
                    "move 5 5",
                    "type \"The train is late\"",
                    "press return",
                    "press cmd+s",
                    "press shift+c",
                    "hold shift",
                    "hold mouse",
                    "press #1",
                    "focus #1",
                    "type #1 \"The train is late\"",
                    "open \"https://example.org\"",
                    "open \"https://example.org\" to read",
                    "tab \"Timetable\"",
                    "tab 2",
                    "cancel",
                ],
                vec![Front, there()],
                vec![there()],
            ),
            (
                &[
                    "press cmd+c",
                    "press rightcmd+x",
                    "press cmd+shift+v",
                    "press ctrl+option+v",
                    "hold cmd",
                    "choose \"File > Save\"",
                ],
                vec![Front, there(), Clipboard],
                vec![there(), Clipboard],
            ),
            (
                &["release all", "release shift", "release mouse"],
                vec![Front],
                vec![there()],
            ),
            (&["open \"Notes\""], vec![Front, notes()], vec![notes()]),
            (
                &[
                    "open \"Music folder\"",
                    "open \"Bluetooth settings\"",
                    "open \"Dardo settings\"",
                ],
                vec![Front, Somewhere],
                vec![Somewhere],
            ),
            (
                &["open \"~/plans/trip.pdf\""],
                vec![Front, trip(), there()],
                vec![trip(), there()],
            ),
            (
                &[
                    "press volumeup",
                    "press shift+option+brightnessdown",
                    "press playpause",
                    "hold volumeup",
                    "release volumeup",
                ],
                vec![Sound],
                vec![Sound],
            ),
            (&["press cmd+shift+3"], vec![Front], vec![Front]),
            (
                &["press cmd+shift+control+3"],
                vec![Front, Clipboard],
                vec![Front, Clipboard],
            ),
            (&["copy 1 2 30 40"], vec![Clipboard], vec![Clipboard]),
            (
                &[
                    "wait 100",
                    "inspect 1 2 30 40",
                    "say \"Done\"",
                    "done \"Sent\"",
                    "note \"The train is late\"",
                    "task done 2",
                    "point 5 5",
                    "point #1 \"Here\"",
                    "box 1 2 30 40",
                    "erase @a",
                    "clear",
                    "report",
                ],
                vec![],
                vec![],
            ),
        ]
    }

    #[test]
    fn a_line_needs_what_nobody_else_can_use_meanwhile() {
        for (app, there) in apps() {
            for (lines, needs_in_front, needs_behind) in kinds(&there) {
                for text in lines {
                    for (place, needs) in [(in_front(app), &needs_in_front), (behind(app), &needs_behind)] {
                        let touches = of(text, place);
                        assert_eq!(touches.0, *needs, "{text} {place:?}");
                        assert_eq!(touches.nothing(), needs.is_empty(), "{text} {place:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn two_run_beside_each_other_when_neither_needs_what_the_other_has() {
        let (mail, calendar, preview, pages) = (Some("Mail"), Some("Calendar"), Some("Preview"), Some("Pages"));
        let (trip, hotel) = ("open \"~/plans/trip.pdf\"", "open \"~/plans/hotel.pdf\"");
        let song = ("press playpause", in_front(mail));
        let unplaced = ("click 5 5", behind(None));
        for (one, other, may, why) in [
            (
                ("type \"Hi\"", in_front(mail)),
                ("click 5 5", behind(calendar)),
                true,
                "apart",
            ),
            (
                ("type \"Hi\"", behind(calendar)),
                ("click 5 5", behind(calendar)),
                false,
                "caret",
            ),
            (
                ("move 5 5", behind(Some("Chrome"))),
                ("move 5 5", behind(Some("Google Chrome"))),
                false,
                "alias",
            ),
            (song, ("type \"Hi\"", in_front(mail)), true, "unseen"),
            (song, ("press cmd+c", behind(calendar)), true, "unseen"),
            (song, (trip, behind(preview)), true, "unseen"),
            (song, ("press volumeup", behind(calendar)), false, "sound"),
            (
                ("copy 1 2 30 40", in_front(mail)),
                ("copy 5 6 70 80", in_front(mail)),
                false,
                "clipboard",
            ),
            (
                ("press cmd+c", in_front(mail)),
                ("press cmd+v", behind(calendar)),
                false,
                "clipboard",
            ),
            (unplaced, ("click 5 5", behind(calendar)), false, "unknown"),
            (unplaced, song, true, "unseen"),
            ((trip, behind(preview)), (hotel, behind(pages)), true, "files"),
            ((trip, behind(preview)), (trip, behind(pages)), false, "file"),
            ((trip, behind(None)), (hotel, behind(None)), false, "unknown"),
            (
                ("press cmd+shift+3", in_front(mail)),
                ("open \"Notes\"", in_front(mail)),
                false,
                "front",
            ),
        ] {
            let [one, other] = [one, other].map(|(text, place)| of(text, place));
            assert_eq!(one.may_run_beside(&other), may, "{why}: {one:?} {other:?}");
            assert_eq!(other.may_run_beside(&one), may, "{why}: {other:?} {one:?}");
        }
    }

    #[test]
    fn whether_two_may_is_the_same_from_both_sides() {
        let kinds = apps().into_iter().flat_map(|(_, there)| kinds(&there));
        let all: Vec<Touches> = kinds
            .flat_map(|(_, in_front, behind)| [in_front, behind])
            .map(Touches)
            .collect();
        for one in &all {
            for other in &all {
                assert_eq!(
                    one.may_run_beside(other),
                    other.may_run_beside(one),
                    "{one:?} {other:?}"
                );
            }
            assert!(one.may_run_beside(&Touches::default()), "{one:?} beside nothing");
        }
    }

    #[test]
    fn a_file_that_opens_is_in_the_way_of_whoever_works_nobody_knows_where() {
        let [file, unplaced] = [File("~/plans/trip.pdf".into()), Somewhere].map(|thing| Touches(vec![thing]));
        assert!(!file.may_run_beside(&unplaced) && !unplaced.may_run_beside(&file));
    }

    #[test]
    fn a_step_has_its_app_for_as_long_as_somebody_is_at_it() {
        for (place, needs) in [
            (in_front(Some("Mail")), vec![Front, App("Mail".into())]),
            (in_front(None), vec![Front]),
            (behind(Some("Mail")), vec![App("Mail".into())]),
            (behind(None), vec![Somewhere]),
        ] {
            assert_eq!(Touches::step(place).0, needs, "{place:?}");
        }
    }

    #[test]
    fn a_step_that_nobody_can_place_leaves_the_apps_behind_alone_only_in_front() {
        for app in ["Mail", "Calendar"] {
            let at_work = Touches::step(behind(Some(app)));
            assert!(Touches::step(in_front(None)).may_run_beside(&at_work), "{app}");
            assert!(!Touches::step(behind(None)).may_run_beside(&at_work), "{app}");
        }
    }
}
