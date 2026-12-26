//! They say something that is for the model: it had asked them, given them time, or left them what only they can do. What
//! it reads then is, letter by letter, what it reads without a list (`live/tests`: questions, noises, theirs, waiting).

use super::whole::asks;
use super::*;
use crate::history::LATE;
use crate::mind::{HELD_BACK, INTERRUPTED, MORE, WAITED};

/// Of the commands that did not run then.
const ELSE: &str = "not run: the user was asked about it, and said something else";
const OVER_IT: &str = "not run: the user started talking over you";

/// The hand is at these words of theirs for so long. Whether something waits for a yes of theirs at that moment.
async fn is_at(stage: &mut Stage, words: &str, time: Duration) -> bool {
    let request = asks(&mut stage.mind, words);
    stage.keeper.hears(words);
    let given = SetOnce::new_with(Some(goes_whole(&stage.keeper, words)));
    let desk = stage.world.desk.clone();
    let they_talk = async {
        sleep(time).await;
        desk.question().is_some()
    };
    let work = stage.hand.whole(&mut stage.mind, None, Some(&request), true, &given);
    match unless(they_talk, work).await {
        Err(asked) => asked,
        Ok(_) => panic!("it was through before that"),
    }
}

/// Then they say this, and it goes to the model with the answer of the hand, as whoever runs that puts it.
async fn says_to_it(stage: &mut Stage, words: &str, interrupted: Option<&'static str>) {
    let request = Request {
        goes_on: true,
        interrupted,
        ..asks(&mut stage.mind, words)
    };
    interrupted.iter().for_each(|note| stage.mind.history.tell(*note));
    stage.mind.tells_what_is_left(words);
    stage.keeper.hears(words);
    let given = SetOnce::new_with(Some(goes_whole(&stage.keeper, words)));
    let work = stage.hand.whole(&mut stage.mind, None, Some(&request), true, &given);
    let ended = timeout(Duration::from_secs(60), work).await;
    assert!(matches!(ended, Ok(Whole::Ended(None))));
}

fn asks_them(id: Id) -> (Id, Ended) {
    (id, Ended::Asks("".into()))
}

#[tokio::test(start_paused = true)]
async fn the_model_hears_what_was_not_done_and_why() {
    for (reply, is_asked, came, note) in [
        // A line waits for their yes.
        (
            "press tab\npress enter\nDONE",
            true,
            format!("press tab ({ELSE})\npress enter ({ELSE})"),
            HELD_BACK,
        ),
        // They have time to look.
        (
            "press tab\nshow 9000\npress enter\nDONE",
            false,
            format!("press tab (ok)\nshow 9000 (broken off: it may be done, or a part of it)\npress enter ({OVER_IT})"),
            INTERRUPTED,
        ),
        // Only they can do that.
        (
            "press tab\ntheirs \"Tick the box\"\npress enter\nDONE",
            false,
            format!("press tab (ok)\ntheirs \"Tick the box\" ({ELSE})\npress enter ({ELSE})"),
            HELD_BACK,
        ),
    ] {
        let mut stage = Stage::new([reply, "DONE All right."]);
        if is_asked {
            stage.world.desk.ask("may I?");
        }
        let asked = is_at(&mut stage, "Fill it in.", ms(3_000)).await;
        assert_eq!(stage.hand.listens(&mut stage.mind, asked), Some(note), "{reply}");
        assert_eq!(
            (stage.keeper.ended(), stage.keeper.states()),
            (vec![asks_them(1)], vec!["asks"])
        );
        let told = if note == HELD_BACK {
            vec![News::HeldBack]
        } else {
            vec![]
        };
        assert_eq!(stage.told(), told, "{reply}");
        assert!(!stage.world.desk.is_acting() && stage.session.now.get().is_none() && !stage.mind.gives_time.get());

        says_to_it(&mut stage, "No, wait.", Some(note)).await;
        assert_eq!(
            stage.model.prompt(1),
            format!("[what came of your commands]\n{came}\n\n[the user said] No, wait.\n\n{note}\n\n{KNOWN}")
        );
        assert_eq!(
            (stage.told(), stage.keeper.ended()),
            (vec![says("All right.")], vec![done(2, "")])
        );
    }
}

/// Then nothing was interrupted, and both are one request.
#[tokio::test(start_paused = true)]
async fn what_only_waited_itself_was_not_under_way() {
    let press = "press cmd+1\nDONE";
    for is_offline in [true, false] {
        let slow = after(Duration::from_secs(60), press);
        let mut stage = Stage::new(if is_offline {
            vec![press.into()]
        } else {
            vec![slow, press.into()]
        });
        stage.world.online.set(!is_offline);
        let asked = is_at(&mut stage, "Open the mail.", Duration::from_secs(10)).await;
        assert_eq!(stage.hand.listens(&mut stage.mind, asked), None);
        assert_eq!(stage.keeper.ended(), [asks_them(1)]);
        stage.world.online.set(true);
        says_to_it(&mut stage, "And answer Ana.", None).await;
        let both = format!(
            "[the user said] Open the mail.\n[they speak English]\n\n[the user said] And answer Ana.\n\n{WAITED}\n\n"
        );
        let (question, before) = if is_offline { (0, "") } else { (1, LATE) };
        let told = stage.reads(question);
        let all = format!("{before}\n\n{both}");
        assert!(told.starts_with(all.trim_start()), "{told}");
        assert_eq!(stage.session.ran(), ["2: press cmd+1"]);
    }
}

/// Before that the list had waited for a word of theirs.
#[tokio::test(start_paused = true)]
async fn the_list_of_the_model_goes_on() {
    let mut stage = Stage::new([
        "plan \"Open the cards\" \"Pay it\"\npress tab\ntick",
        "With which one?",
        "show 9000\nDONE",
        "DONE Both.",
    ]);
    says_to_it(&mut stage, "Pay it, and show me the cards.", None).await;
    assert!(stage.mind.tools.list_waits());
    let asked = is_at(&mut stage, "The blue one.", ms(3_000)).await;
    let note = stage.hand.listens(&mut stage.mind, asked);
    says_to_it(&mut stage, "Tell Ana as well.", note).await;
    let told = stage.model.prompt(3);
    let left = format!("[Dardo note] Still on the list: \"Pay it\". {MORE}");
    assert!(told.contains(INTERRUPTED) && told.contains(&left), "{told}");
}

/// The question was about the first one that is left. What is behind it may go on without that.
#[tokio::test(start_paused = true)]
async fn the_others_of_the_same_question_go_back() {
    let mut stage = Stage::new(["press cmd+s\ntick 1\nshow 9000\ntick 2\npress cmd+w\ntick 3\nDONE"]);
    let keeper = stage.keeper.clone();
    let play = async {
        let steps = [(1, "save it"), (2, "show it to me"), (3, "close it")];
        keeper.says(
            "Save it, show it to me and close it.",
            steps.map(|(id, step)| at_the_end(id, step)),
        );
        keeper.finishes();
        sleep(ms(3_000)).await;
    };
    stage.works(play).await;
    assert_eq!(stage.keeper.ended(), [done(1, "")]);
    assert_eq!(stage.hand.listens(&mut stage.mind, false), Some(INTERRUPTED));
    assert_eq!(stage.keeper.ended(), [asks_them(2), given_back(3)]);
    assert_eq!(stage.keeper.states(), ["done", "asks", "ready"]);
}

/// Nobody has asked them about that one: it still waits until they have finished.
#[tokio::test(start_paused = true)]
async fn a_line_that_is_held_goes_back_with_them() {
    let mut stage = Stage::new(["press cmd+n\npress enter\nDONE"]);
    stage.session.sends("press enter");
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, "write to Ana and send it")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.keeper.ended(), [held(1, Why::Sends)]);
    assert_eq!(stage.hand.listens(&mut stage.mind, false), Some(INTERRUPTED));
    assert_eq!(
        (stage.keeper.ended(), stage.keeper.states()),
        (vec![given_back(1)], vec!["ready"])
    );
    assert!(!stage.world.desk.is_acting() && stage.session.now.get().is_none());
}
