//! What comes from the list in the user's own words: all of an order, or all that they said about one thing.

use dardo_list::{Part, Step};

use super::*;

/// They say this, and nobody follows them any more. So at the end one hand gets all of it.
fn is_lost(keeper: &Keeper, words: &str) {
    keeper.hears(words);
    keeper.changes(|list| {
        list.asks();
        list.lost();
    });
    keeper.finishes();
}

#[tokio::test(start_paused = true)]
async fn after_some_parts_it_hears_what_is_new_and_that_all_of_it_is_its_own() {
    let mut stage = Stage::new(["press cmd+1\nDONE", "press cmd+2\nDONE", "press cmd+3\nDONE All of it."]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
        keeper.says("Open the notes.", [now(2, "open the notes")]);
        a_while().await;
        is_lost(&keeper, "And write that down.");
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+1", "2: press cmd+2", "3: press cmd+3"],
        "each once"
    );
    assert_eq!(
        stage.model.prompt(2),
        format!(
            "[what came of your commands]\npress cmd+2 (ok)\n\n[the user said] And write that down.\n\n[Dardo note] They \
             have finished. All that they said is yours now: do what of it is not done yet.\n\n{KNOWN}"
        )
    );
    assert_eq!(
        (stage.keeper.ended(), stage.told()),
        (vec![done(1, ""), done(2, ""), done(3, "")], vec![says("All of it.")])
    );
}

/// It waited at its last line, and something else came first. When it comes again there is one more to do beside it: that
/// one is not a part of it.
#[tokio::test(start_paused = true)]
async fn what_comes_again_is_only_what_it_was() {
    let mut stage = Stage::new([
        "press cmd+n\npress enter\nDONE",
        "press cmd+2\nDONE",
        "press enter\nDONE",
        "press cmd+w\nDONE",
    ]);
    stage.world.desk.takes.set(ms(1_000));
    stage.session.sends("press enter");
    let keeper = stage.keeper.clone();
    let play = async {
        is_lost(&keeper, "Write to Ana and send it.");
        sleep(ms(500)).await;
        let lines = [now(2, "play some music"), at_the_end(3, "close it")];
        keeper.says("Play some music, and close it then.", lines);
        a_while().await;
        assert_eq!(keeper.ended(), [held(1, Why::Sends), done(2, "")]);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+n", "2: press cmd+2", "1: press enter", "3: press cmd+w"]
    );
    for (question, part) in [(2, "Write to Ana and send it."), (3, "close it")] {
        let told = stage.model.prompt(question);
        let note = format!(" (ok)\n\n[Dardo note] They have finished. Your next part: \"{part}\"\n\n{KNOWN}");
        assert!(told.ends_with(&note), "{told}");
    }
}

/// Without a writer a text comes so, once they have finished. Beside it the others stay what they are.
#[tokio::test(start_paused = true)]
async fn what_they_said_of_one_thing_is_a_question_of_its_own() {
    let mut stage = Stage::new(["press cmd+1\nDONE", "press cmd+n\nDONE Sent.", "press cmd+w\nDONE"]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
        let text = [
            Line::Text(2, "Ana".into()),
            Line::Add(2, Part::Words("I come later.".into())),
            Line::Ready(3, Step::Send(2)),
        ];
        keeper.says("Write to Ana that I come later.", text);
        keeper.says("Close the notes.", [at_the_end(4, "close the notes")]);
        a_while().await;
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+1", "2: press cmd+n", "4: press cmd+w"]
    );
    for (question, told) in [
        (1, "[the user said] Write to Ana that I come later.".to_owned()),
        (
            2,
            "[the user said] Close the notes.\n\n[Dardo note] They have finished. Your next part: \"close the notes\""
                .into(),
        ),
    ] {
        let prompt = stage.model.prompt(question);
        assert!(prompt.ends_with(&format!(" (ok)\n\n{told}\n\n{KNOWN}")), "{prompt}");
    }
}

/// Without a list it would not wait for one either.
#[tokio::test(start_paused = true)]
async fn all_that_they_said_may_need_no_model() {
    let mut stage = Stage::new(["DONE"]);
    let went = Ordered::Done("press nexttrack (ok)".into());
    stage.world.desk.orders.borrow_mut().push_back(went);
    let keeper = stage.keeper.clone();
    let play = async {
        is_lost(&keeper, "Next song.");
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(*stage.world.desk.ordered.borrow(), ["Next song."]);
    assert_eq!((stage.model.turns(), stage.keeper.ended()), (0, vec![done(1, "")]));
}

/// Whoever asked it before the hand did says so.
#[tokio::test(start_paused = true)]
async fn what_the_model_has_heard_already_is_not_told_again() {
    let mut stage = Stage::new(["press cmd+2\nDONE"]);
    stage.keeper.hears("Open the mail.");
    stage.hand.has_told("Open the mail.");
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("And the notes.", [now(1, "open the notes")]);
        a_while().await;
    };
    stage.works(play).await;
    let told = stage.reads(0);
    assert!(told.starts_with("[the user said] And the notes.\n"), "{told}");
}
