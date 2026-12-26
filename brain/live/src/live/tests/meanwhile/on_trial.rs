//! They had finished, as it seemed, all their words went to the model as one question, and now they go on.

use dardo_gate::early::Why;

use super::*;
use crate::desk::Ordered;

const MAIL: &str = "open the mail and send it";
const TRAIN: &str = "then find the train";

/// Its first line runs while they talk. What sends is tried, and goes out when they have finished.
#[tokio::test(start_paused = true)]
async fn what_has_begun_goes_on_and_what_sends_waits_for_the_end() {
    plays(async {
        let replies = ["press cmd+1\npress enter\nDONE Sent.", "press cmd+2\nDONE Here it is."];
        let call = WithAList::start(&[MAIL, TRAIN], replies, [writes([now(10, TRAIN)])]).await;
        let desk = &call.world.desk;
        desk.takes.set(Duration::from_millis(800));
        sends_after(desk, 1);
        call.talks(600, 1_000).await;
        call.talks(600, 200).await;
        assert_eq!(call.ran(), ["press cmd+1", "press enter"], "while they talk");
        call.hear(quiet(200)).await;
        assert_eq!((call.ran(), call.told()), (vec![], vec![]), "it only waits");
        call.hear(quiet(A_WHILE)).await;
        assert_eq!(call.ran(), ["press enter", "press cmd+2"]);
        assert_eq!(call.told(), ["Sent.", "Here it is."]);
        assert_eq!(call.model.turns(), 2, "one question for each");
        let told = call.model.prompt(1);
        assert!(told.contains(TRAIN) && !told.contains(MAIL), "{told}");
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// "No, not to Ana", and the speech model had failed. Nobody knows that, so the line waits until they say it again.
#[tokio::test(start_paused = true)]
async fn what_waits_for_the_end_does_so_too_when_nobody_understood_it() {
    plays(async {
        let said = [Ok(MAIL.into()), Err(SpeechError::Status(500)), Ok("send it".into())];
        let replies = ["press cmd+1\npress enter\nDONE Sent."];
        let call = WithAList::with(ScriptedRecognizer::new(said), replies, Rc::default()).await;
        let desk = &call.world.desk;
        desk.takes.set(Duration::from_millis(800));
        sends_after(desk, 1);
        call.talks(600, 1_000).await;
        call.talks(600, A_WHILE).await;
        assert_eq!(call.ran(), ["press cmd+1", "press enter"], "it is only tried");
        assert!(!call.told().contains(&"Sent.".to_owned()));
        call.talks(600, A_WHILE).await;
        assert_eq!(call.ran(), ["press enter"]);
        assert_eq!((call.told(), call.model.turns()), (vec!["Sent.".to_owned()], 1));
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// As without a list, only that this happens when they have said more, and not with the first sound of it.
#[tokio::test(start_paused = true)]
async fn when_nothing_has_come_of_it_all_their_words_are_one_question() {
    let said = ["open the mail", TRAIN];
    let replies = || {
        [
            after(3_000, "press cmd+1\nDONE One."),
            Reply::from("press cmd+2\nDONE Both."),
        ]
    };
    let ever = async {
        let call = Call::start(ok(&said), replies()).await;
        for silent in [1_000, 3_000] {
            call.hear(speech(600)).await;
            call.hear(quiet(silent)).await;
        }
        call.model.prompt(1)
    };
    let ever = LocalSet::new().run_until(ever).await;
    for answer in [writes([Line::Wait]), writes([Line::Done]), Answer::Never, Answer::Fails] {
        plays(async {
            let call = WithAList::start(&said, replies(), [answer]).await;
            call.talks(600, 1_000).await;
            call.talks(600, A_WHILE).await;
            assert_eq!(call.model.turns(), 2);
            assert_eq!(call.model.prompt(1), ever);
            assert_eq!(
                (call.ran(), call.told()),
                (vec!["press cmd+2".into()], vec!["Both.".into()])
            );
            assert!(call.is_through(), "{:?}", call.states());
        })
        .await;
    }
}

/// "Send it." and half a second later "to Ana". Nothing went out for the first, which needs no model.
#[tokio::test(start_paused = true)]
async fn what_only_waits_is_one_question_with_what_they_add() {
    for (more, ran, asked) in [("to Ana", vec!["press cmd+1"], 1), ("(cough)", vec![], 0)] {
        plays(async {
            let call = WithAList::start(&["send it", more], ["press cmd+1\nDONE Sent."], []).await;
            let desk = &call.world.desk;
            desk.finds_in.set(Duration::from_millis(700));
            desk.names.borrow_mut().extend([Ordered::AfterTheEnd(Why::Sends)]);
            call.talks(600, 600).await;
            call.talks(600, 60).await;
            assert_eq!((call.told(), call.model.turns()), (vec![], 0), "it waits");
            // After a cough it is the same one again.
            if asked == 0 {
                desk.names
                    .borrow_mut()
                    .extend([Ordered::Done("press enter (ok)".into())]);
            }
            call.hear(quiet(A_WHILE)).await;
            assert_eq!(call.ran(), ran, "{more}");
            assert_eq!(call.model.turns(), asked, "{more}");
            if asked == 1 {
                let told = call.model.prompt(0);
                assert!(told.contains("[the user said] send it to Ana\n"), "{told}");
            }
            assert!(call.is_through(), "{more}: {:?}", call.states());
        })
        .await;
    }
}

/// The Director says that it may begin, so nobody has to know what else they want.
#[tokio::test(start_paused = true)]
async fn what_stands_by_itself_is_kept_and_the_next_ones_are_done_after_it() {
    plays(async {
        let said = ["open the mail", TRAIN, "and book a seat"];
        let replies = [
            after(3_000, "press cmd+1\nDONE"),
            "press cmd+2\nDONE".into(),
            "press cmd+3\nDONE Booked.".into(),
        ];
        let answers = [
            writes([now(10, "open the mail")]),
            writes([now(11, TRAIN)]),
            writes([now(12, "book a seat")]),
        ];
        let call = WithAList::start(&said, replies, answers).await;
        call.talks(600, 1_000).await;
        call.talks(600, 1_000).await;
        assert_eq!((call.ran(), call.model.turns()), (vec![], 1), "it is kept");
        call.hear(speech(600)).await;
        assert_eq!(call.ran(), ["press cmd+1", "press cmd+2"], "while they say the third");
        call.hear(quiet(A_WHILE)).await;
        assert_eq!(call.ran(), ["press cmd+3"]);
        assert_eq!((call.told(), call.model.turns()), (vec!["Booked.".into()], 3));
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// However soon the model answers, and whatever the Director says of the first one.
#[tokio::test(start_paused = true)]
async fn four_sentences_are_done_once_each_and_in_their_order() {
    let said = ["open the mail", TRAIN, "show me the map", "and play the radio"];
    for (first, by_itself) in [(0, true), (0, false), (900, true), (3_000, true), (3_000, false)] {
        plays(async {
            let replies = (1..=6).map(|n| after(if n == 1 { first } else { 0 }, &format!("press cmd+{n}\nDONE")));
            let step = |n: usize| writes([now(10 + n as Id, said[n])]);
            // Of the first one it is asked only while nothing has come of it.
            let mut answers = vec![step(1), step(2), step(3)];
            if first > 0 {
                answers.insert(0, if by_itself { step(0) } else { writes([Line::Wait]) });
            }
            let call = WithAList::start(&said, replies, answers).await;
            for _ in 0..3 {
                call.talks(600, 1_000).await;
            }
            call.talks(600, A_WHILE).await;
            let ran = call.ran();
            assert!(ran.is_sorted() && ran.len() <= said.len(), "{ran:?}");
            assert_eq!(ran.iter().collect::<std::collections::BTreeSet<_>>().len(), ran.len());
            let asked: String = (0..call.model.turns()).map(|n| call.model.prompt(n)).collect();
            assert!(said.iter().all(|words| asked.contains(words)), "{asked}");
            assert!(call.is_through(), "{first} {by_itself}: {:?}", call.states());
        })
        .await;
    }
}

/// It takes nothing back, and what waited goes out when they are silent again.
#[tokio::test(start_paused = true)]
async fn a_cough_changes_nothing() {
    for noise in ["(cough)", "Mm-hmm."] {
        plays(async {
            let reply = after(3_000, "press cmd+1\nDONE Here.");
            let call = WithAList::start(&["open the mail", noise], [reply], []).await;
            call.talks(600, 1_000).await;
            call.talks(300, 600).await;
            assert_eq!((call.ran(), call.model.turns()), (vec![], 1), "{noise}");
            call.hear(quiet(A_WHILE)).await;
            assert_eq!(
                (call.ran(), call.model.turns()),
                (vec!["press cmd+1".into()], 1),
                "{noise}"
            );
            assert_eq!(call.told(), ["Here."]);
            assert!(call.is_through() && call.director.asked.borrow().len() <= 1);

            let reply = "press cmd+1\npress enter\nDONE Sent.";
            let call = WithAList::start(&[MAIL, noise], [reply], []).await;
            call.world.desk.takes.set(Duration::from_millis(800));
            sends_after(&call.world.desk, 1);
            call.talks(600, 1_000).await;
            // The first line runs, and that the next one has to wait is known at once.
            call.world.desk.takes.set(Duration::ZERO);
            call.talks(400, 440).await;
            assert_eq!(call.ran(), ["press cmd+1", "press enter"], "{noise}");
            call.hear(quiet(120)).await;
            assert_eq!(call.ran(), ["press enter"], "{noise}: half a second after it");
            call.hear(quiet(A_WHILE)).await;
            assert_eq!((call.told(), call.model.turns()), (vec!["Sent.".into()], 1));
        })
        .await;
    }
}

/// Two of three pauses are in the middle of a sentence, and a question for each would only be thrown away.
#[tokio::test(start_paused = true)]
async fn in_the_middle_of_a_sentence_no_question_goes_out_at_once() {
    for (silent, turns) in [(220, 1), (400, 2)] {
        plays(async {
            let said = ["open the mail", "and then find the", "and then find the train"];
            let replies = [after(30_000, PRESS), after(30_000, PRESS), Reply::from(PRESS)];
            let call = WithAList::start(&said, replies, []).await;
            call.talks(600, 1_000).await;
            call.talks(600, silent).await;
            assert_eq!(call.model.turns(), turns, "after {silent} ms");
            call.talks(600, A_WHILE).await;
            assert_eq!(call.model.turns(), turns + 1);
            let told = call.model.prompt(turns);
            assert!(
                told.contains("[the user said] open the mail and then find the train\n"),
                "{told}"
            );
        })
        .await;
    }
}
