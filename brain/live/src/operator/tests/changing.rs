//! What they want in another way or no longer, what goes back, and what is broken off in the middle.

use super::*;

const PHOTOS: &str = "open the photos";

/// The model is at the photos when they say more, and these lines follow from it. It hears what is told in the second
/// question.
async fn in_the_middle(lines: Vec<Line>) -> (Stage, String) {
    let mut stage = Stage::new(["press cmd+1\npress cmd+2\nDONE", "press cmd+3\nDONE"]);
    stage.world.desk.takes.set(ms(1_000));
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the photos.", [now(1, PHOTOS)]);
        sleep(ms(500)).await;
        keeper.says("Of the lake.", lines);
        a_while().await;
        if keeper.states() == ["undone"] {
            keeper.says("Open the map.", [now(2, "open the map")]);
            a_while().await;
        }
    };
    stage.works(play).await;
    let told = stage.model.prompt(1);
    (stage, told)
}

#[tokio::test(start_paused = true)]
async fn a_change_stops_the_line_under_way_and_puts_back_what_was_for_other_words() {
    for (step, note) in [
        (
            "open the notes",
            "Instead of \"open the photos\" they want: \"open the notes\"",
        ),
        // The same words with more behind them.
        (
            "open the photos of the lake",
            "and add to \"open the photos\": \"of the lake\"",
        ),
    ] {
        let (stage, told) = in_the_middle(vec![change(1, step)]).await;
        let they = if note.starts_with("and") {
            "talking, "
        } else {
            "talking. "
        };
        assert_eq!(
            told,
            format!(
                "[what came of your commands]\npress cmd+1 (broken off: it may be done, or a part of it)\npress cmd+2 \
                 (not run: they want it another way)\n\n[Dardo note] \"open the photos\" is not wanted any more, and \
                 Dardo has put it back as it was.\n\n[the user said] Of the lake.\n\n[Dardo note] They are still \
                 {they}{note}\n\n{KNOWN}"
            )
        );
        assert_eq!(stage.session.ran(), ["1: press cmd+1", "1: press cmd+3"]);
        let undone = matches!(
            &stage.keeper.ended()[..],
            [(1, Ended::GivesBack), (1, Ended::Undone(_)), (1, Ended::Done(_))]
        );
        assert!(undone && *stage.back.took.borrow() == [(vec![1], true)]);
    }
}

#[tokio::test(start_paused = true)]
async fn what_they_do_not_want_any_more_stops_and_goes_back() {
    let (stage, told) = in_the_middle(vec![Line::Undo(1)]).await;
    assert_eq!(
        told,
        format!(
            "[what came of your commands]\npress cmd+1 (broken off: it may be done, or a part of it)\npress cmd+2 (not \
             run: they no longer want it)\n\n[Dardo note] \"open the photos\" is not wanted any more, and Dardo has put \
             it back as it was.\n\n[the user said] Of the lake. Open the map.\n\n[Dardo note] They are still talking. \
             Your next part: \"open the map\"\n\n{KNOWN}"
        )
    );
    assert_eq!(stage.keeper.states(), ["undone", "done"]);
}

/// The model has read it and written nothing yet, so no line says that it is off. Else it would still do it.
#[tokio::test(start_paused = true)]
async fn what_they_take_back_before_the_model_answers_was_never_asked() {
    let mut stage = Stage::new([after(ms(2_000), "press cmd+1\nDONE"), "press cmd+3\nDONE".into()]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the photos.", [now(1, PHOTOS)]);
        sleep(ms(1_000)).await;
        keeper.says("No, leave them.", [Line::Undo(1)]);
        a_while().await;
        assert_eq!(
            (keeper.ended(), keeper.states()),
            (vec![given_back(1)], vec!["dropped"])
        );
        keeper.says("Open the map.", [now(2, "open the map")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["2: press cmd+3"]);
    assert_eq!(
        stage.model.prompt(1),
        format!(
            "[Dardo note] The user was still talking: what you were told last was only the start, and nothing has run \
             for it.\n\n[the user said] Open the photos. No, leave them. Open the map.\n[they speak English]\n\n{}\n\n\
             {KNOWN}",
            first_note("open the map")
        )
    );
}

/// All of the question goes back: nobody can tell which of its lines are for which.
#[tokio::test(start_paused = true)]
async fn when_one_of_several_changes_all_that_is_left_is_asked_again() {
    let mut stage = Stage::new([
        "press cmd+1\ntick 1\npress cmd+2\ntick 2\npress cmd+3\ntick 3\nDONE",
        "press cmd+2\ntick 2\npress cmd+4\ntick 3\nDONE",
    ]);
    stage.world.desk.takes.set(ms(1_000));
    let keeper = stage.keeper.clone();
    let lines = [
        now(1, "open the mail"),
        now(2, "open the notes"),
        now(3, "open the map"),
    ];
    keeper.says("Open the mail, the notes and the map.", lines);
    let play = async {
        sleep(ms(1_500)).await;
        keeper.says("No, the clock.", [change(3, "open the clock")]);
        a_while().await;
    };
    stage.works(play).await;
    let ran = ["1: press cmd+1", "2: press cmd+2", "2: press cmd+2", "3: press cmd+4"];
    assert_eq!(stage.session.ran(), ran);
    assert_eq!(
        stage.keeper.ended(),
        [done(1, ""), given_back(2), given_back(3), done(2, ""), done(3, "")]
    );
    let told = stage.model.prompt(1);
    let note = "[Dardo note] They are still talking. Your next parts, in this order, all in one reply: 2. \"open the \
                notes\" 3. \"open the clock\". ";
    assert!(told.contains(note), "{told}");
}

#[tokio::test(start_paused = true)]
async fn what_goes_back_goes_through_whoever_can_and_the_model_hears_of_it() {
    for (became, note) in [
        (Became::Back, "Dardo has put it back as it was."),
        (
            Became::Stuck(Stays::IsGone),
            "Dardo has put back what it could. Look at the screen.",
        ),
        (Became::Yours, "Dardo has put back what it could. Look at the screen."),
    ] {
        let mut stage = Stage::new(["press cmd+1\npress cmd+2\nDONE", "press cmd+3\nDONE"]);
        stage.back.became.set(became);
        let (keeper, session, model) = (stage.keeper.clone(), stage.session.clone(), stage.model.clone());
        let (back, desk) = (stage.back.clone(), stage.world.desk.clone());
        let play = async {
            keeper.says("Open the photos.", [now(1, PHOTOS)]);
            a_while().await;
            assert_eq!(session.ran().len(), 2);
            // Something else acts at that moment. It waits for that.
            let acts = desk.take_turn();
            keeper.says("No, not that.", [Line::Undo(1)]);
            sleep(ms(300)).await;
            assert!(back.took.borrow().is_empty());
            drop(acts);
            a_while().await;
            assert_eq!((session.ran(), model.turns()), (vec![], 1), "no line, and no question");
            keeper.says("Open the map.", [now(2, "open the map")]);
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            *stage.back.took.borrow(),
            [(vec![2, 1], true)],
            "the last one first, and in its turn"
        );
        let taken = Taken {
            lines: vec![2, 1],
            what: Thing::Front,
            became,
        };
        assert_eq!(stage.keeper.ended()[1], (1, Ended::Undone(vec![taken])));
        let told = stage.model.prompt(1);
        let note = format!("[Dardo note] \"open the photos\" is not wanted any more, and {note}\n\n");
        assert!(told.contains(&note), "{told}");
    }
}

/// It was done without the model, and they mean something else. The model hears what it was.
#[tokio::test(start_paused = true)]
async fn what_an_order_did_goes_back_in_the_words_that_it_was_for() {
    let mut stage = Stage::new(["press cmd+3\nDONE"]);
    stage
        .world
        .desk
        .orders
        .borrow_mut()
        .push_back(Ordered::Done("open \"Photos\" (ok)".into()));
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Open the photos.", [now(1, PHOTOS)]);
        a_while().await;
        // The session tells the list of the line that the order was.
        keeper.ran(1);
        keeper.says("No, the notes.", [change(1, "open the notes")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(*stage.back.took.borrow(), [(vec![1], true)]);
    let told = stage.reads(0);
    // It was never told to do that one, so this is its first part.
    let note = format!(
        "[Dardo note] That is done: open \"Photos\" (ok).\n\n[Dardo note] \"open the photos\" is not wanted any more, \
         and Dardo has put it back as it was.\n\n[the user said] No, the notes.\n\n{}\n\n",
        first_note("open the notes")
    );
    assert!(told.contains(&note), "{told}");
}

#[tokio::test(start_paused = true)]
async fn while_their_hand_is_on_the_mouse_nothing_begins_in_front_of_them() {
    let mut stage = Stage::new([
        "press cmd+1\npress cmd+2\nDONE",
        "press cmd+2\ntick 1\npress cmd+3\ntick 2\nDONE Both.",
        "press cmd+4\nDONE",
    ]);
    stage.world.desk.takes.set(ms(1_000));
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Open the photos.", [now(1, PHOTOS)]);
        sleep(ms(500)).await;
    };
    stage.works(play).await;
    stage.hand.their_hands(&mut stage.mind);
    assert_eq!(stage.keeper.ended(), [given_back(1)]);
    let play = async {
        a_while().await;
        keeper.says("Play some music.", [now(2, "play some music")]);
        a_while().await;
        assert_eq!(keeper.ended(), [waits_for_the_front(1), waits_for_the_front(2)]);
        assert_eq!(session.ran(), ["1: press cmd+1"]);
        keeper.finishes();
        a_while().await;
        assert_eq!(keeper.ended(), [done(1, ""), done(2, "")]);
        // That was then.
        keeper.says("Open the clock.", [now(3, "open the clock")]);
        a_while().await;
    };
    stage.works(play).await;
    let told = stage.model.prompt(1);
    let came = "press cmd+1 (broken off: it may be done, or a part of it)\npress cmd+2 (not run: it waits until they \
                have finished)\n\n";
    assert!(told.contains(came), "{told}");
    assert_eq!(
        stage.session.ran(),
        ["1: press cmd+2", "2: press cmd+3", "3: press cmd+4"]
    );
}

#[tokio::test(start_paused = true)]
async fn a_line_that_waited_does_not_go_out_under_their_hand() {
    let mut stage = Stage::new(["press cmd+n\npress enter\nDONE", "press enter\nDONE"]);
    stage.session.sends("press enter");
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, "write to Ana and send it")]);
        a_while().await;
    };
    stage.works(play).await;
    stage.hand.their_hands(&mut stage.mind);
    assert_eq!(
        stage.keeper.ended(),
        [held(1, Why::Sends), given_back(1)],
        "nobody holds it any more"
    );
    assert!(!stage.world.desk.is_acting() && stage.session.now.get().is_none());
    let play = async {
        a_while().await;
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+n", "1: press enter"]);
    assert_eq!((stage.model.turns(), stage.keeper.ended()), (2, vec![done(1, "")]));
}

/// Whatever it was at: the list has back what is not done.
#[tokio::test(start_paused = true)]
async fn when_everything_is_stopped_nothing_is_lost() {
    const WHY: &str = "not run: the user stopped it";
    let lines = || {
        [
            now(1, "open the mail"),
            now(2, "open the notes"),
            now(3, "open the map"),
        ]
    };
    let replies = || {
        Stage::new([
            "press cmd+1\ntick 1\npress cmd+2\ntick 2\npress cmd+3\ntick 3\nDONE",
            "DONE",
        ])
    };
    for (stops_at, ended, states) in [
        (
            500,
            vec![given_back(1), given_back(2), given_back(3)],
            ["now", "now", "now"],
        ),
        (
            1_500,
            vec![done(1, ""), given_back(2), given_back(3)],
            ["done", "now", "now"],
        ),
        (
            2_500,
            vec![done(1, ""), done(2, ""), given_back(3)],
            ["done", "done", "now"],
        ),
        (
            9_000,
            vec![done(1, ""), done(2, ""), done(3, "")],
            ["done", "done", "done"],
        ),
    ] {
        let mut stage = replies();
        stage.world.desk.takes.set(ms(1_000));
        stage.keeper.says("Open the mail, the notes and the map.", lines());
        stage.works(sleep(ms(stops_at))).await;
        for _ in 0..2 {
            stage.hand.breaks_off(&mut stage.mind, WHY);
        }
        assert_eq!(
            (stage.keeper.ended(), &stage.keeper.states()[..]),
            (ended, &states[..]),
            "{stops_at}"
        );
        assert!(!stage.world.desk.is_acting() && stage.session.now.get().is_none());
        stage.mind.history.tell("[the user said] Go on.");
        let sure = SetOnce::new_with(Some(()));
        stage.mind.answer("go on", None, true, &sure).await;
        let (told, last) = (stage.model.prompt(1), stops_at == 9_000);
        assert_eq!(
            told.contains(&format!("press cmd+3 ({WHY})")),
            stops_at < 2_000,
            "{told}"
        );
        assert_eq!(told.contains("press cmd+3 (ok)"), last, "{told}");
    }
}

/// The question goes with the line, and the model must not think that it may have gone out.
#[tokio::test(start_paused = true)]
async fn a_line_that_waited_for_their_yes_was_not_run() {
    for is_changed in [false, true] {
        let mut stage = Stage::new(["press cmd+1\npress enter\nDONE", "DONE"]);
        let (keeper, desk) = (stage.keeper.clone(), stage.world.desk.clone());
        desk.takes.set(ms(1_000));
        let play = async {
            keeper.says("Close it.", [at_the_end(1, "close it")]);
            keeper.finishes();
            sleep(ms(1_500)).await;
            desk.ask("Close it?");
            sleep(ms(2_000)).await;
            if is_changed {
                keeper.says("No, leave it open.", [change(1, "leave it open")]);
                keeper.finishes();
                a_while().await;
            }
        };
        stage.works(play).await;
        let why = if is_changed {
            "not run: they want it another way"
        } else {
            "not run: the user stopped it"
        };
        if !is_changed {
            stage.hand.breaks_off(&mut stage.mind, why);
            let sure = SetOnce::new_with(Some(()));
            stage.mind.answer("", None, true, &sure).await;
        }
        let told = stage.model.prompt(1);
        assert!(
            told.contains(&format!("press cmd+1 (ok)\npress enter ({why})\n\n")),
            "{told}"
        );
    }
}
