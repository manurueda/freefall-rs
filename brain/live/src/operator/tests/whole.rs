//! All their words as one question: it is what it was without a list, and stands on that once they have finished.

use super::*;

/// The model reads their words before anybody knows whether that is all.
pub fn asks(mind: &mut Mind, words: &str) -> Request {
    mind.history.suppose();
    mind.tools.serves_the_user(true);
    mind.tongue.hears(words);
    mind.history.hears(words, mind.tongue);
    mind.tools.hears(words);
    Request {
        words: words.into(),
        goes_on: false,
        interrupted: None,
    }
}

/// They have finished after a second. What the hand answers, when `meanwhile` happens after that.
async fn whole(stage: &mut Stage, words: &str, order: Option<Order>, meanwhile: impl AsyncFnOnce()) -> Whole {
    let request = asks(&mut stage.mind, words);
    stage.keeper.hears(words);
    let (keeper, desk, given) = (stage.keeper.clone(), stage.world.desk.clone(), SetOnce::new());
    let they_finish = async {
        sleep(ms(1_000)).await;
        assert!(desk.lines.borrow().is_empty() && desk.news.borrow().is_empty() && desk.ordered.borrow().is_empty());
        given.set(goes_whole(&keeper, words)).unwrap();
        meanwhile().await;
    };
    let work = stage.hand.whole(&mut stage.mind, order, Some(&request), true, &given);
    // The clock stands still, so without a limit one that never ends would hold up all others.
    let both = timeout(Duration::from_secs(60), join(work, they_finish)).await;
    both.expect("it ends").0
}

async fn nothing() {}

/// The same without a list.
async fn without(stage: &mut Stage, words: &str, order: Option<Order>) -> Option<News> {
    let (request, sure) = (asks(&mut stage.mind, words), SetOnce::new());
    let they_finish = async {
        sleep(ms(1_000)).await;
        sure.set(()).unwrap();
    };
    let work = stage.mind.carry_out(order, Some(&request), true, &sure);
    join(work, they_finish).await.0
}

/// What the computer does of it by itself.
#[derive(Clone)]
enum ByItself {
    Order(Ordered),
    /// They name a control.
    Named(Ordered),
    /// Their words begin with something that needs no model.
    First(&'static str),
    Nothing,
}

impl ByItself {
    fn on(self, stage: &Stage) -> Option<Order> {
        let desk = &stage.world.desk;
        match self {
            ByItself::Order(came) => {
                return Some(Order {
                    is_harmless: false,
                    acts: true,
                    run: Box::pin(async move { came }),
                });
            }
            ByItself::Named(came) => desk.names.borrow_mut().push_back(came),
            ByItself::First(line) => drop(desk.first.replace(Some(line.into()))),
            ByItself::Nothing => {}
        }
        None
    }
}

#[tokio::test(start_paused = true)]
async fn it_is_letter_by_letter_what_it_is_without_a_list() {
    let ran = || Ordered::Done("press tab (ok)".into());
    let unknown = Ordered::Unknown {
        why: "There is none.".into(),
        tried: Some("tab \"Mail\" (error: no_tab)".into()),
    };
    let waits = Ordered::Waits {
        why: "It is behind their windows.",
        told: "It is open behind this.",
    };
    let gone = || Script::from(ModelError::other("it is signed out"));
    let is_done = || Ended::Done("".into());
    let failed = || Ended::Failed("".into());
    for (by_itself, replies, how) in [
        (ByItself::Order(ran()), vec![], is_done()),
        (ByItself::Order(waits), vec![], is_done()),
        (ByItself::Order(Ordered::Nothing), vec![], is_done()),
        (ByItself::Order(Ordered::Failed("Not now.".into())), vec![], failed()),
        (
            ByItself::Order(unknown),
            vec!["press cmd+1\nDONE Here.".into()],
            is_done(),
        ),
        (ByItself::Named(ran()), vec![], is_done()),
        (
            ByItself::First("open \"Mail\""),
            vec!["press cmd+f\nDONE Here.".into()],
            is_done(),
        ),
        (
            ByItself::Nothing,
            vec!["One moment.\npress cmd+1".into(), "DONE At five.".into()],
            is_done(),
        ),
        (ByItself::Nothing, vec!["Which Ana?".into()], Ended::Asks("".into())),
        (
            ByItself::Nothing,
            vec!["plan \"Find it\" \"Read it\"\npress cmd+1\ntick\ntick\nDONE".into()],
            is_done(),
        ),
        (
            ByItself::Nothing,
            vec!["failed \"No bill.\" \"The mail\"".into()],
            failed(),
        ),
        (ByItself::Nothing, vec![gone()], failed()),
    ] {
        const WORDS: &str = "Find the bill of the train.";
        let (mut with, mut plain) = (Stage::new(replies.clone()), Stage::new(replies));
        let order = by_itself.clone().on(&with);
        let Whole::Ended(news) = whole(&mut with, WORDS, order, nothing).await else {
            panic!("nothing else was to do");
        };
        let order = by_itself.on(&plain);
        assert_eq!(news, without(&mut plain, WORDS, order).await);
        let seen = |stage: &Stage| {
            let asked: Vec<String> = (0..stage.model.turns()).map(|n| stage.model.prompt(n)).collect();
            let desk = &stage.world.desk;
            (
                asked,
                stage.pictures(),
                desk.lines.take(),
                desk.news.take(),
                desk.ordered.take(),
            )
        };
        assert_eq!(seen(&with), seen(&plain));
        let all = |stage: &mut Stage| stage.mind.history.next_message(true);
        assert_eq!(all(&mut with), all(&mut plain), "it leaves the same behind");
        assert_eq!(with.keeper.ended(), [(1, how)]);
        assert!(with.session.ran().iter().all(|line| line.starts_with("1: ")));
    }
}

/// They talk at that moment, so nobody shows it, and the list has the words.
#[tokio::test(start_paused = true)]
async fn what_ends_while_they_talk_again_is_for_the_list_to_tell() {
    let no = || Ended::Failed("Not now.".into());
    for (by_itself, reply, how) in [
        (ByItself::Order(Ordered::Failed("Not now.".into())), "", no()),
        (
            ByItself::Nothing,
            "press cmd+1\nDONE At five.",
            Ended::Done("At five.".into()),
        ),
        (ByItself::Nothing, "press cmd+1\nfailed \"Not now.\"", no()),
    ] {
        let mut stage = Stage::new([reply]);
        stage.world.desk.takes.set(ms(1_000));
        let keeper = stage.keeper.clone();
        let order = by_itself.on(&stage).map(|order| Order {
            run: Box::pin(async {
                sleep(ms(1_000)).await;
                order.run.await
            }),
            ..order
        });
        let talks = async || {
            sleep(ms(500)).await;
            keeper.changes(|list| list.talks());
        };
        let ended = whole(&mut stage, "Find the bill.", order, talks).await;
        assert!(matches!(ended, Whole::Ended(None)));
        assert_eq!((stage.told(), stage.keeper.ended()), (vec![], vec![(1, how)]));
    }
}

#[tokio::test(start_paused = true)]
async fn what_can_begin_before_they_have_finished_takes_its_place() {
    let mut stage = Stage::new(["press cmd+9\nDONE Both.", "press cmd+1\nDONE"]);
    let request = asks(&mut stage.mind, "Open the mail.");
    let keeper = stage.keeper.clone();
    keeper.hears("Open the mail.");
    let more = async {
        sleep(ms(1_000)).await;
        keeper.says(
            "Find the bill.",
            [now(1, "open the mail"), at_the_end(2, "pay the bill")],
        );
    };
    let given = SetOnce::new();
    let work = stage.hand.whole(&mut stage.mind, None, Some(&request), true, &given);
    let both = timeout(Duration::from_secs(60), join(work, more)).await;
    assert!(matches!(both, Ok((Whole::Overtaken, ()))));
    assert_eq!((stage.session.ran(), stage.told()), (vec![], vec![]));
    stage.works(a_while()).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+1"]);
    assert_eq!(
        stage.model.prompt(1),
        format!(
            "[Dardo note] The user was still talking: what you were told last was only the start, and nothing has run \
             for it.\n\n[the user said] Open the mail. Find the bill.\n[they speak English]\n\n{}\n\n{KNOWN}",
            first_note("open the mail")
        )
    );
    assert_eq!(stage.keeper.ended(), [done(1, "")]);
}

/// The Director may be as quick as they are.
#[tokio::test(start_paused = true)]
async fn when_both_are_there_at_once_all_their_words_come_first() {
    let mut stage = Stage::new(["press cmd+1\nDONE Here.", "press cmd+2\nDONE"]);
    let keeper = stage.keeper.clone();
    let at_once = async || keeper.says("And the notes.", [now(2, "open the notes")]);
    let ended = whole(&mut stage, "Open the mail.", None, at_once).await;
    assert!(matches!(ended, Whole::Ended(None)));
    assert_eq!(
        (stage.session.ran(), stage.keeper.states()),
        (vec!["1: press cmd+1".into()], vec!["done", "now"])
    );
    stage.works(a_while()).await;
    assert_eq!(stage.session.ran(), ["2: press cmd+2"]);
    // The first part of an order, and not all that they said in it.
    let told = stage.model.prompt(1);
    let note = first_note("open the notes");
    assert!(
        told.contains(&format!("[the user said] And the notes.\n\n{note}\n\n")),
        "{told}"
    );
}

/// They had finished, and talk again before the line that sends.
#[tokio::test(start_paused = true)]
async fn a_line_of_it_waits_as_any_other() {
    const WORDS: &str = "Write to Ana and send it.";
    let eva = vec![change(1, "write to Eva and send it")];
    for (says, lines, is_done) in [
        ("Now.", vec![], true),
        ("Play some music.", vec![now(2, "play some music")], false),
        ("No, to Eva.", eva, false),
    ] {
        let mut stage = Stage::new([
            "press cmd+n\npress enter\nDONE Sent.",
            "press cmd+2\nDONE",
            "press enter\nDONE Sent.",
        ]);
        stage.world.desk.takes.set(ms(1_000));
        stage.session.sends("press enter");
        let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
        let is_changed = lines.iter().any(|line| matches!(line, Line::Change(..)));
        let more = async || {
            sleep(ms(500)).await;
            keeper.says("Ah.", []);
            a_while().await;
            assert_eq!(
                (session.ran(), keeper.ended()),
                (vec!["1: press cmd+n".into()], vec![held(1, Why::Sends)])
            );
            keeper.says(says, lines);
            if !is_done {
                a_while().await;
            }
            keeper.finishes();
        };
        let ended = whole(&mut stage, WORDS, None, more).await;
        if is_done {
            assert!(matches!(ended, Whole::Ended(None)));
            assert_eq!(
                (stage.model.turns(), stage.session.ran()),
                (1, vec!["1: press enter".into()])
            );
            continue;
        }
        assert!(matches!(ended, Whole::Overtaken) && stage.session.ran().is_empty());
        stage.works(sleep(ms(20_000))).await;
        let told = stage.model.prompt(1);
        if is_changed {
            // It has all their words, so it hears what they say, and not what the Director makes of that.
            let why = "press enter (not run: they want it another way)\n\n";
            assert!(told.contains(&format!("{why}[the user said] {says}\n\n")), "{told}");
        } else {
            assert!(
                told.contains("press enter (not run: it waits until they have finished)\n\n"),
                "{told}"
            );
            // It has heard all of it, and has done a part of that.
            let all =
                "[Dardo note] They have finished. All that they said is yours now: do what of it is not done yet.";
            let again = stage.model.prompt(2);
            assert!(again.contains(all) && !again.contains("[the user said]"), "{again}");
            assert_eq!(stage.session.ran(), ["2: press cmd+2", "1: press enter"]);
        }
    }
}

/// The gate lets it go only at the end, and nothing of it ran.
#[tokio::test(start_paused = true)]
async fn an_order_that_has_to_wait_comes_again() {
    let mut stage = Stage::new(["DONE"]);
    let order = ByItself::Order(Ordered::AfterTheEnd(Why::Sends)).on(&stage);
    let ended = whole(&mut stage, "Send it.", order, nothing).await;
    assert!(matches!(ended, Whole::Overtaken));
    assert_eq!(
        (stage.told(), stage.keeper.ended()),
        (vec![], vec![held(1, Why::Sends)])
    );
    stage
        .world
        .desk
        .orders
        .borrow_mut()
        .push_back(Ordered::Done("press enter (ok)".into()));
    stage.works(a_while()).await;
    assert_eq!((stage.model.turns(), stage.keeper.ended()), (0, vec![done(1, "")]));
    let told = stage.mind.history.next_message(true);
    assert_eq!(told.matches("Send it.").count(), 1, "they said it once: {told}");
}

#[tokio::test(start_paused = true)]
async fn before_they_have_finished_it_has_nothing_that_could_go_back() {
    for is_given in [false, true] {
        let mut stage = Stage::new(["press cmd+1\npress cmd+2\nDONE"]);
        stage.world.desk.takes.set(ms(1_000));
        let request = asks(&mut stage.mind, "Open the mail.");
        stage.keeper.hears("Open the mail.");
        let given = SetOnce::new();
        if is_given {
            given.set(goes_whole(&stage.keeper, "Open the mail.")).unwrap();
        }
        let work = stage.hand.whole(&mut stage.mind, None, Some(&request), true, &given);
        assert!(timeout(ms(500), work).await.is_err());
        stage.hand.breaks_off(&mut stage.mind, "not run: the user stopped it");
        let ended = if is_given { vec![given_back(1)] } else { vec![] };
        assert_eq!(
            (stage.keeper.ended(), stage.session.ran().len()),
            (ended, usize::from(is_given))
        );
        // As whoever runs it does when nothing was given.
        stage.mind.take_back();
        assert!(!stage.mind.was_acting() && !stage.world.desk.is_acting());
    }
}
