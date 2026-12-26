//! While they still talk nobody tells them anything. What there is to say comes back with how the entry ended.

use super::*;
use crate::failure::Failure;
use crate::plan::plan;

fn failed(what: &str) -> Failure {
    Failure {
        what: what.into(),
        tried: vec![],
    }
}

/// The replies, how the entry ends while they talk, and what they are told once they have finished.
fn answers() -> Vec<(Vec<&'static str>, Ended, Vec<News>)> {
    let long = "It is open.\nIt has two pages.";
    vec![
        (
            vec!["press cmd+1\nDONE It is open."],
            Ended::Done("It is open.".into()),
            vec![says("It is open.")],
        ),
        (vec!["press cmd+1\nDONE"], Ended::Done("".into()), vec![]),
        // Often the answer comes first, and then a bare DONE.
        (
            vec!["At five.\npress cmd+1", "DONE"],
            Ended::Done("At five.".into()),
            vec![says("At five.")],
        ),
        (
            vec!["One moment.\npress cmd+1", "DONE At five."],
            Ended::Done("At five.".into()),
            vec![says("One moment."), says("At five.")],
        ),
        (
            vec!["press cmd+1", "Which Ana?"],
            Ended::Asks("Which Ana?".into()),
            vec![says("Which Ana?")],
        ),
        (
            vec!["press cmd+1\nfailed \"I see no bill.\""],
            Ended::Failed("I see no bill.".into()),
            vec![News::Failed(failed("I see no bill."))],
        ),
        // On a card, which is a line for the app.
        (vec![long], Ended::Done(long.into()), vec![]),
    ]
}

#[tokio::test(start_paused = true)]
async fn words_a_question_and_a_failure_come_back_unseen_while_they_talk() {
    for (replies, how, _) in answers() {
        let mut stage = Stage::new(replies.clone());
        let keeper = stage.keeper.clone();
        let play = async {
            keeper.says("Open the bill.", [now(1, "open the bill")]);
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.told(), stage.keeper.ended()),
            (vec![], vec![(1, how)]),
            "{replies:?}"
        );
        assert!(
            !stage
                .world
                .desk
                .lines
                .borrow()
                .iter()
                .any(|line| line.starts_with("answer"))
        );
        assert!(!stage.mind.history.asks, "nobody answers what they have not seen");
        // Nor does the model think that they know it when only what was said is left of all this.
        for _ in 0..4 {
            stage.mind.history.next_message(false);
            stage.mind.history.tell("another page, ".repeat(500));
        }
        let left = stage.mind.history.next_message(true);
        assert!(
            left.contains("\nThey said: Open the bill.\n") && !left.contains("You said"),
            "{left}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn after_the_end_they_are_told_as_ever_and_the_list_has_no_words_for_them() {
    for (replies, how, told) in answers() {
        let mut stage = Stage::new(replies.clone());
        let keeper = stage.keeper.clone();
        let play = async {
            keeper.says("Open the bill.", [at_the_end(1, "open the bill")]);
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        let how = match how {
            Ended::Asks(_) => Ended::Asks("".into()),
            Ended::Failed(_) => Ended::Failed("".into()),
            _ => Ended::Done("".into()),
        };
        assert_eq!(
            (stage.told(), stage.keeper.ended()),
            (told, vec![(1, how)]),
            "{replies:?}"
        );
        let on_a_card = stage.session.ran().iter().any(|line| line.starts_with("1: answer"));
        assert_eq!(on_a_card, replies[0].starts_with("It is open.\n"));
    }
}

#[tokio::test(start_paused = true)]
async fn when_they_finish_in_the_middle_of_a_reply_they_see_its_last_words() {
    for replies in [
        vec![slowly(&["press cmd+1\n", "press cmd+2\n", "DONE It is open."])],
        // What it wrote before that, too, when nothing else comes.
        vec![Script::from("It is open.\npress cmd+1"), after(ms(1_000), "DONE")],
    ] {
        let mut stage = Stage::new(replies);
        let keeper = stage.keeper.clone();
        let play = async {
            keeper.says("Open the bill.", [now(1, "open the bill")]);
            sleep(ms(1_500)).await;
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.told(), stage.keeper.ended()),
            (vec![says("It is open.")], vec![done(1, "")])
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_problem_of_the_model_is_for_the_list_to_tell() {
    let gone = || Script::from(ModelError::other("it is signed out"));
    let why = "The model failed: it is signed out";
    for have_finished in [false, true] {
        let mut stage = Stage::new([gone()]);
        let keeper = stage.keeper.clone();
        keeper.says(
            "Open the mail and the notes.",
            [now(1, "open the mail"), now(2, "open the notes")],
        );
        if have_finished {
            keeper.finishes();
        }
        stage.works(a_while()).await;
        let ended = [(1, Ended::Failed(why.into())), (2, Ended::Failed("".into()))];
        assert_eq!((stage.told(), stage.keeper.ended()), (vec![], ended.into()));
    }
    // Round in circles, and it is done with one of them. That one is tried once more when they have finished, and what
    // leads nowhere does not wait for it.
    let mut stage = Stage::new(["press cmd+1", "press cmd+1", "press cmd+1", "press cmd+2\nDONE"]);
    let keeper = stage.keeper.clone();
    keeper.says(
        "Open the mail and play some music.",
        [now(1, "open the mail"), now(2, "play some music")],
    );
    stage.works(a_while()).await;
    let why = "I did the same three times and got nowhere, so I stopped.";
    assert_eq!(
        stage.keeper.ended(),
        [(1, Ended::Failed(why.into())), given_back(2), done(2, "")]
    );
}

/// It is said when it is still so, and not a moment before they have finished.
#[tokio::test(start_paused = true)]
async fn that_there_is_no_internet_waits_until_they_have_finished() {
    let offline = says("No internet. I'll go on when it's back.");
    for (is_back_by_then, told) in [(false, vec![offline]), (true, vec![])] {
        let mut stage = Stage::new(["press cmd+1\nDONE"]);
        stage.world.online.set(false);
        let (keeper, world) = (stage.keeper.clone(), stage.world.clone());
        let play = async {
            keeper.says("Open the mail.", [now(1, "open the mail")]);
            sleep(Duration::from_secs(60)).await;
            assert!(world.desk.news.borrow().is_empty());
            world.online.set(is_back_by_then);
            sleep(ms(10)).await;
            keeper.finishes();
            sleep(ms(10)).await;
            assert_eq!(world.desk.news.take(), told);
            world.online.set(true);
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.session.ran(), stage.told()),
            (vec!["1: press cmd+1".into()], vec![])
        );
    }
}

#[tokio::test(start_paused = true)]
async fn that_the_model_takes_long_waits_until_they_have_finished() {
    let slow = says("I heard you. Claude is slow.");
    for (takes, told) in [(30, vec![slow]), (10, vec![])] {
        let mut stage = Stage::new([after(Duration::from_secs(takes), "press cmd+1\nDONE")]);
        let (keeper, world) = (stage.keeper.clone(), stage.world.clone());
        let play = async {
            keeper.says("Open the mail.", [now(1, "open the mail")]);
            sleep(Duration::from_secs(15)).await;
            assert!(world.desk.news.borrow().is_empty());
            keeper.finishes();
            sleep(ms(10)).await;
            assert_eq!(world.desk.news.take(), told);
            sleep(Duration::from_secs(20)).await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.session.ran(), stage.told()),
            (vec!["1: press cmd+1".into()], vec![])
        );
    }
}

/// They see one list, and not that of the model beside it.
#[tokio::test(start_paused = true)]
async fn no_list_of_the_model_is_shown_while_they_talk() {
    let steps = ["1. Lock the door", "2. Count the till"];
    let mut stage = Stage::new([
        "plan \"1. Lock the door\" \"2. Count the till\"\nclick 1 1",
        "tick 1\nclick 2 2",
        "tick 2\nDONE",
    ]);
    stage.world.desk.takes.set(ms(1_000));
    let (keeper, world) = (stage.keeper.clone(), stage.world.clone());
    let play = async {
        keeper.says(
            "Close the shop as it says there.",
            [now(1, "close the shop as it says there")],
        );
        sleep(ms(2_500)).await;
        assert!(world.desk.news.borrow().is_empty() && world.desk.lines.borrow().len() == 2);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    let told = [News::Plan(plan(&steps, 2)), says("2 of 2 steps done.")];
    assert_eq!((stage.told(), stage.keeper.ended()), (told.into(), vec![done(1, "")]));
}
