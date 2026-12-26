//! Who says one thing after another, and waits for what comes of it, does not notice that there is a list: the model is
//! asked the same, word for word, and all that they see and hear is the same, at the same moments.

use dardo_gate::Matter;
use dardo_lines::Area;

use super::*;
use crate::testing::{marked, robot};

/// A conversation, and all that was to be seen and heard of it until now, each with its moment.
struct Watched {
    call: Call,
    began: Instant,
    seen: RefCell<Vec<String>>,
    /// So often something was asked, answered, stopped and the like.
    counts: Cell<[usize; 7]>,
}

impl Watched {
    async fn hears(&self, sound: Vec<i16>) {
        for chunk in sound.chunks(480) {
            self.call.live.hear(chunk.into());
            sleep(Duration::from_millis(20)).await;
            self.looks();
        }
    }

    /// One thing said, and the silence after it.
    async fn says(&self, silent: usize) {
        self.hears(speech(300)).await;
        self.call.world.show_another();
        self.hears(speech(300)).await;
        self.hears(quiet(silent)).await;
        // While they talk the list is open, and somebody who types beside that waits for it.
        let is_at_work = self.call.live.is_at_work();
        self.seen.borrow_mut().push(format!("is at work: {is_at_work}"));
    }

    fn looks(&self) {
        let (desk, model) = (&self.call.world.desk, &self.call.model);
        let at = self.began.elapsed().as_millis();
        let mut new = desk.notes.take();
        new.extend(desk.news.take().iter().map(|news| format!("{news:?}")));
        new.extend(desk.thinks.take().iter().map(|thinks| format!("thinks: {thinks}")));
        new.extend(desk.lines.take().iter().map(|line| format!("line: {line}")));
        new.extend(desk.ordered.take().iter().map(|words| format!("order: {words}")));
        let [.., turns] = self.counts.get();
        for (turn, sent) in model.sent.borrow().iter().enumerate().skip(turns) {
            new.push(format!("{} pictures and {}", sent.images, model.prompt(turn)));
        }
        let counts = [
            desk.through.get(),
            desk.begins.get(),
            desk.stops.get(),
            desk.rooms.get(),
            desk.cancels.borrow().len(),
            desk.answers.borrow().len(),
            model.turns(),
        ];
        if self.counts.replace(counts) != counts {
            new.push(format!("{counts:?} {:?}", desk.answers.borrow().last()));
        }
        let mut seen = self.seen.borrow_mut();
        seen.extend(new.into_iter().map(|what| format!("{at} ms: {what}")));
    }
}

/// What was another one with a list, of all that was played.
#[derive(Default)]
struct Both {
    wrong: Vec<String>,
}

impl Both {
    /// They say these, and the model replies so. `play`: all that happens.
    async fn hear(&mut self, said: &[Result<String, SpeechError>], replies: &[Reply], play: impl AsyncFn(&Watched)) {
        let mut both = vec![];
        for has_a_list in [false, true] {
            let speech = ScriptedRecognizer::new(said.iter().cloned());
            let replies = replies.iter().cloned();
            let seen = async {
                let call = match has_a_list {
                    true => WithAList::with(speech, replies, Rc::default()).await.call,
                    false => Call::with(speech, replies).await,
                };
                let watched = Watched {
                    call,
                    began: Instant::now(),
                    seen: RefCell::default(),
                    counts: Cell::default(),
                };
                play(&watched).await;
                both.push(watched.seen.take());
            };
            plays(seen).await;
        }
        let (ever, now) = (&both[0], &both[1]);
        let same = ever.iter().zip(now).take_while(|(one, other)| one == other).count();
        if same < ever.len().max(now.len()) {
            // What differs in a long question is somewhere in the middle of it.
            let first = |all: &[String]| all.get(same).map_or("nothing".into(), |what| what.replace('\n', " | "));
            let (ever, now) = (first(ever), first(now));
            let at = ever
                .chars()
                .zip(now.chars())
                .take_while(|(one, other)| one == other)
                .count();
            let there = |what: &str| what.chars().skip(at.saturating_sub(50)).take(180).collect::<String>();
            self.wrong
                .push(format!("{said:?}\n  ever: {}\n  now: {}", there(&ever), there(&now)));
        }
    }

    /// One after another, each when all of the one before is done.
    async fn one_by_one(&mut self, said: &[&str], replies: &[Reply], sets: impl Fn(&Call)) {
        let all = ok(said);
        let play = async |it: &Watched| {
            sets(&it.call);
            for _ in said {
                it.says(3_000).await;
            }
        };
        self.hear(&all, replies, play).await;
    }

    /// Nothing was.
    fn are_the_same(self) {
        assert!(self.wrong.is_empty(), "{}", self.wrong.join("\n"));
    }
}

fn replies(all: &[&str]) -> Vec<Reply> {
    all.iter().map(|reply| Reply::from(*reply)).collect()
}

fn nothing(_: &Call) {}

fn done(line: &str) -> Ordered {
    Ordered::Done(format!("{line} (ok)"))
}

fn unknown(tried: Option<&str>) -> Ordered {
    Ordered::Unknown {
        why: "nothing by that name".into(),
        tried: tried.map(String::from),
    }
}

/// These come of the next words, which need no model.
fn orders(call: &Call, came: impl IntoIterator<Item = Ordered>) {
    call.world.desk.orders.borrow_mut().extend(came);
}

#[tokio::test(start_paused = true)]
async fn orders_are_the_same() {
    let mut both = Both::default();
    both.one_by_one(&["go to the next one", "and back"], &replies(&[PRESS, PRESS]), nothing)
        .await;
    // Without a word, and with a line that takes long.
    both.one_by_one(&["they talk to somebody else"], &replies(&["SILENT"]), nothing)
        .await;
    both.one_by_one(&["fill in the form", "fine"], &replies(&[PRESS, "DONE"]), |call| {
        call.world.desk.takes.set(Duration::from_secs(1));
    })
    .await;
    let songs = [
        "next song",
        "louder",
        "louder",
        "open the calendar",
        "and what plays now",
    ];
    both.one_by_one(&songs, &replies(&["A song."]), |call| {
        let no = Ordered::Failed("Another app has the keys.".into());
        let behind = Ordered::Waits {
            why: "It is open behind their windows.",
            told: "It is open behind your windows.",
        };
        orders(call, [done("press nexttrack"), done("press volumeup"), no, behind]);
    })
    .await;
    let tabs = ["open the internet", "the Ana tab", "next song no, the one before"];
    let asks = replies(&["DONE", "DONE Which of the two?", "DONE It plays."]);
    both.one_by_one(&tabs, &asks, |call| {
        let tried = "tab \"Ana\" (error: no_tab: Mail: \"Anna\", \"Hannah\")";
        orders(call, [unknown(None), unknown(Some(tried)), unknown(None)]);
    })
    .await;
    for (is_harmless, is_ultra_fast, is_lesson) in [
        (true, false, false),
        (true, true, false),
        (false, true, false),
        (false, false, true),
    ] {
        both.one_by_one(&["louder", "but only a bit"], &replies(&["SILENT"]), |call| {
            let desk = &call.world.desk;
            desk.is_harmless.set(is_harmless);
            desk.is_ultra_fast.set(is_ultra_fast);
            desk.is_lesson.set(is_lesson);
            orders(call, [done("press volumeup")]);
        })
        .await;
    }
    both.one_by_one(&["press Save", "press Archive"], &replies(&["DONE"]), |call| {
        let desk = &call.world.desk;
        desk.finds_in.set(Duration::from_millis(100));
        desk.names.borrow_mut().push_back(done("click 10 20"));
    })
    .await;
    let begins = ["open Safari and find a flight", "open Safari and find a hotel"];
    let slow = [after(1_000, "press cmd+l\nDONE"), "DONE".into()];
    both.one_by_one(&begins, &slow, |call| {
        call.world.desk.first.replace(Some("open \"Safari\"".into()));
    })
    .await;
    both.are_the_same();
}

#[tokio::test(start_paused = true)]
async fn answers_to_the_model_are_the_same() {
    let mut both = Both::default();
    let which = replies(&["Which Marta?", "DONE Sent.", PRESS]);
    for answer in [
        "the one from work",
        "4",
        "Mm-hmm.",
        "yes",
        "stop",
        "cancel",
        "Para Dardo.",
        "mute",
    ] {
        both.one_by_one(&["send it to Marta", answer, "go to the next one"], &which, nothing)
            .await;
    }
    let mail = ["mail", "mail", "mail"];
    both.one_by_one(&mail, &replies(&["Which Ana?", "DONE", "DONE"]), |call| {
        let desk = &call.world.desk;
        let own = SpokenShortcut {
            says: "mail".into(),
            means: "open Gmail and find Ana".into(),
        };
        desk.shortcuts.set(vec![own], true);
        desk.is_harmless.set(true);
        orders(call, [done("open \"Gmail\"")]);
    })
    .await;
    // The parts of a longer request stay open meanwhile.
    let cards = [
        "show me the cards, pay it and tell Ana",
        "the blue one, and make it dark",
        "stop",
        "is it dark?",
    ];
    let parts = replies(&[
        "plan \"Open the cards\" \"Pay it\" \"Tell Ana\"\npress tab\ntick",
        "With which one?",
        "plan \"Pay it\" \"+Make it dark\" \"Tell Ana\"\npress down\ntick\npress up\ntick",
        "What do I tell her?",
        "DONE It is.",
    ]);
    both.one_by_one(&cards, &parts, nothing).await;
    let station = [
        "remember that my station is Riverside",
        "when does my train go",
        "and the next one",
    ];
    let trains = replies(&[
        "remember \"My station is Riverside\"\nDONE Noted: your station is Riverside.",
        "DONE At nine.",
        "DONE At ten.",
    ]);
    both.one_by_one(&station, &trains, |call| {
        call.world.desk.remembered.set(Some(vec![]));
    })
    .await;
    both.are_the_same();
}

/// Whatever they say to a line that waits for them, whoever wrote it.
#[tokio::test(start_paused = true)]
async fn answers_to_a_line_are_the_same() {
    let mut both = Both::default();
    let says = [
        "Sí, envíalo.",
        "Sigue.",
        "Stop asking me.",
        "Escape.",
        "Gracias.",
        "Step.",
        "¿Qué?",
        "no, wait",
        "Louder.",
        "200.",
        "The other.",
        "yes, but change the date",
        "(cough)",
        "Mm-hmm.",
    ];
    for (matter, by_itself) in [
        (Matter::Line, false),
        (Matter::Money, false),
        (Matter::Theirs, false),
        (Matter::Messages { talked_since: false }, false),
        (Matter::Line, true),
    ] {
        for answer in says {
            let said = ["write to Ana", answer, "yes, pay", "fine"];
            let answers = replies(&[PRESS, "DONE All right.", "DONE", "DONE"]);
            both.one_by_one(&said, &answers, |call| {
                call.world.desk.asks("may I?", by_itself, matter);
            })
            .await;
        }
    }
    // The line of a job: whoever talks with them has nothing to do then.
    for (answer, by_itself) in says.into_iter().flat_map(|says| [(says, false), (says, true)]) {
        let job = replies(&["delegate \"write\"\nDONE", "DONE", "DONE"]);
        let play = async |it: &Watched| {
            let desk = &it.call.world.desk;
            desk.jobs_take.set(Duration::from_secs(60));
            it.says(3_000).await;
            desk.asks("I press enter", by_itself, Matter::Line);
            it.says(3_000).await;
            it.says(3_000).await;
        };
        both.hear(&ok(&["write to Ana", answer, "yes"]), &job, play).await;
    }
    both.are_the_same();
}

/// "Yes", and after a pause there is more to it.
#[tokio::test(start_paused = true)]
async fn more_after_a_yes_is_the_same() {
    let mut both = Both::default();
    for more in ["yes, but change the date", "yes, send it"] {
        let play = async |it: &Watched| {
            it.call.world.desk.ask("may I?");
            it.says(700).await;
            it.hears(speech(400)).await;
            it.hears(quiet(400)).await;
            it.hears(speech(600)).await;
            it.hears(quiet(5_000)).await;
        };
        both.hear(
            &ok(&["write to Ana", "yes", more]),
            &replies(&[PRESS, "DONE All right."]),
            play,
        )
        .await;
    }
    both.are_the_same();
}

/// What only they can do, and it can be seen when they have.
#[tokio::test(start_paused = true)]
async fn what_is_theirs_to_do_is_the_same() {
    const TICK: Area = Area {
        x: 106,
        y: 56,
        w: 8,
        h: 8,
    };
    let mut both = Both::default();
    let theirs = |at: &str| {
        replies(&[
            &format!("theirs{at} \"Tick the box\"\npress tab\nDONE Sent."),
            "DONE All right.",
        ])
    };
    for says in [
        "Ya está.",
        "Déjalo.",
        "Vale, voy.",
        "Step.",
        "what does it cost?",
        "(cough)",
    ] {
        both.one_by_one(&["fill it in and send it", says, "Ya está."], &theirs(""), nothing)
            .await;
    }
    for later in [0, 500, 1_000] {
        for says in ["Ya está.", "Ya está, pero no lo envíes."] {
            let play = async |it: &Watched| {
                let world = &it.call.world;
                world.desk.shows([robot(false)]);
                it.says(700).await;
                world.desk.shows([robot(true)]);
                world.ring.push(marked(world.clock.now(), &[TICK]));
                it.hears(quiet(later)).await;
                it.hears(speech(600)).await;
                it.hears(quiet(4_000)).await;
            };
            both.hear(&ok(&["fill it in and send it", says]), &theirs(" 110 60"), play)
                .await;
        }
    }
    both.are_the_same();
}

const TOUR: &str = "show 3000\npress control+tab\nshow 3000\npress control+tab\nDONE";

#[tokio::test(start_paused = true)]
async fn noises_are_the_same() {
    let mut both = Both::default();
    for noise in ["(cough)", "Mm-hmm.", "Ajá.", ""] {
        both.one_by_one(&[noise, "type hello", noise], &replies(&[PRESS]), nothing)
            .await;
        // While they look they lose no time by it, and it is no word to the model.
        let looks = async |it: &Watched| {
            it.says(1_700).await;
            it.says(9_000).await;
        };
        both.hear(&ok(&["go through my tabs", noise]), &replies(&[TOUR]), looks)
            .await;
    }
    // It begins like a word, and nobody knows what it was before it ends.
    let two_bursts = async |it: &Watched| {
        it.says(700).await;
        for silent in [300, 5_000] {
            it.hears(speech(300)).await;
            it.hears(quiet(silent)).await;
        }
        it.says(5_000).await;
    };
    let said = ok(&["go through my tabs", "What?", "(cough)", "Back."]);
    both.hear(&said, &replies(&[TOUR, "SILENT"]), two_bursts).await;
    both.are_the_same();
}

/// They stop it with a word, with a key, or it was nothing for Dardo.
#[tokio::test(start_paused = true)]
async fn stops_are_the_same() {
    let mut both = Both::default();
    let said = [
        "Cancela.",
        "cancel that",
        "para",
        "stop",
        "Para Dardo.",
        "how late is it",
    ];
    both.one_by_one(&said, &replies(&["Three."]), |call| {
        orders(call, [done("cancel what is asked"), Ordered::Nothing]);
    })
    .await;
    both.one_by_one(&["cancel", "fine"], &replies(&["press escape\nDONE", "DONE"]), |call| {
        orders(call, [unknown(Some("cancel what is asked (error: not_closed)"))]);
    })
    .await;
    both.one_by_one(
        &["mute", "type hello", "Deja de escuchar.", "fine"],
        &replies(&[PRESS, "DONE"]),
        nothing,
    )
    .await;
    // The key can come at any moment: they talk, they pause, the model thinks or it acts.
    for (takes, before) in [(0, 0), (9, 0), (0, 3_000)] {
        for at in [300, 640, 900, 1_140, 1_400, 3_000] {
            let play = async |it: &Watched| {
                it.call.world.desk.takes.set(Duration::from_secs(takes));
                let sound = [speech(600), quiet(3_400)].concat();
                let (until, rest) = sound.split_at(24 * at);
                it.hears(until.to_vec()).await;
                it.call.live.stop();
                it.hears(rest.to_vec()).await;
                it.says(3_000).await;
            };
            let answers = [after(before, "press tab\npress enter\nDONE"), PRESS.into()];
            both.hear(&ok(&["type hello", "go on"]), &answers, play).await;
        }
    }
    both.are_the_same();
}

/// The model cannot be told, does not answer or answers late.
#[tokio::test(start_paused = true)]
async fn what_waits_for_the_model_is_the_same() {
    let mut both = Both::default();
    for more in ["and answer Ana", "(cough)", "stop"] {
        let offline = async |it: &Watched| {
            it.call.world.online.set(false);
            it.hears(quiet(2_000)).await;
            it.says(5_000).await;
            it.says(5_000).await;
            it.call.world.online.set(true);
            it.hears(quiet(5_000)).await;
        };
        both.hear(&ok(&["open the mail", more]), &replies(&[PRESS]), offline)
            .await;
        let slow = async |it: &Watched| {
            it.says(7_700).await;
            it.says(9_000).await;
        };
        let answers = [after(10_000, PRESS), PRESS.into()];
        both.hear(&ok(&["open the mail", more]), &answers, slow).await;
    }
    let songs = ["open the mail", "louder", "next song"];
    let offline = async |it: &Watched| {
        it.call.world.online.set(false);
        it.hears(quiet(2_000)).await;
        it.says(2_000).await;
        orders(
            &it.call,
            [
                done("press volumeup"),
                Ordered::Failed("Another app has the keys.".into()),
            ],
        );
        it.says(2_000).await;
        it.says(2_000).await;
        it.call.world.online.set(true);
        it.hears(quiet(5_000)).await;
    };
    both.hear(&ok(&songs), &replies(&[PRESS]), offline).await;
    // It fails, and so do the ears.
    let gone = [ModelError::other("no network").into(), "Hi!".into(), "Hi!".into()];
    both.one_by_one(&["hello", "hello"], &gone, nothing).await;
    let play = async |it: &Watched| {
        it.says(3_000).await;
        it.says(3_000).await;
    };
    let said = [Err(SpeechError::Status(500)), Ok("hello".into())];
    both.hear(&said, &replies(&["Hi!"]), play).await;
    both.are_the_same();
}

/// They look for a word, or change their mind before they have finished.
#[tokio::test(start_paused = true)]
async fn a_pause_in_the_middle_is_the_same() {
    let mut both = Both::default();
    for (start, all, silent) in [
        ("go to the", "go to the next one", 1_500),
        ("delete", "delete no, copy the text", 400),
        ("open the mail", "open the mail and close it", 300),
        ("stop", "stop the music", 300),
        ("write to Ana", "write to Ana Maria", 200),
    ] {
        let play = async |it: &Watched| {
            it.hears(speech(600)).await;
            it.hears(quiet(silent)).await;
            it.says(5_000).await;
            it.says(5_000).await;
        };
        both.hear(&ok(&[start, all, start]), &replies(&[PRESS, PRESS, PRESS]), play)
            .await;
    }
    // They read a text aloud.
    let parts = ok(&["type one two three", "one two three four five", "three four five six"]);
    let play = async |it: &Watched| {
        it.hears(speech(50_000)).await;
        it.hears(quiet(5_000)).await;
    };
    both.hear(&parts, &replies(&[PRESS]), play).await;
    both.are_the_same();
}

/// Nobody has asked for what comes then.
#[tokio::test(start_paused = true)]
async fn jobs_and_what_an_app_asks_are_the_same() {
    let mut both = Both::default();
    for takes in [1, 5, 60] {
        for says in ["thanks", "stop", "turn off the wifi", ""] {
            let answers = replies(&[
                "delegate \"tidy up\"\nDONE On it.",
                "press tab\nDONE It is off.",
                "DONE",
            ]);
            both.one_by_one(&["tidy the desktop", says], &answers, |call| {
                call.world.desk.jobs_take.set(Duration::from_secs(takes));
            })
            .await;
        }
    }
    for (words, next) in [
        ("close the window", ""),
        ("open the print dialog", ""),
        ("close the window", "stop"),
        ("close the window", "next tab"),
    ] {
        let play = async |it: &Watched| {
            it.says(1_000).await;
            if !next.is_empty() {
                it.says(1_000).await;
            }
            for asks in ["Save the changes?", "Are you sure?"] {
                it.call.world.show_another();
                it.call.world.desk.app_asks(asks);
                it.hears(quiet(3_000)).await;
            }
        };
        let answers = replies(&["press cmd+w\nDONE Closed.", "It asks whether to save it.", "DONE"]);
        both.hear(&ok(&[words, next]), &answers, play).await;
    }
    both.are_the_same();
}
