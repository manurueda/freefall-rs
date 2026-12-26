//! Who waits at the keeper while they go on, and for what.

use super::*;

#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_on_trial_goes_away_and_all_their_words_are_one_question() {
    let keeper = heard(&["Open the mail."]);
    assert!(keeper.goes_on() && keeper.has_heard());
    let first = keeper.goes_whole("Open the mail.".into());
    assert!(!keeper.goes_on() && keeper.has_heard());

    keeper.hears(sentence(2, "And the notes."));
    assert!(keeper.goes_on() && keeper.may_go_whole());
    keeper.not_yet(first.id);
    assert_eq!(keeper.order(first.id), 0, "nobody knows it any more");
    let both = "Open the mail. And the notes.";
    let given = keeper.goes_whole(both.into());
    assert_eq!((given.what, given.said), (What::Whole(both.into()), both.to_owned()));
}

/// So whoever asks the Director can drop the rest of its answer at once.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_is_over_when_nobody_needs_it_any_more() {
    let ways: [fn(&Keeper); 5] = [
        |keeper| keeper.answered(),
        |keeper| keeper.lost(),
        |keeper| keeper.not_yet(1),
        |keeper| keeper.stops(),
        // It was a noise.
        |keeper| keeper.finishes(),
    ];
    for is_over in ways {
        let keeper = heard(&["Open the mail."]);
        keeper.goes_whole("Open the mail.".into());
        assert_eq!(ends_at(keeper.needs_no_answer()).await, 0.0, "nobody has asked it");
        keeper.talks();
        keeper.question().await;
        let they = async {
            sleep(seconds(1.0)).await;
            keeper.tells(Line::Wait);
            sleep(seconds(1.0)).await;
            is_over(&keeper);
        };
        assert_eq!(join(ends_at(keeper.needs_no_answer()), they).await.0, 2.0);
        assert_eq!(ends_at(keeper.needs_no_answer()).await, 0.0);
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_came_meanwhile_is_there_as_soon_as_they_have_finished() {
    let keeper = heard(&["Look at the mail."]);
    let id = keeper.goes_whole("Look at the mail.".into()).id;
    keeper.came_of(id);
    keeper.talks();
    keeper.ends(id, Ended::Done("Three are new.".into()));
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.finishes();
    };
    let hears = async {
        let start = Instant::now();
        (keeper.untold().await, start.elapsed().as_secs())
    };
    let told = vec![(id, Told::Done("Three are new.".into()))];
    assert_eq!(join(hears, they).await.0, (told, 1));
    assert!(keeper.untold().now_or_never().is_none(), "each once");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_writes_a_text_knows_what_ran_for_it_and_whether_it_goes_out() {
    let helpers = Helpers {
        writer: true,
        ..Helpers::default()
    };
    let keeper = Keeper::new(helpers, Rc::new(NoScouts), Rc::new(NoNotes), allows);
    keeper.hears(sentence(1, "Write to Ana that I come later, and send it."));
    answers(&keeper, [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))]);
    let work: Rc<dyn Work> = keeper.clone();
    assert!(work.goes_out(1) && !work.goes_out(2) && !work.goes_out(9));
    assert!(work.ran(1).is_empty() && work.ran(9).is_empty());

    assert_eq!(ids(&work.next(Hand::Writer).await), [1]);
    [7, 9].map(|line| work.did(1, Did { line, on: None }));
    assert_eq!(work.ran(1), [7, 9]);
    work.ends(1, done());
    keeper.finishes();
    assert_eq!(ids(&work.next(Hand::Writer).await), [2]);
    assert!(work.goes_out(1), "it has not gone yet");
    work.ends(2, done());
    assert!(!work.goes_out(1));
}

/// The conversation is gone in the middle of it.
#[tokio::test(flavor = "local", start_paused = true)]
async fn what_is_left_waits_until_they_want_it_again() {
    let keeper = heard(&["Open the mail."]);
    let id = keeper.goes_whole("Open the mail.".into()).id;
    keeper.leaves();
    keeper.ends(id, Ended::GivesBack);
    assert_eq!(keeper.left(), ["Open the mail."]);
    assert!(!keeper.is_open() && keeper.next(FIRST).now_or_never().is_none());
    keeper.takes_up();
    assert_eq!(ids(&keeper.next(FIRST).await), [id]);
}
