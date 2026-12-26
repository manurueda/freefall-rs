//! What is left when they have finished is one question, and the model crosses each part off by its number.

use super::*;

/// Three that waited for the end, and what became of them with these replies.
async fn all_three(replies: &[&str]) -> Stage {
    let mut stage = Stage::new(replies.iter().copied());
    let keeper = stage.keeper.clone();
    for (id, step) in [(1, "save the note"), (2, "send it"), (3, "close it")] {
        keeper.says("And that.", [at_the_end(id, step)]);
    }
    keeper.finishes();
    stage.works(a_while()).await;
    stage
}

#[tokio::test(start_paused = true)]
async fn each_part_ends_with_its_tick_and_each_line_is_for_its_part() {
    let stage = all_three(&[
        "press cmd+s\ntick 1\npress enter\nskip 2 \"it was sent already\"\npress cmd+w\ntick 3\npress cmd+h\nDONE All \
         three.",
    ])
    .await;
    assert_eq!(stage.model.turns(), 1);
    let ran = ["1: press cmd+s", "2: press enter", "3: press cmd+w", "3: press cmd+h"];
    assert_eq!(
        stage.session.ran(),
        ran,
        "the last one is under way until the reply is over"
    );
    let note = "[Dardo note] They have finished. Do what is left, in this order, all in one reply: 1. \"save the note\" \
                2. \"send it\" 3. \"close it\". After the last command of a part cross it off by its number: tick 1. \
                Write no plan: they see one.\n\n";
    assert!(stage.reads(0).contains(note), "{}", stage.reads(0));
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, ""), done(3, "")]);
    assert_eq!(stage.told(), [says("All three.")]);
}

#[tokio::test(start_paused = true)]
async fn a_forgotten_tick_is_asked_about_once() {
    let first = "press cmd+s\ntick 1\npress enter\npress cmd+w\nDONE All three.";
    for second in ["tick 2\ntick 3\nDONE", "DONE", "tick 2\nDONE"] {
        let stage = all_three(&[first, second]).await;
        assert_eq!(stage.model.turns(), 2, "{second}");
        assert_eq!(
            stage.model.prompt(1),
            format!(
                "[what came of your commands]\npress cmd+s (ok)\npress enter (ok)\npress cmd+w (ok)\n\n[Dardo note] Still \
                 on the list: 2. \"send it\" 3. \"close it\". Cross off by its number what is done, do what is not, and \
                 end once more.\n\n{LOOK}"
            )
        );
        assert_eq!(
            stage.keeper.ended(),
            [done(1, ""), done(2, ""), done(3, "")],
            "{second}"
        );
        assert_eq!(stage.told(), [says("All three.")], "it wrote them before it was asked");
    }
}

#[tokio::test(start_paused = true)]
async fn one_that_did_not_work_is_no_reason_to_leave_the_others() {
    let stage =
        all_three(&["press cmd+s\ntick 1\nfailed 2 \"there is no button\"\npress cmd+w\ntick 3\nDONE Two of them."])
            .await;
    let failed = (2, Ended::Failed("there is no button".into()));
    assert_eq!(stage.keeper.ended(), [done(1, ""), failed, done(3, "")]);
    // Also when it is the last one.
    let stage = all_three(&["press cmd+s\ntick 1\ntick 2\nfailed 3 \"it asks something\"\nDONE Two of them."]).await;
    let failed = (3, Ended::Failed("it asks something".into()));
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, ""), failed]);
}

/// What the screen does not show is not crossed off.
#[tokio::test(start_paused = true)]
async fn a_part_whose_last_command_did_nothing_has_no_tick() {
    let mut stage = Stage::new([
        "click 10 20\ntick 1\npress cmd+w\ntick 2\nDONE",
        "tick 1\npress cmd+w\ntick 2\nDONE",
    ]);
    stage.world.desk.posted.set(Some(dardo_planner::Posted {
        at: 0.0,
        client_at: None,
    }));
    let keeper = stage.keeper.clone();
    keeper.says(
        "Save it and close it.",
        [at_the_end(1, "save it"), at_the_end(2, "close it")],
    );
    keeper.finishes();
    stage.works(a_while()).await;
    let told = stage.model.prompt(1);
    assert!(
        told.contains("\ntick 1 (Nothing on the screen changed after your last command"),
        "{told}"
    );
    assert_eq!(stage.session.ran(), ["1: click 10 20", "2: press cmd+w"]);
}

/// The question is about the first one that is left. The others may go on without it.
#[tokio::test(start_paused = true)]
async fn a_question_about_one_gives_the_others_back() {
    let mut stage = Stage::new(["press cmd+s\ntick 1\nWhich Ana?", "Which Ana?"]);
    let keeper = stage.keeper.clone();
    for (id, step) in [(1, "save the note"), (2, "send it"), (3, "close it")] {
        keeper.says("And that.", [at_the_end(id, step)]);
    }
    keeper.finishes();
    stage.works(a_while()).await;
    assert_eq!(
        stage.keeper.ended(),
        [done(1, ""), (2, Ended::Asks("".into())), given_back(3)]
    );
    assert_eq!(stage.keeper.states()[1..], ["asks", "ready"]);
}

/// Its steps have numbers as well, and those count while it is at them.
#[tokio::test(start_paused = true)]
async fn a_procedure_inside_of_a_part_keeps_its_own_numbers() {
    let mut stage = Stage::new([
        "plan \"1. Lock the door\" \"2. Count the till\"\nclick 1 1",
        "tick 1\nclick 2 2",
        "tick 2\ntick 1\npress cmd+2\ntick 2\nDONE Good night.",
    ]);
    let keeper = stage.keeper.clone();
    let shop = at_the_end(1, "close the shop as it says there");
    keeper.says(
        "Close the shop as it says there, and open the notes.",
        [shop, at_the_end(2, "open the notes")],
    );
    keeper.finishes();
    stage.works(a_while()).await;
    assert_eq!(stage.session.ran(), ["1: click 1 1", "1: click 2 2", "2: press cmd+2"]);
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, "")]);
    assert_eq!(stage.told().last(), Some(&says("2 of 2 steps done. Good night.")));
}
