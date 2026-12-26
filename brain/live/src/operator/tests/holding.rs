//! What nobody can take back is made ready, and waits at its last line until they have finished.

use super::*;

const WRITE: &str = "write to Ana and send it";

#[tokio::test(start_paused = true)]
async fn a_line_that_sends_waits_with_all_behind_it_and_goes_out_at_the_end() {
    let mut stage = Stage::new(["press cmd+n\npress enter\npress cmd+w\nDONE Sent."]);
    stage.session.sends("press enter");
    let (keeper, session, world) = (stage.keeper.clone(), stage.session.clone(), stage.world.clone());
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
        a_while().await;
        assert_eq!(
            (session.ran(), keeper.ended()),
            (vec!["1: press cmd+n".into()], vec![held(1, Why::Sends)])
        );
        assert_eq!(keeper.states(), ["ready"]);
        // Nothing else acts, and no time ends it.
        sleep(Duration::from_secs(600)).await;
        assert!(world.desk.is_acting() && session.ran().is_empty());
        assert_eq!(session.now.get(), Some(1));
        keeper.finishes();
        sleep(ms(10)).await;
        assert_eq!(session.ran(), ["1: press enter", "1: press cmd+w"], "at once");
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(
        (stage.model.turns(), stage.world.desk.turns.get()),
        (1, 1),
        "no other question"
    );
    assert_eq!(
        (stage.keeper.ended(), stage.told()),
        (vec![done(1, "")], vec![says("Sent.")])
    );
}

/// The app says it when it cannot tell how to put that back.
#[tokio::test(start_paused = true)]
async fn it_waits_whoever_refuses_the_line() {
    for (how, why) in [
        (How::Failed("only_after_the_end: closes".into()), Why::Closes),
        (How::Denied("only_after_the_end".into()), Why::Unknown),
        (How::Denied("only_after_the_end: something new".into()), Why::Unknown),
    ] {
        let mut stage = Stage::new(["press cmd+w\nDONE"]);
        stage.session.holds("press cmd+w", how);
        let keeper = stage.keeper.clone();
        let play = async {
            keeper.says("Close it.", [now(1, "close it")]);
            a_while().await;
            assert_eq!(keeper.ended(), [held(1, why)]);
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        assert_eq!(
            (stage.session.ran(), stage.model.turns()),
            (vec!["1: press cmd+w".into()], 1)
        );
    }
}

/// They had finished, and talk again before that line.
#[tokio::test(start_paused = true)]
async fn it_waits_for_the_last_end() {
    let mut stage = Stage::new(["press cmd+n\npress enter\nDONE Sent."]);
    stage.world.desk.takes.set(ms(1_000));
    stage.session.sends("press enter");
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Write to Ana and send it.", [at_the_end(1, WRITE)]);
        a_while().await;
        assert!(session.ran().is_empty(), "all of it waits for the end");
        keeper.finishes();
        sleep(ms(500)).await;
        keeper.changes(|list| list.talks());
        a_while().await;
        assert_eq!(
            (session.ran(), keeper.ended()),
            (vec!["1: press cmd+n".into()], vec![held(1, Why::Sends)])
        );
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press enter"]);
    assert_eq!((stage.model.turns(), stage.keeper.ended()), (1, vec![done(1, "")]));
}

#[tokio::test(start_paused = true)]
async fn it_does_not_go_out_on_another_screen() {
    let click = "click 100 100";
    for (line, square, app, runs) in [
        (click, None, "Mail", true),
        (click, Some((200, 180)), "Mail", true),
        (click, Some((90, 90)), "Mail", false),
        // It points at nothing, so the keys would go there.
        ("press enter", Some((90, 90)), "Mail", true),
        ("press enter", None, "Notes", false),
    ] {
        let first = format!("press cmd+n\n{line}\nDONE");
        let mut stage = Stage::new([&*first, "click 9 9\nDONE"]);
        stage.session.sends(line);
        let (keeper, world) = (stage.keeper.clone(), stage.world.clone());
        let is_in_front = |app: &str| drop(world.desk.front_app.replace(Some(app.into())));
        let play = async {
            is_in_front("Mail");
            keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
            a_while().await;
            assert_eq!(keeper.ended(), [held(1, Why::Sends)]);
            if square.is_some() {
                world.push_screen(world.clock.now(), square);
            }
            is_in_front(app);
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        let last = if runs { line } else { "click 9 9" };
        assert_eq!(
            stage.session.ran(),
            ["1: press cmd+n".to_owned(), format!("1: {last}")],
            "{line} {app}"
        );
        assert_eq!(stage.model.turns(), if runs { 1 } else { 2 }, "{line} {app}");
        if !runs {
            let told = stage.model.prompt(1);
            let why = "not run: the screen changed after that screenshot. Here it is now.";
            assert!(told.contains(&format!("\n{line} ({why})")), "{told}");
        }
        assert_eq!(stage.keeper.ended(), [done(1, "")]);
    }
}

/// The list gives that out. After any other step "this tab" could be another one.
#[tokio::test(start_paused = true)]
async fn what_leads_nowhere_comes_before_what_waits() {
    let mut stage = Stage::new([
        "press cmd+n\npress enter\nDONE Sent.",
        "press cmd+2\nDONE",
        "press enter\nDONE Sent.",
    ]);
    stage.session.sends("press enter");
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
        a_while().await;
        keeper.says("And play some music.", [now(2, "play some music")]);
        a_while().await;
        assert_eq!(session.ran(), ["1: press cmd+n", "2: press cmd+2"]);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press enter"]);
    assert_eq!(stage.keeper.ended(), [held(1, Why::Sends), done(2, ""), done(1, "")]);
    assert_eq!(
        stage.model.prompt(1),
        format!(
            "[what came of your commands]\npress cmd+n (ok)\npress enter (not run: it waits until they have finished)\n\n\
             [the user said] And play some music.\n\n[Dardo note] They are still talking. Your next part: \"play some \
             music\"\n\n{KNOWN}"
        )
    );
    assert_eq!(
        stage.model.prompt(2),
        format!(
            "[what came of your commands]\npress cmd+2 (ok)\n\n[Dardo note] They have finished. Your next part: \
             \"{WRITE}\"\n\n{KNOWN}"
        )
    );
    assert_eq!(stage.told(), [says("Sent.")]);
}

/// They come after it as a question of their own, and nobody asks again for what waits.
#[tokio::test(start_paused = true)]
async fn what_came_since_is_done_after_what_waits() {
    let mut stage = Stage::new(["press cmd+n\npress enter\nDONE", "press cmd+w\nDONE"]);
    stage.session.sends("press enter");
    let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
    let play = async {
        keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
        a_while().await;
        keeper.says("Then close it.", [at_the_end(2, "close it")]);
        a_while().await;
        assert_eq!(session.ran(), ["1: press cmd+n"]);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press enter", "2: press cmd+w"]);
    assert_eq!(stage.keeper.ended(), [held(1, Why::Sends), done(1, ""), done(2, "")]);
    let told = stage.model.prompt(1);
    assert!(
        told.contains("[the user said] Then close it.\n\n[Dardo note] They have finished. Your"),
        "{told}"
    );
}

#[tokio::test(start_paused = true)]
async fn what_waits_never_goes_out_when_they_change_it_or_do_not_want_it() {
    let eva = "write to Eva and send it";
    for (line, why, then) in [
        (
            change(1, eva),
            "they want it another way",
            format!("[Dardo note] They are still talking. Instead of \"{WRITE}\" they want: \"{eva}\"\n\n"),
        ),
        (
            Line::Undo(1),
            "they no longer want it",
            "[Dardo note] They are still talking. Your next part: \"open the notes\"\n\n".into(),
        ),
    ] {
        let mut stage = Stage::new(["press cmd+n\npress enter\nDONE Sent.", "press cmd+2\nDONE"]);
        stage.session.sends("press enter");
        let is_changed = line != Line::Undo(1);
        let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
        let play = async {
            keeper.says("Write to Ana and send it.", [now(1, WRITE)]);
            a_while().await;
            keeper.says("No.", [line]);
            a_while().await;
            if !is_changed {
                keeper.says("Open the notes.", [now(2, "open the notes")]);
                a_while().await;
            }
            assert_eq!(session.ran().len(), 2);
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        assert!(stage.session.ran().is_empty(), "nothing goes out");
        assert_eq!(
            *stage.back.took.borrow(),
            [(vec![1], true)],
            "what it had made ready goes back"
        );
        let told = stage.model.prompt(1);
        let came = format!("\npress enter (not run: {why})\n\n[Dardo note] \"{WRITE}\" is not wanted any more, and");
        assert!(told.contains(&came) && told.contains(&then), "{told}");
        assert!(stage.told().is_empty());
    }
}

/// No gate sees these: they are no lines.
#[tokio::test(start_paused = true)]
async fn a_command_that_is_no_line_waits_in_the_same_way() {
    for command in [
        "remember \"I take the train\"",
        "forget \"train\"",
        "task \"buy milk\"",
        "tasks",
        "learn \"Byron\"",
        "shortcut \"mail\" \"open the mail\"",
        "delegate \"tidy up\"",
        "messages \"Ana: the train\" \"Eva: the mail\" \"Zoe: the notes\"",
        "theirs \"Say yes on your phone\"",
        "paid",
        "stop",
    ] {
        let mut stage = Stage::new([&*format!("press cmd+n\n{command}\nDONE")]);
        let (keeper, desk) = (stage.keeper.clone(), stage.world.desk.clone());
        desk.remembered.set(Some(vec![]));
        // All that can come of any of them.
        let came = || {
            let notes = desk.notes.borrow();
            let tried = notes.iter().filter(|note| note.contains(&format!("{command:?}")));
            tried.count() + desk.lists.borrow().len() + desk.theirs.borrow().len() + desk.jobs.borrow().len()
        };
        let play = async {
            keeper.says("Do that.", [now(1, "do that")]);
            a_while().await;
            assert_eq!((keeper.ended(), came()), (vec![held(1, Why::Unknown)], 0), "{command}");
            keeper.finishes();
            a_while().await;
            assert!(came() > 0, "{command}");
        };
        LocalSet::new().run_until(stage.works(play)).await;
        assert_eq!(stage.model.turns(), 1, "{command}");
    }
}

/// These only wait, look or are for the model itself.
#[tokio::test(start_paused = true)]
async fn what_changes_nothing_waits_for_nobody() {
    let mut stage = Stage::new(["plan \"Look\" \"Read\"\nwait 5\nshow 5\ntick\ntick\nDONE"]);
    let keeper = stage.keeper.clone();
    let play = async {
        keeper.says("Look at that.", [now(1, "look at that")]);
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!((stage.keeper.ended(), stage.told()), (vec![done(1, "")], vec![]));
}

/// In one reply for several, the ones behind it go back as well, for one of them may begin before it.
#[tokio::test(start_paused = true)]
async fn the_parts_behind_what_waits_go_back() {
    let mut stage = Stage::new([
        "press enter\ntick 1\npress cmd+2\ntick 2\nDONE",
        "press cmd+2\nDONE",
        "press enter\nDONE",
    ]);
    stage.session.sends("press enter");
    let keeper = stage.keeper.clone();
    keeper.says(
        "Send it and play some music.",
        [now(1, "send it"), now(2, "play some music")],
    );
    let play = async {
        a_while().await;
        assert_eq!(keeper.ended(), [held(1, Why::Sends), given_back(2), done(2, "")]);
        keeper.finishes();
        a_while().await;
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["2: press cmd+2", "1: press enter"]);
    assert_eq!(stage.keeper.ended(), [done(1, "")]);
}

/// They had finished, so the reply is for all three. When they do not want one of them any more, its lines are in there.
#[tokio::test(start_paused = true)]
async fn a_reply_for_several_goes_on_only_when_all_of_them_are_still_wanted() {
    for is_wanted in [true, false] {
        let mut stage = Stage::new([
            "press cmd+1\ntick 1\npress enter\ntick 2\npress cmd+3\ntick 3\nDONE",
            "press enter\nDONE",
        ]);
        stage.world.desk.takes.set(ms(1_000));
        stage.session.sends("press enter");
        let (keeper, session) = (stage.keeper.clone(), stage.session.clone());
        let lines = [
            at_the_end(1, "save it"),
            at_the_end(2, "send it"),
            at_the_end(3, "delete it"),
        ];
        keeper.says("Save it, send it and delete it.", lines);
        let play = async {
            keeper.finishes();
            sleep(ms(500)).await;
            keeper.says("Wait.", []);
            a_while().await;
            assert_eq!(keeper.ended(), [done(1, ""), held(2, Why::Sends), given_back(3)]);
            assert_eq!(session.ran(), ["1: press cmd+1"]);
            let more = if is_wanted { vec![] } else { vec![Line::Undo(3)] };
            keeper.says("Now I know.", more);
            keeper.finishes();
            a_while().await;
        };
        stage.works(play).await;
        let (ran, ended) = match is_wanted {
            true => (vec!["2: press enter", "3: press cmd+3"], vec![done(2, ""), done(3, "")]),
            false => (vec!["2: press enter"], vec![done(2, "")]),
        };
        assert_eq!(
            (stage.session.ran(), stage.keeper.ended()),
            (ran.into_iter().map(String::from).collect(), ended)
        );
        assert_eq!(stage.model.turns(), if is_wanted { 1 } else { 2 });
    }
}
