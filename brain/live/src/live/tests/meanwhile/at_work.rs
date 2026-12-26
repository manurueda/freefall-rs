//! What they say while the hand is at something.

use super::*;

const TRAIN: &str = "then find the train";

/// The hand is at the first line of three seconds, and they talk on.
async fn at_the_mail<R: Into<Reply>>(
    said: &[&str],
    replies: impl IntoIterator<Item = R>,
    answers: impl IntoIterator<Item = Answer>,
) -> WithAList {
    let said = [&["open the mail"], said].concat();
    let call = WithAList::start(&said, replies, answers).await;
    call.world.desk.takes.set(Duration::from_secs(3));
    call.talks(600, 1_000).await;
    assert_eq!(call.ran(), ["press cmd+1"]);
    call
}

const BOTH: &str = "press cmd+1\npress cmd+2\nDONE Here.";

#[tokio::test(start_paused = true)]
async fn what_they_add_is_done_when_all_of_the_first_is() {
    plays(async {
        let replies = [BOTH, "press cmd+3\nDONE There."];
        let call = at_the_mail(&[TRAIN], replies, [writes([now(10, TRAIN)])]).await;
        call.talks(600, 1_000).await;
        assert!(call.world.desk.is_acting(), "the line goes on");
        call.hear(quiet(A_WHILE)).await;
        assert_eq!(call.ran(), ["press cmd+2", "press cmd+3"]);
        assert_eq!(call.told(), ["Here.", "There."]);
        let told = call.model.prompt(1);
        assert!(told.contains("press cmd+1 (ok)\npress cmd+2 (ok)"), "{told}");
        assert!(!told.contains("interrupted"), "{told}");
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn what_they_ask_is_answered_when_they_have_finished() {
    plays(async {
        let asks = Line::Ready(10, Step::Answer("what time is it".into()));
        let replies = ["press cmd+1\nDONE", "DONE Ten past nine."];
        let call = at_the_mail(&["and what time is it"], replies, [writes([asks])]).await;
        call.talks(600, 400).await;
        assert_eq!(call.told(), [""; 0]);
        call.hear(quiet(A_WHILE)).await;
        assert_eq!((call.told(), call.model.turns()), (vec!["Ten past nine.".into()], 2));
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// In the pause, before anybody knows whether they go on. What the model hears of it comes with their next words.
#[tokio::test(start_paused = true)]
async fn a_stop_ends_the_line_and_all_that_is_left() {
    for stop in ["stop", "Para.", "Para Dardo."] {
        plays(async {
            let replies = [BOTH, "DONE Three."];
            let call = at_the_mail(&[stop, "how late is it"], replies, []).await;
            call.talks(600, 200).await;
            assert!(!call.world.desk.is_acting(), "{stop}");
            call.hear(quiet(A_WHILE)).await;
            assert_eq!((call.ran(), call.world.desk.stops.get()), (vec![], 1), "{stop}");
            assert!(call.is_through(), "{stop}: {:?}", call.states());
            call.talks(600, 1_000).await;
            let told = call.model.prompt(1);
            for part in [
                "press cmd+1 (broken off: it may be done",
                "press cmd+2 (not run: the user said stop)",
                "Everything was stopped.",
                "[the user said] how late is it",
            ] {
                assert!(told.contains(part), "{part}: {told}");
            }
            assert_eq!(call.told(), ["Three."]);
        })
        .await;
    }
}

/// It is one only when nothing comes after it. What was broken off for it goes on.
#[tokio::test(start_paused = true)]
async fn a_stop_that_goes_on_is_none() {
    plays(async {
        let replies = [BOTH, "press cmd+2\nDONE Here.", "press nexttrack\nDONE"];
        let answers = [writes([now(10, "stop the music")])];
        let call = at_the_mail(&["stop", "stop the music"], replies, answers).await;
        call.talks(400, 200).await;
        assert!(!call.world.desk.is_acting());
        call.talks(600, A_WHILE).await;
        assert_eq!(call.world.desk.stops.get(), 0);
        assert_eq!(call.ran(), ["press cmd+2", "press nexttrack"]);
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_noise_and_words_for_somebody_else_change_nothing() {
    for said in ["(cough)", "Mm-hmm.", "", "yes, I am coming"] {
        plays(async {
            let call = at_the_mail(&[said], [BOTH], [writes([Line::Done])]).await;
            call.talks(600, A_WHILE).await;
            assert_eq!(call.ran(), ["press cmd+2"], "{said}");
            assert_eq!((call.told(), call.model.turns()), (vec!["Here.".into()], 1), "{said}");
            assert!(call.is_through(), "{said}: {:?}", call.states());
        })
        .await;
    }
}

/// A line waits for their yes, and more stands behind it on the list.
#[tokio::test(start_paused = true)]
async fn a_line_that_waits_gets_their_answer_and_the_list_goes_on_after_it() {
    for (says, answers, lines) in [
        ("yes", vec![Says::Yes], ["press cmd+2", "press cmd+3"].as_slice()),
        ("no, to Ben", vec![], &["press cmd+2", "press cmd+8", "press cmd+3"]),
        (
            "what does it cost?",
            vec![],
            &["press cmd+2", "press cmd+8", "press cmd+3"],
        ),
    ] {
        plays(async {
            let is_answer = !answers.is_empty();
            let more = if is_answer {
                vec![]
            } else {
                vec!["press cmd+8\nDONE To Ben."]
            };
            let replies = [vec![BOTH], more, vec!["press cmd+3\nDONE There."]].concat();
            let call = at_the_mail(&[TRAIN, says], replies, [writes([now(10, TRAIN)])]).await;
            call.talks(600, 700).await;
            let desk = &call.world.desk;
            desk.takes.set(Duration::from_secs(1));
            // The second line has begun, and asks when it comes to that.
            call.hear(quiet(1_400)).await;
            desk.ask("may I?");
            call.hear(quiet(1_600)).await;
            assert!(desk.is_acting() && call.model.turns() == 1);
            call.talks(600, A_WHILE).await;
            assert_eq!(desk.answers.take(), answers, "{says}");
            assert_eq!(call.ran(), lines, "{says}");
            if !is_answer {
                let told = call.model.prompt(1);
                assert!(told.contains(&format!("[the user said] {says}\n")), "{told}");
                assert!(told.contains(HELD_BACK) && !told.contains(TRAIN), "{told}");
            }
            assert!(call.is_through(), "{says}: {:?}", call.states());
        })
        .await;
    }
}

/// They say yes and click on the button, too. So the line has run before they say what else they want.
#[tokio::test(start_paused = true)]
async fn what_they_add_to_a_yes_is_for_the_list_once_the_line_has_run() {
    plays(async {
        let more = "yes, but change the date";
        let replies = ["press cmd+1\nDONE Sent.", "press cmd+2\nDONE There."];
        let answers = [writes([now(10, "change the date")])];
        let call = WithAList::start(&["write to Ana", "yes", more], replies, answers).await;
        call.world.desk.ask("may I?");
        call.talks(600, 1_000).await;
        call.talks(400, 200).await;
        call.world.desk.asks.take();
        call.hear(quiet(200)).await;
        assert_eq!((call.ran(), call.told()), (vec!["press cmd+1".into()], vec![]));
        call.talks(600, A_WHILE).await;
        assert_eq!(call.ran(), ["press cmd+2"]);
        assert_eq!(call.model.turns(), 2);
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// It asks while they talk, so they hear that when they have finished. What they said meanwhile is no answer to it, and
/// waits behind it. What they say then is one, and goes to the model as it is.
#[tokio::test(start_paused = true)]
async fn the_answer_to_a_question_of_the_model_goes_to_it_as_it_is() {
    plays(async {
        let said = ["show me the mail of Ana", TRAIN, "the one from work"];
        let replies = [
            "press cmd+1\nDONE Which one?",
            "press cmd+2\nDONE",
            "press cmd+3\nDONE There.",
        ];
        let call = WithAList::start(&said, replies, []).await;
        call.world.desk.takes.set(Duration::from_millis(800));
        call.talks(600, 1_000).await;
        call.talks(600, 300).await;
        assert_eq!(call.told(), [""; 0], "they talk");
        call.hear(quiet(5_000)).await;
        assert_eq!(call.told(), ["Which one?"], "once");
        assert_eq!((call.ran(), call.model.turns()), (vec!["press cmd+1".into()], 1));
        call.talks(600, A_WHILE).await;
        let told = call.model.prompt(1);
        assert!(told.contains("[the user said] the one from work\n"), "{told}");
        assert!(!told.contains(TRAIN), "{told}");
        assert_eq!(call.ran(), ["press cmd+2", "press cmd+3"]);
        assert_eq!((call.told(), call.model.turns()), (vec!["There.".into()], 3));
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// When it has only asked, nobody has seen anything of that answer, and the model gets all their words anew.
#[tokio::test(start_paused = true)]
async fn a_question_that_nobody_has_seen_is_asked_again_with_all_their_words() {
    plays(async {
        let replies = [after(1_500, "Which Ana?"), "press cmd+2\nDONE Which Ana?".into()];
        let call = WithAList::start(&["write to Ana", TRAIN], replies, [writes([Line::Wait])]).await;
        call.talks(600, 1_000).await;
        call.talks(600, A_WHILE).await;
        let told = call.model.prompt(1);
        assert!(
            told.contains(&format!("[the user said] write to Ana {TRAIN}\n")),
            "{told}"
        );
        assert_eq!((call.told(), call.model.turns()), (vec!["Which Ana?".into()], 2));
        assert_eq!(call.ran(), ["press cmd+2"]);
        assert_eq!(call.world.desk.through.get(), 1);
    })
    .await;
}

/// With one sentence alone it is as without a list, and the conversation rests while the question is open.
#[tokio::test(start_paused = true)]
async fn it_is_through_with_them_when_only_a_question_is_left() {
    plays(async {
        let call = WithAList::start(&["write to Ana"], ["Which Ana?"], []).await;
        call.talks(600, 2_000).await;
        assert_eq!(
            (call.told(), call.world.desk.through.get()),
            (vec!["Which Ana?".into()], 1)
        );
        assert!(call.live.is_at_work(), "for whoever types it");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn what_ended_while_they_talked_is_told_once_and_in_its_order() {
    plays(async {
        let replies = [
            "press cmd+1\nDONE Here.",
            "press cmd+2\nDONE There.",
            "press cmd+3\nDONE Loud.",
        ];
        let answers = [writes([now(10, TRAIN)]), writes([now(11, "play the radio")])];
        let call = at_the_mail(&[TRAIN, "and play the radio"], replies, answers).await;
        call.world.desk.takes.set(Duration::ZERO);
        call.talks(600, 440).await;
        // The first line is over by now, and so is the second entry before they have finished.
        call.talks(2_400, 440).await;
        assert_eq!(call.told(), [""; 0]);
        call.hear(quiet(A_WHILE)).await;
        assert_eq!(call.told(), ["Here. There. Loud."]);
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}
