//! Before they have finished: one step after another, and what they add stops none of them.

use super::*;

#[tokio::test(start_paused = true)]
async fn a_step_that_needs_no_model_runs_while_they_still_talk() {
    let mut stage = Stage::new(["press cmd+f\nDONE"]);
    let went = Ordered::Done("open \"Notes\" (ok)".into());
    stage.world.desk.orders.borrow_mut().push_back(went);
    let (keeper, model) = (stage.keeper.clone(), stage.model.clone());
    let play = async {
        keeper.says("Open the notes.", [now(1, "open the notes")]);
        a_while().await;
        assert_eq!((model.turns(), keeper.ended()), (0, vec![done(1, "")]));
        keeper.says("Find the bill.", [now(2, "find the bill")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(*stage.world.desk.ordered.borrow(), ["open the notes"]);
    // The model hears of it with what it has to do itself.
    assert_eq!(
        stage.reads(0),
        format!(
            "[the user said] Open the notes.\n[they speak English]\n\n[Dardo note] That is done: open \"Notes\" (ok).\n\n\
             [the user said] Find the bill.\n\n{}\n\n{LOOK}",
            first_note("find the bill")
        )
    );
}

#[tokio::test(start_paused = true)]
async fn a_step_ends_as_its_order_did() {
    let (why, told) = ("It is behind their windows.", "It is open behind this.");
    for (came, ends) in [
        (Ordered::Done("press tab (ok)".into()), done(1, "")),
        (Ordered::Nothing, done(1, "")),
        (Ordered::Waits { why, told }, done(1, told)),
        (
            Ordered::Failed("There is none.".into()),
            (1, Ended::Failed("There is none.".into())),
        ),
        (Ordered::AfterTheEnd(Why::Closes), held(1, Why::Closes)),
    ] {
        for is_named in [false, true] {
            let mut stage = Stage::new(["DONE"]);
            let desk = &stage.world.desk;
            let orders = if is_named { &desk.names } else { &desk.orders };
            orders.borrow_mut().push_back(came.clone());
            let keeper = stage.keeper.clone();
            let play = async {
                keeper.says("Press the button.", [now(1, "press the button")]);
                a_while().await;
            };
            stage.works(play).await;
            assert_eq!(stage.keeper.ended(), [ends.clone()], "{came:?}");
            assert_eq!((stage.model.turns(), stage.told()), (0, vec![]), "{came:?}");
        }
    }
}

/// Nothing here is called so: the words mean something else.
#[tokio::test(start_paused = true)]
async fn an_order_that_nobody_here_knows_goes_to_the_model() {
    let mut stage = Stage::new(["press cmd+2\nDONE"]);
    stage.world.desk.orders.borrow_mut().push_back(Ordered::Unknown {
        why: "There is none.".into(),
        tried: Some("tab \"Notes\" (error: no_tab)".into()),
    });
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Go to the notes.", [now(1, "go to the notes")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+2"]);
    let told = stage.model.prompt(0);
    let note = first_note("go to the notes");
    assert!(
        told.contains("[Dardo note] That did not work: tab \"Notes\" (error: no_tab)") && told.contains(&note),
        "{told}"
    );
    assert_eq!(told.matches("Go to the notes.").count(), 1, "{told}");
    assert_eq!(stage.keeper.ended(), [done(1, "")]);
}

#[tokio::test(start_paused = true)]
async fn the_lines_of_the_model_run_before_they_have_finished() {
    let mut stage = Stage::new(["open \"Mail\"\nDONE"]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: open \"Mail\""]);
    assert_eq!(
        stage.reads(0),
        format!(
            "[the user said] Open the mail.\n[they speak English]\n\n{}\n\n{LOOK}",
            first_note("open the mail")
        )
    );
    assert_eq!((stage.keeper.ended(), stage.told()), (vec![done(1, "")], vec![]));
    assert_eq!(stage.session.now.get(), None, "no line is for anybody now");
}

/// What the step begins with does not wait for the model.
#[tokio::test(start_paused = true)]
async fn a_step_may_begin_with_a_line_that_needs_no_model() {
    let mut stage = Stage::new([after(ms(2_000), "press cmd+l\nDONE")]);
    stage.world.desk.first.replace(Some("open \"Safari\"".into()));
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Go to the address in Safari.", [now(1, "go to the address in Safari")]);
        sleep(ms(1_000)).await;
        assert_eq!(session.ran(), ["1: open \"Safari\""]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+l"]);
    assert_eq!(stage.model.turns(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_next_step_brings_only_what_is_new() {
    let mut stage = Stage::new(["open \"Mail\"\nDONE", "press cmd+f\nDONE"]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
        keeper.says("Find the bill.", [now(2, "find the bill")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: open \"Mail\"", "2: press cmd+f"]);
    assert_eq!(
        stage.model.prompt(1),
        format!(
            "[what came of your commands]\nopen \"Mail\" (ok)\n\n[the user said] Find the bill.\n\n[Dardo note] They are \
             still talking. Your next part: \"find the bill\"\n\n{KNOWN}"
        )
    );
    assert_eq!(stage.pictures(), [1, 0], "the screen stood still");
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, "")]);
}

/// Each word of an order that the model reads again costs time.
#[tokio::test(start_paused = true)]
async fn of_an_order_in_three_parts_each_question_holds_only_what_is_new() {
    let mut stage = Stage::new([
        "press cmd+1\nDONE".into(),
        // They say the third one while it thinks about the second.
        after(ms(2_000), "press cmd+2\nDONE"),
        "press cmd+3\nDONE".into(),
    ]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
        keeper.says("Find the bill of May.", [now(2, "find the bill of May")]);
        sleep(ms(1_000)).await;
        keeper.says("Then copy its number.", [now(3, "copy its number")]);
        a_while().await;
    };
    stage.works(play).await;
    for (question, line, said, part) in [
        (1, "press cmd+1", "Find the bill of May.", "find the bill of May"),
        (2, "press cmd+2", "Then copy its number.", "copy its number"),
    ] {
        assert_eq!(
            stage.model.prompt(question),
            format!(
                "[what came of your commands]\n{line} (ok)\n\n[the user said] {said}\n\n[Dardo note] They are still \
                 talking. Your next part: \"{part}\"\n\n{KNOWN}"
            )
        );
    }
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+1", "2: press cmd+2", "3: press cmd+3"]
    );
}

/// It has the screen by then, so the next question needs no picture.
#[tokio::test(start_paused = true)]
async fn between_two_steps_the_model_sees_what_the_last_one_brought() {
    let mut stage = Stage::new(["press cmd+1\nDONE", "press cmd+2\nDONE", ".", "press cmd+3\nDONE"]);
    stage.world.desk.takes.set(ms(100));
    let (keeper, world) = (stage.keeper.clone(), stage.world.clone());
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        a_while().await;
        keeper.says("Open the notes.", [now(2, "open the notes")]);
        sleep(ms(50)).await;
        world.push_screen(world.clock.now(), Some((30, 90)));
        a_while().await;
        keeper.says("Open the map.", [now(3, "open the map")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+1", "2: press cmd+2", "3: press cmd+3"]
    );
    assert_eq!(stage.pictures(), [1, 0, 1, 0]);
    let told = stage.model.prompt(3);
    assert!(
        told.starts_with("[the user said] Open the map.\n\n") && told.ends_with(KNOWN),
        "{told}"
    );
}

#[tokio::test(start_paused = true)]
async fn what_they_add_stops_nothing_that_is_under_way() {
    let mut stage = Stage::new(["press cmd+1\npress cmd+2\nDONE", "press cmd+3\nDONE"]);
    stage.world.desk.takes.set(ms(1_000));
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Open the mail.", [now(1, "open the mail")]);
        sleep(ms(500)).await;
        keeper.says("And open the notes.", [now(2, "open the notes")]);
        sleep(ms(200)).await;
        assert_eq!(session.ran(), ["1: press cmd+1"]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+2", "2: press cmd+3"]);
    assert_eq!(stage.model.turns(), 2, "one question for each");
    let told = stage.model.prompt(1);
    assert!(told.starts_with("[what came of your commands]\npress cmd+1 (ok)\npress cmd+2 (ok)\n\n"));
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, "")]);
}

/// Nobody named what is only looked up, and it would come in front of them.
#[tokio::test(start_paused = true)]
async fn what_they_have_not_named_waits_until_they_have_finished() {
    let mut stage = Stage::new(["press cmd+1\nDONE", "press cmd+2\nDONE At nine."]);
    let quest = Quest {
        asks: "when does the train leave".into(),
        within: Within::Open,
    };
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("When does the train leave?", [Line::Find(1, quest)]);
        a_while().await;
        assert_eq!((keeper.ended(), session.ran()), (vec![waits_for_the_front(1)], vec![]));
        keeper.says("Open the mail.", [now(2, "open the mail")]);
        a_while().await;
        assert_eq!(
            (keeper.ended(), session.ran()),
            (vec![done(2, "")], vec!["2: press cmd+1".into()])
        );
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+2"]);
    let told = stage.model.prompt(1);
    let note = "[Dardo note] They have finished. Your next part: \"find out: when does the train leave\"\n\n";
    assert!(told.contains(note), "{told}");
    assert_eq!(
        (stage.told(), stage.keeper.ended()),
        (vec![says("At nine.")], vec![done(1, "")])
    );
}

/// One sentence follows the other as fast as they speak, and both can begin.
#[tokio::test(start_paused = true)]
async fn several_that_may_begin_are_one_question() {
    let mut stage = Stage::new(["press cmd+1\ntick 1\npress cmd+2\ntick 2\nDONE"]);
    let keeper = stage.keeper.clone();
    keeper.says(
        "Open the mail and the notes.",
        [now(1, "open the mail"), now(2, "open the notes")],
    );
    stage.works(a_while()).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+1", "2: press cmd+2"]);
    let note = "[Dardo note] They are still talking. Your next parts, in this order, all in one reply: 1. \"open the \
                mail\" 2. \"open the notes\". After the last command of a part cross it off by its number: tick 1.\n\n";
    let told = stage.model.prompt(0);
    assert!(told.contains(note), "{told}");
    assert_eq!(stage.keeper.ended(), [done(1, ""), done(2, "")]);
}
