//! Half a second of silence, and their words count. Then they go on. As long as nothing has come of the answer, it can
//! still be as if nobody had asked.

use super::whole::asks;
use super::*;
use crate::mind::INTERRUPTED;

const MAIL: &str = "Open the mail.";
const NOTES: &str = "And the notes.";
const BOTH: &str = "Open the mail. And the notes.";
const ONLY_A_START: &str = "[Dardo note] The user was still talking: what you were told last was only the start, and \
                            nothing has run for it.";
const WHY: &str = "not run: the user stopped it";

/// They say these sentences, the last one just now, and all of them are one question. After half a second it counts, and
/// they may go on right then. What the hand answers, if it is through before `play` is, which begins at that moment.
async fn asked(
    stage: &mut Stage,
    order: Option<Order>,
    said: &[&str],
    goes_on: bool,
    play: impl Future<Output = ()>,
) -> Option<Whole> {
    let words = said.join(" ");
    let request = asks(&mut stage.mind, &words);
    stage.keeper.hears(said.last().expect("they say something"));
    let (keeper, given) = (stage.keeper.clone(), SetOnce::new());
    let they_talk = async {
        sleep(ms(500)).await;
        given.set(goes_whole(&keeper, &words)).unwrap();
        if goes_on {
            keeper.changes(|list| list.talks());
        }
        play.await;
    };
    let work = stage.hand.whole(&mut stage.mind, order, Some(&request), true, &given);
    unless(they_talk, work).await.ok()
}

/// In which they do not get far, and the model writes nothing new.
async fn a_moment() {
    sleep(ms(400)).await;
}

/// The list hears of it from whoever runs the hand, which says nothing of it.
fn not_yet(stage: &Stage, id: Id) {
    stage.keeper.changes(|list| list.not_yet(id));
}

/// The usual beginning of an order.
#[tokio::test(start_paused = true)]
async fn what_does_no_harm_runs_while_they_go_on_and_what_sends_once_they_have_finished() {
    for goes_on in [true, false] {
        let mut stage = Stage::new(["press cmd+n\npress enter\nDONE Sent."]);
        stage.session.sends("press enter");
        let (keeper, session, desk) = (stage.keeper.clone(), stage.session.clone(), stage.world.desk.clone());
        let play = async {
            assert!(session.ran().is_empty(), "nothing runs before it counts");
            a_while().await;
            if goes_on {
                assert_eq!(
                    (session.ran(), keeper.ended()),
                    (vec!["1: press cmd+n".into()], vec![held(1, Why::Sends)])
                );
                assert_eq!((keeper.states(), desk.news.take()), (vec!["ready"], vec![]));
                keeper.finishes();
                a_while().await;
            }
        };
        let whole = asked(&mut stage, None, &["Write to Ana and send it."], goes_on, play).await;
        assert!(matches!(whole, Some(Whole::Ended(None))), "{goes_on}");
        let (ran, waits) = match goes_on {
            true => (vec!["1: press enter"], vec![true, false]),
            false => (vec!["1: press cmd+n", "1: press enter"], vec![]),
        };
        assert_eq!(stage.session.ran(), ran);
        assert_eq!(stage.session.waits.take(), waits);
        assert_eq!(
            (stage.keeper.ended(), stage.told(), stage.model.turns()),
            (vec![done(1, "")], vec![says("Sent.")], 1)
        );
    }
}

/// As it is without a list, where their first sound takes the question back: what the model reads after that.
async fn today(reply: Script) -> String {
    let mut stage = Stage::new([reply, "DONE".into()]);
    let (request, sure) = (asks(&mut stage.mind, MAIL), SetOnce::new());
    let work = stage.mind.carry_out(None, Some(&request), true, &sure);
    assert!(timeout(ms(400), work).await.is_err());
    stage.mind.take_back();
    let (request, sure) = (asks(&mut stage.mind, BOTH), SetOnce::new_with(Some(())));
    stage.mind.carry_out(None, Some(&request), true, &sure).await;
    stage.model.prompt(1)
}

/// Whatever the model was at by then: they have seen nothing of it.
#[tokio::test(start_paused = true)]
async fn what_nothing_came_of_is_as_if_nobody_had_asked() {
    for (reply, how) in [
        // It is dropped where it is.
        (after(ms(5_000), "press cmd+1\nDONE"), None),
        (slowly(&["One moment.\n", "press cmd+1\nDONE"]), None),
        // It ends by itself while they talk.
        ("Which mail?".into(), Some(Ended::Asks("Which mail?".into()))),
        ("DONE At five.".into(), Some(Ended::Done("At five.".into()))),
        (
            "failed \"I see no mail.\"".into(),
            Some(Ended::Failed("I see no mail.".into())),
        ),
        ("SILENT".into(), Some(Ended::Done("".into()))),
        (
            ModelError::other("it is signed out").into(),
            Some(Ended::Failed("The model failed: it is signed out".into())),
        ),
    ] {
        let mut stage = Stage::new([reply.clone(), "press cmd+2\nDONE Both.".into()]);
        let whole = asked(&mut stage, None, &[MAIL], true, a_moment()).await;
        assert_eq!(matches!(whole, Some(Whole::Ended(None))), how.is_some(), "{reply:?}");
        let ended: Vec<_> = how.into_iter().map(|how| (1, how)).collect();
        assert_eq!(
            (stage.keeper.ended(), stage.hand.has_begun().get()),
            (ended, false),
            "{reply:?}"
        );

        stage.hand.takes_back(&mut stage.mind);
        assert_eq!(
            (stage.keeper.ended(), stage.told(), stage.session.now.get()),
            (vec![], vec![], None),
            "the list hears nothing of it: {reply:?}"
        );
        not_yet(&stage, 1);
        let whole = asked(&mut stage, None, &[MAIL, NOTES], false, a_while()).await;
        assert!(matches!(whole, Some(Whole::Ended(None))));
        let told =
            format!("{ONLY_A_START} This is all of it.\n\n[the user said] {BOTH}\n[they speak English]\n\n{KNOWN}");
        assert_eq!(stage.model.prompt(1), told, "{reply:?}");
        assert_eq!(told, today(reply).await);
        assert_eq!(
            (stage.session.ran(), stage.told()),
            (vec!["2: press cmd+2".into()], vec![says("Both.")])
        );
    }
}

/// They may want something else by then, and the model reads no word of the first one again.
#[tokio::test(start_paused = true)]
async fn the_next_question_has_nothing_of_the_one_that_was_taken_back() {
    for reply in [after(ms(5_000), "press cmd+1\nDONE"), "Which mail?".into()] {
        let mut stage = Stage::new([reply, "DONE".into()]);
        asked(&mut stage, None, &[MAIL], true, a_moment()).await;
        stage.hand.takes_back(&mut stage.mind);
        not_yet(&stage, 1);
        asked(&mut stage, None, &["Show me the map."], false, a_while()).await;
        assert_eq!(
            stage.model.prompt(1),
            format!(
                "{ONLY_A_START} This is all of it.\n\n[the user said] Show me the map.\n[they speak English]\n\n{KNOWN}"
            )
        );
    }
}

/// Also when the order comes part by part from then on.
#[tokio::test(start_paused = true)]
async fn what_was_taken_back_is_told_once_more_and_once() {
    let mut stage = Stage::new([
        "Which mail?",
        "press cmd+1\ntick 2\npress cmd+2\ntick 3\nDONE",
        "press cmd+3\nDONE",
    ]);
    asked(&mut stage, None, &[MAIL], true, a_moment()).await;
    stage.hand.takes_back(&mut stage.mind);
    not_yet(&stage, 1);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says(NOTES, [now(2, "open the mail"), now(3, "open the notes")]);
        a_while().await;
        keeper.says("Find the bill.", [now(4, "find the bill")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        stage.model.prompt(1),
        format!(
            "{ONLY_A_START}\n\n[the user said] {BOTH}\n[they speak English]\n\n[Dardo note] They are still talking. Your \
             next parts, in this order, all in one reply: 2. \"open the mail\" 3. \"open the notes\". After the last \
             command of a part cross it off by its number: tick 2.\n\n{KNOWN}"
        )
    );
    assert_eq!(
        stage.model.prompt(2),
        format!(
            "[what came of your commands]\npress cmd+1 (ok)\npress cmd+2 (ok)\n\n[the user said] Find the bill.\n\n[Dardo \
             note] They are still talking. Your next part: \"find the bill\"\n\n{KNOWN}"
        )
    );
}

/// The hand works on when it has ended. As long as there is nothing to do, they may still only go on.
#[tokio::test(start_paused = true)]
async fn it_counts_from_the_next_thing_that_the_hand_does() {
    for does_more in [false, true] {
        let mut stage = Stage::new(["DONE At five.", "press cmd+2\nDONE"]);
        asked(&mut stage, None, &[MAIL], true, a_moment()).await;
        let keeper = stage.keeper.clone();
        let play = async {
            a_while().await;
            if does_more {
                keeper.says(NOTES, [now(2, "open the notes")]);
                a_while().await;
            }
        };
        stage.works(play).await;
        stage.keeper.ended();
        stage.hand.takes_back(&mut stage.mind);
        assert_eq!((stage.keeper.ended(), stage.session.now.get()), (vec![], None));
        let told = stage.mind.history.next_message(true);
        match does_more {
            true => assert!(told.contains(MAIL) && told.contains(NOTES) && told.contains("press cmd+2 (ok)")),
            false => assert_eq!(told, ""),
        }
    }
}

/// So does what comes after it, whatever becomes of that.
#[tokio::test(start_paused = true)]
async fn it_counts_when_they_say_something_to_the_model_or_ask_the_next_thing() {
    let mut stage = Stage::new(["SILENT", "Which map?"]);
    asked(&mut stage, None, &[MAIL], false, a_while()).await;
    assert_eq!(stage.hand.listens(&mut stage.mind, false), None);
    stage.hand.takes_back(&mut stage.mind);
    assert!(stage.mind.history.next_message(true).contains(MAIL));

    let mut stage = Stage::new(["SILENT", "Which map?"]);
    asked(&mut stage, None, &[MAIL], false, a_while()).await;
    asked(&mut stage, None, &["Open the map."], true, a_moment()).await;
    stage.hand.takes_back(&mut stage.mind);
    let told = stage.mind.history.next_message(true);
    assert!(told.contains(MAIL) && !told.contains("map"), "{told}");
}

/// Nobody has seen the second question, so what they say next is still about the first one.
#[tokio::test(start_paused = true)]
async fn what_the_model_had_asked_them_before_is_open_again() {
    let mut stage = Stage::new(["Which Ana?", "Shall I write it now?"]);
    asked(&mut stage, None, &["Write to Ana."], false, a_while()).await;
    assert_eq!(stage.told(), [says("Which Ana?")]);
    asked(&mut stage, None, &["The one from work."], true, a_moment()).await;
    assert!(!stage.mind.history.asks);
    stage.hand.takes_back(&mut stage.mind);
    assert!(stage.mind.history.asks && stage.mind.done.is_none());
    assert!(stage.mind.history.next_message(true).contains("Which Ana?"));
}

/// "Send it", and then "to Ana": nothing went out, so it is one question with the rest.
#[tokio::test(start_paused = true)]
async fn a_first_line_that_only_waits_is_nothing_that_came_of_it() {
    let mut stage = Stage::new(["press enter\nDONE Sent.", "press enter\nDONE Sent."]);
    stage.session.sends("press enter");
    assert!(
        asked(&mut stage, None, &["Send it."], true, a_while()).await.is_none(),
        "it waits"
    );
    assert_eq!(
        (stage.keeper.ended(), stage.hand.has_begun().get()),
        (vec![held(1, Why::Sends)], false)
    );
    stage.hand.takes_back(&mut stage.mind);
    assert!(stage.keeper.ended().is_empty() && !stage.world.desk.is_acting());
    not_yet(&stage, 1);
    asked(&mut stage, None, &["Send it.", "To Ana."], false, a_while()).await;
    assert_eq!(stage.session.ran(), ["2: press enter"]);
    let told = stage.model.prompt(1);
    let all = "This is all of it.\n\n[the user said] Send it. To Ana.\n[they speak English]\n\n";
    assert!(told.contains(all) && !told.contains("not run"), "{told}");
}

/// The same when it needs no model. The hand waits for the end with it, and has nothing to do until then.
#[tokio::test(start_paused = true)]
async fn an_order_that_only_waits_is_nothing_that_came_of_it() {
    let mut stage = Stage::new(["press enter\nDONE Sent."]);
    let order = Order {
        is_harmless: false,
        acts: true,
        run: Box::pin(async { Ordered::AfterTheEnd(Why::Sends) }),
    };
    let whole = asked(&mut stage, Some(order), &["Send it."], true, a_while()).await;
    assert!(matches!(whole, Some(Whole::Overtaken)) && !stage.hand.has_begun().get());
    stage.works(a_while()).await;
    assert_eq!(stage.keeper.ended(), [held(1, Why::Sends)]);
    stage.hand.takes_back(&mut stage.mind);
    not_yet(&stage, 1);
    asked(&mut stage, None, &["Send it.", "To Ana."], false, a_while()).await;
    assert_eq!(
        stage.reads(0),
        format!("[the user said] Send it. To Ana.\n[they speak English]\n\n{LOOK}")
    );
    assert_eq!(stage.session.ran(), ["2: press enter"]);
}

/// The model has to know of the line that ran, and the list how that ended.
#[tokio::test(start_paused = true)]
async fn what_has_begun_is_not_taken_back() {
    for (reply, how) in [
        // It is dropped behind that line, or it is through by then.
        (slowly(&["press cmd+1\n", "DONE"]), given_back(1)),
        ("press cmd+1\nDONE".into(), done(1, "")),
    ] {
        let mut stage = Stage::new([reply.clone(), "DONE".into()]);
        asked(&mut stage, None, &[MAIL], true, a_moment()).await;
        assert!(stage.hand.has_begun().get(), "{reply:?}");
        stage.hand.takes_back(&mut stage.mind);
        stage.hand.breaks_off(&mut stage.mind, WHY);
        assert_eq!(stage.keeper.ended(), [how], "{reply:?}");
        stage.keeper.changes(|list| list.stops());
        asked(&mut stage, None, &[NOTES], false, a_while()).await;
        assert_eq!(
            stage.model.prompt(1),
            format!("[what came of your commands]\npress cmd+1 (ok)\n\n[the user said] {NOTES}\n\n{KNOWN}"),
            "{reply:?}"
        );
    }
}

/// The model has written its line by then. If the hand did not know that it has their words, the entry would stay taken for
/// ever, and what is left of that reply would be mixed up with the next one.
#[tokio::test(start_paused = true)]
async fn words_that_count_at_the_moment_when_the_hand_is_dropped_are_in_its_hand() {
    let at_once = async || {
        let mut stage = Stage::new(["press cmd+1\nDONE One.", "press cmd+2\nDONE Two."]);
        assert!(asked(&mut stage, None, &[MAIL], true, async {}).await.is_none());
        assert_eq!((stage.session.now.get(), stage.keeper.ended()), (Some(1), vec![]));
        stage
    };
    let mut stage = at_once().await;
    stage.hand.takes_back(&mut stage.mind);
    assert_eq!((stage.session.now.get(), stage.keeper.ended()), (None, vec![]));
    not_yet(&stage, 1);
    asked(&mut stage, None, &[MAIL, NOTES], false, a_while()).await;
    let told = stage.model.prompt(1);
    assert!(told.starts_with(ONLY_A_START) && told.contains(BOTH), "{told}");
    assert_eq!(stage.session.ran(), ["2: press cmd+2"]);

    let mut stage = at_once().await;
    stage.hand.breaks_off(&mut stage.mind, WHY);
    assert_eq!(
        (stage.session.now.get(), stage.keeper.ended()),
        (None, vec![given_back(1)])
    );
    stage.keeper.changes(|list| list.stops());
    asked(&mut stage, None, &[NOTES], false, a_while()).await;
    assert_eq!(
        stage.model.prompt(1),
        format!("[what came of your commands]\npress cmd+1 ({WHY})\n\n[the user said] {NOTES}\n\n{KNOWN}")
    );
    assert_eq!(stage.session.ran(), ["2: press cmd+2"]);

    let mut stage = at_once().await;
    assert_eq!(stage.hand.listens(&mut stage.mind, false), Some(INTERRUPTED));
    assert_eq!(stage.keeper.ended(), [(1, Ended::Asks("".into()))]);
}

/// Whoever runs the hand may say so whenever they talk.
#[tokio::test(start_paused = true)]
async fn with_nothing_in_hand_none_of_the_calls_does_anything() {
    for has_worked in [false, true] {
        let mut seen = vec![];
        for is_called in [false, true] {
            let mut stage = Stage::new(["press cmd+1\nDONE At five."]);
            if has_worked {
                let keeper = stage.keeper.clone();
                let play = async {
                    keeper.says(MAIL, [now(1, "open the mail")]);
                    a_while().await;
                };
                stage.works(play).await;
            }
            if is_called {
                for asked in [true, false] {
                    assert_eq!(stage.hand.listens(&mut stage.mind, asked), None);
                    stage.hand.takes_back(&mut stage.mind);
                }
            }
            let begun = stage.hand.has_begun().get();
            assert_eq!(begun, has_worked);
            seen.push((
                stage.mind.history.next_message(true),
                stage.told(),
                stage.keeper.ended(),
                stage.keeper.states(),
                stage.session.now.get(),
            ));
        }
        assert_eq!(seen[0], seen[1]);
    }
}

/// It counts as soon as the hand begins with something else. When they take that back before the model has written a word,
/// it goes alone.
#[tokio::test(start_paused = true)]
async fn what_they_take_back_next_takes_nothing_else_with_it() {
    let mut stage = Stage::new(["DONE At five.".into(), after(ms(2_000), "press cmd+2\nDONE")]);
    asked(&mut stage, None, &[MAIL], true, a_moment()).await;
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says(NOTES, [now(2, "open the notes")]);
        sleep(ms(1_000)).await;
        keeper.says("No, leave them.", [Line::Undo(2)]);
        a_while().await;
    };
    stage.works(play).await;
    assert!(stage.session.ran().is_empty());
    let told = stage.mind.history.next_message(true);
    assert!(told.contains(MAIL) && !told.contains("notes"), "{told}");
}
