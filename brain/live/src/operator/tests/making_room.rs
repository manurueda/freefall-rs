//! A hand that only holds a line keeps the turn, and does nothing with it. Whoever acts for the session sees that, and
//! can have it.

use super::*;

const WRITE: &str = "write to Ana and send it";

/// The stage looks that no line is tried before the hand has said that it goes on.
#[tokio::test(start_paused = true)]
async fn whoever_acts_for_the_session_hears_that_the_hand_only_waits() {
    for (reply, waits) in [
        ("press cmd+n\npress enter\nDONE", vec![true]),
        // No line has begun, so it has no turn.
        ("task \"buy milk\"\nDONE", vec![]),
    ] {
        let mut stage = Stage::new([reply]);
        stage.session.sends("press enter");
        let (keeper, session, world) = (stage.keeper.clone(), stage.session.clone(), stage.world.clone());
        let play = async {
            keeper.says("Do that.", [now(1, "do that")]);
            a_while().await;
            assert_eq!(*session.waits.borrow(), waits, "{reply}");
            assert_eq!(world.desk.is_acting(), !waits.is_empty(), "{reply}");
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        let and_goes_on: Vec<bool> = waits.into_iter().flat_map(|waits| [waits, !waits]).collect();
        assert_eq!(stage.session.waits.take(), and_goes_on, "{reply}");
        assert_eq!(stage.keeper.states(), ["done"], "{reply}");
    }
}

/// The reply is closed as when they take the mouse, and the line is asked for again at the end.
#[tokio::test(start_paused = true)]
async fn a_line_that_is_only_held_goes_back_when_somebody_else_needs_the_turn() {
    let mut told = vec![];
    for is_a_click in [false, true] {
        let mut stage = Stage::new(["press cmd+n\npress enter\nDONE Sent.", "press enter\nDONE Sent."]);
        stage.session.sends("press enter");
        let (keeper, session, world) = (stage.keeper.clone(), stage.session.clone(), stage.world.clone());
        let play = async {
            keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
            a_while().await;
            assert!(world.desk.is_acting());
            if !is_a_click {
                session.wants_the_turn.set(true);
                sleep(2 * SOON).await;
            }
        };
        stage.works(play).await;
        if is_a_click {
            stage.hand.their_hands(&mut stage.mind);
        }
        assert!(!stage.world.desk.is_acting() && stage.session.now.get().is_none());
        assert_eq!(
            (stage.keeper.ended(), stage.keeper.states()),
            (vec![held(1, Why::Sends), given_back(1)], vec!["ready"])
        );
        let play = async {
            a_while().await;
            assert_eq!(session.ran(), ["1: press cmd+n"], "it still waits for the end");
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.session.ran(), stage.keeper.ended(), stage.told()),
            (vec!["1: press enter".into()], vec![done(1, "")], vec![says("Sent.")])
        );
        told.push(stage.model.prompt(1));
    }
    let came = "press cmd+n (ok)\npress enter (not run: it waits until they have finished)\n\n";
    assert!(told[0].contains(came), "{}", told[0]);
    assert_eq!(told[0], told[1]);
}

/// Nobody's hand is on the mouse, so what they name next is done while they talk.
#[tokio::test(start_paused = true)]
async fn after_it_has_made_room_the_hand_goes_on() {
    let mut stage = Stage::new([
        "press cmd+n\npress enter\nDONE",
        "press cmd+2\nDONE",
        "press enter\nDONE",
    ]);
    stage.session.sends("press enter");
    let (keeper, session, world) = (stage.keeper.clone(), stage.session.clone(), stage.world.clone());
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
        a_while().await;
        session.wants_the_turn.set(true);
        sleep(2 * SOON).await;
        let acts = world.desk.take_turn();
        assert!(acts.is_some(), "somebody else acts");
        a_while().await;
        drop(acts);
        keeper.says("And play some music.", [now(2, "play some music")]);
        a_while().await;
        assert_eq!(session.ran(), ["1: press cmd+n", "2: press cmd+2"]);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press enter"]);
}

/// All their words were one question, and the hand goes on with what the list has.
#[tokio::test(start_paused = true)]
async fn one_question_with_all_their_words_makes_room_too() {
    let mut stage = Stage::new(["press enter\nDONE Sent.", "press enter\nDONE Sent."]);
    stage.session.sends("press enter");
    let request = super::whole::asks(&mut stage.mind, "Send it.");
    stage.keeper.hears("Send it.");
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let given = SetOnce::new_with(Some(goes_whole(&keeper, "Send it.")));
    let play = async {
        keeper.changes(|list| list.talks());
        a_while().await;
        session.wants_the_turn.set(true);
        a_while().await;
    };
    let work = stage.hand.whole(&mut stage.mind, None, Some(&request), true, &given);
    assert!(matches!(unless(play, work).await, Ok(Whole::Overtaken)));
    assert_eq!(stage.keeper.ended(), [held(1, Why::Sends), given_back(1)]);
    let play = async {
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        (stage.session.ran(), stage.keeper.ended()),
        (vec!["1: press enter".into()], vec![done(1, "")])
    );
}
