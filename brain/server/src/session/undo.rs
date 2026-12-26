//! "No, not that": the app puts back what lines did, and a few words tell the user what became of it.

use std::rc::Rc;

use dardo_kernel::SessionClock;
use dardo_lines::LineId;
use dardo_protocol::brain::CommandResult;
use dardo_protocol::{NotDone, WireCommand};
use dardo_text::tongue::Tongue;
use dardo_undo::{Became, Stays, Taken, TakesBack, Thing};
use futures_util::future::{LocalBoxFuture, ready};
use serde::Deserialize;

use super::client::{Client, observed};
use super::reported::name;
use super::terms::Terms;

/// An app that cannot `undo` is asked nothing, and nothing comes back.
pub fn takes_back(client: Rc<Client>, terms: Rc<Terms>, clock: SessionClock) -> Rc<dyn TakesBack> {
    Rc::new(ByTheApp { client, terms, clock })
}

/// The app knows how things were before each line.
struct ByTheApp {
    client: Rc<Client>,
    terms: Rc<Terms>,
    clock: SessionClock,
}

impl TakesBack for ByTheApp {
    fn take_back<'a>(&'a self, lines: &'a [LineId]) -> LocalBoxFuture<'a, Vec<Taken>> {
        // An app from before must not see a command without a line.
        if lines.is_empty() || !self.terms.can("undo") {
            return Box::pin(ready(vec![]));
        }
        let id = self.client.begin_line();
        let done = self.client.run(WireCommand {
            cmd_id: name(id),
            mode: Some(self.terms.mode()),
            undoes: Some(lines.iter().copied().map(name).collect()),
            ..WireCommand::default()
        });
        // What was done last is about to go, and "close it" would close something else. Not once more when the answer is
        // here: what was shown meanwhile is still there.
        self.client.last.take();
        // The keys may be elsewhere from now on, in case nobody waits for the answer, and once more when it is here.
        let note_focus = move || self.client.reported.focus_moved(self.clock.now(), id);
        note_focus();
        Box::pin(async move {
            let answer = done.await;
            note_focus();
            match read(answer) {
                Ok(things) => things.into_iter().filter_map(|thing| numbered(thing, lines)).collect(),
                // Nobody may believe that it is as it was.
                Err(why) => vec![Taken {
                    lines: lines.to_vec(),
                    what: Thing::Other,
                    became: Became::Stuck(why),
                }],
            }
        })
    }
}

/// What the app says of each thing, or why nobody knows it.
fn read(answer: Result<CommandResult, String>) -> Result<Vec<Taken<String>>, Stays> {
    let result = answer.map_err(|why| match NotDone::of(&why) {
        Some(NotDone::Interrupted) => Stays::Stopped,
        _ => Stays::DidNotWork,
    })?;
    let taken = observed(&result, "taken").ok_or(Stays::DidNotWork)?;
    Vec::deserialize(taken).map_err(|_| Stays::DidNotWork)
}

/// With the numbers of its lines. `None`: none of `lines` had changed it.
fn numbered(thing: Taken<String>, lines: &[LineId]) -> Option<Taken> {
    let Taken {
        lines: names,
        what,
        became,
    } = thing;
    let number = |named: &String| lines.iter().copied().find(|line| name(*line) == *named);
    let lines: Vec<LineId> = names.iter().filter_map(number).collect();
    (!lines.is_empty()).then_some(Taken { lines, what, became })
}

/// One sentence about all of it. `None`: there is nothing to say.
pub fn in_words(taken: &[Taken], tongue: Tongue) -> Option<&'static str> {
    let texts = &tongue.texts().undone;
    // The lower the number, the sooner they have to know it.
    let says = |thing: &Taken| match thing.became {
        Became::Stuck(Stays::WentOut) => Some((1, texts.went_out)),
        Became::Stuck(Stays::AppAsks) => Some((2, texts.app_asks_first)),
        Became::Stuck(Stays::DidNotWork) => Some((3, texts.not_all_of_it)),
        Became::Stuck(Stays::Unseen) if thing.what != Thing::Level => Some((3, texts.not_all_of_it)),
        Became::Yours => Some((4, texts.yours_stays)),
        // The sound or the music went back by a key. Nobody can look at it, and it worked as far as anybody knows.
        Became::Back | Became::Stuck(Stays::Unseen) => Some((5, texts.as_it_was)),
        // They stopped it themselves, or there is nothing left that could go back.
        Became::Stuck(Stays::Stopped | Stays::IsGone) => None,
    };
    taken.iter().filter_map(says).min().map(|(_, text)| text)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use dardo_instant::Last;
    use dardo_kernel::Config;
    use dardo_kernel::connection::Message;
    use dardo_kernel::shared::Shared;
    use dardo_protocol::Mode;
    use futures_util::FutureExt;
    use serde_json::{Value, json};
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use tokio::time::{Instant, advance};

    use super::*;
    use crate::session::testing::event;
    use crate::session::wire::Wire;

    /// An app in Drive, where three lines have run.
    struct World {
        back: Rc<dyn TakesBack>,
        client: Rc<Client>,
        terms: Rc<Terms>,
        clock: SessionClock,
        app: UnboundedReceiver<Message>,
    }

    impl World {
        fn that_can(capabilities: &[&str]) -> World {
            let (out, app) = unbounded_channel();
            let clock = SessionClock::start();
            let wire = Rc::new(Wire::new("s".into(), clock, out));
            let client = Rc::new(Client::new(wire, Arc::default(), Shared::default()));
            for line in 1..=3 {
                assert_eq!(client.begin_line(), line);
            }
            let asked = json!({
                "mode": "drive", "modes": ["background", "drive"], "drive_consent": true,
                "capabilities": capabilities,
            });
            let asked = serde_json::from_value(asked).unwrap();
            let terms = Rc::new(Terms::agree(asked, true, &Config::default()).unwrap());
            World {
                back: takes_back(client.clone(), terms.clone(), clock),
                client,
                terms,
                clock,
                app,
            }
        }

        /// To the last command, which went well unless it `says` something else.
        fn answers(&self, says: &Value) {
            let mut result = json!({"cmd_id": name(self.client.last_line()), "ok": true, "at": 9.5});
            result
                .as_object_mut()
                .unwrap()
                .extend(says.as_object().unwrap().clone());
            let results = json!({"results": [result]});
            self.client.ran(serde_json::from_value(results).unwrap());
        }

        /// What became of these lines, when the app `says` that.
        fn takes_back(&self, lines: &[LineId], says: &Value) -> Vec<Taken> {
            let back = self.back.take_back(lines);
            self.answers(says);
            back.now_or_never().expect("the app has answered")
        }
    }

    fn taken(lines: &[LineId], what: Thing, became: Became) -> Taken {
        Taken {
            lines: lines.to_vec(),
            what,
            became,
        }
    }

    #[tokio::test]
    async fn an_app_is_asked_nothing_that_it_cannot_do_and_nothing_about_no_lines() {
        for (can, lines) in [(&["countdown"][..], &[1, 2][..]), (&["undo"], &[])] {
            let mut world = World::that_can(can);
            world.client.did(Last::said(0.0));
            assert_eq!(world.back.take_back(lines).now_or_never(), Some(vec![]), "{can:?}");
            assert!(world.app.try_recv().is_err(), "{can:?}");
            assert_eq!(world.client.last_line(), 3, "{can:?}");
            assert!(world.client.last.borrow().is_some(), "{can:?}: that is still there");
        }
    }

    #[tokio::test]
    async fn one_command_names_all_lines_in_their_order() {
        let mut world = World::that_can(&["undo"]);
        let undoes = ["c_000000000003", "c_000000000001", "c_000000000002"];
        for (mode, cmd_id) in [(Mode::Drive, "c_000000000004"), (Mode::Background, "c_000000000005")] {
            world.terms.switch(mode).unwrap();
            drop(world.back.take_back(&[3, 1, 2]));
            let sent = event(world.app.try_recv().unwrap());
            let command = json!({"cmd_id": cmd_id, "line": "", "mode": mode, "undoes": undoes});
            assert_eq!(sent, ("computer.commands".into(), json!({"cmds": [command]})));
            assert!(world.app.try_recv().is_err(), "nothing else goes out");
        }
    }

    #[tokio::test]
    async fn the_app_says_what_became_of_each_thing() {
        let world = World::that_can(&["undo"]);
        let says = json!([
            {"lines": [name(3), name(2)], "what": "field", "became": "back"},
            {"lines": [name(9), name(1)], "what": "front", "became": "yours"},
            {"lines": [name(9), "nobody"], "what": "opened", "became": "back"},
            {"lines": [name(2)], "what": "other", "became": "went_out"},
        ]);
        assert_eq!(
            world.takes_back(&[1, 2, 3], &json!({"observed": {"taken": says}})),
            [
                taken(&[3, 2], Thing::Field, Became::Back),
                taken(&[1], Thing::Front, Became::Yours),
                taken(&[2], Thing::Other, Became::Stuck(Stays::WentOut)),
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_believes_that_it_is_as_it_was_when_the_app_does_not_say_so() {
        let world = World::that_can(&["undo"]);
        let all = |why| vec![taken(&[1, 2], Thing::Other, Became::Stuck(why))];
        let field = |became: &str| json!({"lines": [name(1)], "what": "field", "became": became});
        for (says, became) in [
            (json!({"ok": false, "error": "interrupted"}), all(Stays::Stopped)),
            (
                json!({"ok": false, "error": "interrupted: the mouse has moved"}),
                all(Stays::Stopped),
            ),
            (
                json!({"ok": false, "error": "bad_command: it is empty"}),
                all(Stays::DidNotWork),
            ),
            (json!({"ok": false}), all(Stays::DidNotWork)),
            // Of a command that failed only the error counts.
            (
                json!({"ok": false, "error": "interrupted", "observed": {"taken": [field("back")]}}),
                all(Stays::Stopped),
            ),
            (json!({"observed": {"taken": "back"}}), all(Stays::DidNotWork)),
            (
                json!({"observed": {"taken": [field("back"), field("sideways")]}}),
                all(Stays::DidNotWork),
            ),
            (json!({"observed": {"opened_app": "Notes"}}), all(Stays::DidNotWork)),
            (json!({}), all(Stays::DidNotWork)),
            // These lines had changed nothing.
            (json!({"observed": {"taken": []}}), vec![]),
        ] {
            assert_eq!(world.takes_back(&[1, 2], &says), became, "{says}");
        }
        let start = Instant::now();
        assert_eq!(world.back.take_back(&[1, 2]).await, all(Stays::DidNotWork));
        assert_eq!(start.elapsed(), Duration::from_secs(30));
    }

    #[tokio::test(start_paused = true)]
    async fn the_keys_may_be_elsewhere_from_the_moment_it_goes_out() {
        let world = World::that_can(&["undo"]);
        let reported = &world.client.reported;
        // The app tells what had the keys after that line.
        let tells = |line| {
            let focus = json!({"role": "AXTextField", "title": "To", "after_cmd": name(line)});
            let state = json!({"held": [], "pointer": {"x": 0, "y": 0}, "ax_focus": focus});
            reported.update(world.clock.now(), serde_json::from_value(state).unwrap());
        };
        let is_known = || reported.report(world.client.last_line()).focus.is_some();
        let later = || advance(Duration::from_secs(5));
        later().await;
        tells(3);
        assert!(is_known());
        // Nobody waits for the answer yet.
        let back = world.back.take_back(&[3]);
        assert!(!is_known(), "that was before");
        later().await;
        tells(3);
        assert!(!is_known(), "it was read before");
        tells(4);
        assert!(is_known());
        world.answers(&json!({"observed": {"taken": []}}));
        back.await;
        assert!(!is_known(), "they may have moved until now");
        later().await;
        tells(4);
        assert!(is_known());
    }

    #[tokio::test]
    async fn close_it_is_about_nothing_that_goes_back() {
        let world = World::that_can(&["undo"]);
        world.client.did(Last::stays(world.clock.now()));
        let back = world.back.take_back(&[3]);
        assert_eq!(*world.client.last.borrow(), None, "nobody waits for the answer yet");
        world.answers(&json!({"observed": {"taken": []}}));
        back.await;
        assert_eq!(*world.client.last.borrow(), None);
    }

    #[test]
    fn one_sentence_is_about_all_of_it() {
        use Became::{Back, Stuck, Yours};
        use Stays::{AppAsks, DidNotWork, IsGone, Stopped, Unseen, WentOut};
        use Thing::{Clipboard, Field, Front, Level, Opened, Other, Scrolled, Switch};
        // In English and in Spanish.
        const AS_IT_WAS: [Option<&str>; 2] = [Some("As it was."), Some("Como estaba.")];
        const YOURS_STAYS: [Option<&str>; 2] =
            [Some("I left what you changed."), Some("Lo que has tocado tú, lo dejo.")];
        const WENT_OUT: [Option<&str>; 2] = [Some("That has gone out already."), Some("Eso ya ha salido.")];
        const APP_ASKS: [Option<&str>; 2] = [
            Some("Its app asks something first, so I left it."),
            Some("Su app pregunta algo antes, así que lo dejo."),
        ];
        const NOT_ALL: [Option<&str>; 2] = [
            Some("I couldn't put all of it back."),
            Some("No he podido dejarlo todo como estaba."),
        ];
        const NOTHING: [Option<&str>; 2] = [None; 2];
        for (things, words) in [
            (&[][..], NOTHING),
            (&[(Field, Back)], AS_IT_WAS),
            (&[(Field, Yours)], YOURS_STAYS),
            (&[(Other, Stuck(WentOut))], WENT_OUT),
            (&[(Opened, Stuck(AppAsks))], APP_ASKS),
            (&[(Switch, Stuck(DidNotWork))], NOT_ALL),
            (&[(Scrolled, Stuck(Unseen))], NOT_ALL),
            // The sound went back by a key, and nobody can look at it.
            (&[(Level, Stuck(Unseen))], AS_IT_WAS),
            (&[(Level, Stuck(DidNotWork))], NOT_ALL),
            // They stopped it themselves.
            (&[(Other, Stuck(Stopped))], NOTHING),
            (&[(Field, Stuck(IsGone))], NOTHING),
            (&[(Field, Stuck(IsGone)), (Other, Stuck(Stopped))], NOTHING),
            // What they have to know first, wherever it stands.
            (&[(Field, Stuck(IsGone)), (Front, Back)], AS_IT_WAS),
            (&[(Field, Stuck(IsGone)), (Level, Stuck(Unseen))], AS_IT_WAS),
            (&[(Front, Back), (Field, Stuck(Stopped))], AS_IT_WAS),
            (&[(Front, Back), (Field, Yours)], YOURS_STAYS),
            (&[(Field, Yours), (Level, Stuck(Unseen))], YOURS_STAYS),
            (&[(Clipboard, Stuck(Unseen)), (Field, Yours)], NOT_ALL),
            (&[(Field, Yours), (Switch, Stuck(DidNotWork)), (Front, Back)], NOT_ALL),
            (
                &[(Switch, Stuck(DidNotWork)), (Opened, Stuck(AppAsks)), (Front, Yours)],
                APP_ASKS,
            ),
            (
                &[(Front, Back), (Opened, Stuck(AppAsks)), (Other, Stuck(WentOut))],
                WENT_OUT,
            ),
        ] {
            let taken: Vec<Taken> = things
                .iter()
                .map(|(what, became)| taken(&[1], *what, *became))
                .collect();
            let said = [Tongue::ENGLISH, Tongue::SPANISH].map(|tongue| in_words(&taken, tongue));
            assert_eq!(said, words, "{things:?}");
        }
    }
}
