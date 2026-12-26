use dardo_list::{Line, Part, Quest, Within};
use futures_util::FutureExt;
use futures_util::future::join;
use tokio::time::{Instant, sleep, timeout};

use super::*;
use crate::operator::stage::{HAND, Keeper, Stage, at_the_end, change, done, ms, now};

/// The clock stands still, so without a limit a test would wait for ever for what nobody gives out.
async fn gets(in_hand: &InHand) -> Vec<Given> {
    let given = timeout(ms(100), in_hand.next()).await;
    given.expect("there is something to do")
}

/// Two parts are under way, and they have finished or still talk.
async fn two(have_finished: bool) -> (Stage, InHand) {
    let stage = Stage::new(["DONE"]);
    let lines = [now(1, "open the mail"), now(2, "play some music")];
    stage.keeper.says("Open the mail and play some music.", lines);
    if have_finished {
        stage.keeper.finishes();
    }
    let in_hand = InHand::new(HAND, stage.keeper.clone(), stage.session.clone());
    assert!(
        in_hand.is_empty() && in_hand.has_finished(),
        "nobody works for the list"
    );
    in_hand.keeps(gets(&in_hand).await);
    assert_eq!(
        (in_hand.now(), stage.session.now.get()),
        (None, None),
        "it has not begun"
    );
    assert_eq!(in_hand.begins().len(), 2);
    (stage, in_hand)
}

#[tokio::test(start_paused = true)]
async fn no_line_is_for_nobody_until_the_reply_is_over() {
    let (stage, in_hand) = two(true).await;
    let is_for = |id| assert_eq!((in_hand.now(), stage.session.now.get()), (id, id));
    is_for(Some(1));
    assert_eq!(
        in_hand.left(),
        [(1, "open the mail".into()), (2, "play some music".into())]
    );
    in_hand.crosses_off(1, Ended::Done("".into()));
    is_for(Some(2));
    assert!(
        in_hand
            .unticked()
            .unwrap()
            .starts_with("Still on the list: 2. \"play some music\". Cross off")
    );
    in_hand.crosses_off(2, Ended::Done("".into()));
    is_for(Some(2));
    assert_eq!((in_hand.left(), in_hand.unticked()), (vec![], None));
    assert_eq!(stage.keeper.ended(), [done(1, "")]);
    in_hand.is_done("There it is.".into());
    is_for(None);
    assert_eq!(stage.keeper.ended(), [done(2, "There it is.")]);
}

#[tokio::test(start_paused = true)]
async fn it_knows_as_soon_as_they_have_finished() {
    let (stage, in_hand) = two(false).await;
    let begins = Instant::now();
    let they_talk = async {
        assert!(!in_hand.has_finished() && in_hand.finishes().now_or_never().is_none());
        sleep(ms(700)).await;
        stage.keeper.finishes();
    };
    // The hand listens all the time.
    let news = timeout(ms(2_000), in_hand.news());
    let finishes = async {
        in_hand.finishes().await;
        assert_eq!(begins.elapsed().as_millis(), 700);
    };
    join(join(they_talk, news), finishes).await;
    assert!(in_hand.has_finished());
}

/// What the list gives out while a command waits, and whether that goes on.
async fn goes_on(play: impl FnOnce(&Keeper)) -> Result<(), Vec<Id>> {
    let (stage, in_hand) = two(true).await;
    stage.keeper.says("Wait.", []);
    let mut holds = Box::pin(in_hand.holds(Why::Sends));
    assert!(holds.as_mut().now_or_never().is_none());
    assert!(in_hand.is_holding() && in_hand.now() == Some(1));
    // The second one leads nowhere and may begin before that, so somebody else has it by now.
    let gone = stage
        .keeper
        .changes(|list| list.next(Hand::Operator(1), Instant::now()).0);
    assert_eq!(gone.len(), 1);
    play(&stage.keeper);
    stage.keeper.finishes();
    let goes_on = in_hand.lets_go(gets(&in_hand).await);
    assert_eq!(
        holds.now_or_never().is_some(),
        goes_on.is_ok(),
        "it waits until the hand lets it go"
    );
    goes_on.map_err(|next| next.iter().map(|given| given.id).collect())
}

#[tokio::test(start_paused = true)]
async fn a_command_goes_on_only_with_all_that_its_reply_is_for() {
    let back = |keeper: &Keeper| Work::ends(keeper, 2, Ended::GivesBack);
    assert_eq!(goes_on(back).await, Ok(()));
    let more = |keeper: &Keeper| {
        back(keeper);
        keeper.says("And close it.", [at_the_end(3, "close it")]);
    };
    assert_eq!(goes_on(more).await, Ok(()));
    let is_done = |keeper: &Keeper| Work::ends(keeper, 2, Ended::Done("".into()));
    assert_eq!(
        goes_on(is_done).await,
        Err(vec![1]),
        "somebody else has done the other one"
    );
    let is_another = |keeper: &Keeper| {
        back(keeper);
        keeper.says("Some jazz.", [change(2, "play some jazz")]);
    };
    assert_eq!(goes_on(is_another).await, Err(vec![1, 2]));
}

/// A text comes in their own words, so it is a question of its own after the others.
#[tokio::test(start_paused = true)]
async fn what_it_has_not_begun_with_goes_back_alone() {
    let stage = Stage::new(["DONE"]);
    let writes = |words: &str| Line::Add(3, Part::Words(words.into()));
    let lines = [
        now(1, "open the mail"),
        now(2, "find the bill"),
        Line::Text(3, "Ana".into()),
        writes("I come later."),
    ];
    stage.keeper.says(
        "Open the mail, find the bill and write to Ana that I come later.",
        lines,
    );
    stage.keeper.finishes();
    let in_hand = InHand::new(HAND, stage.keeper.clone(), stage.session.clone());
    in_hand.keeps(gets(&in_hand).await);
    assert_eq!(in_hand.begins().len(), 2);
    stage.keeper.says("At nine.", [writes("At nine.")]);
    let news = timeout(ms(100), in_hand.news()).await;
    assert!(matches!(news, Ok((3, Turn::Changes(What::Whole(_))))), "{news:?}");
    assert!(in_hand.leaves(3) && !in_hand.leaves(1));
    assert_eq!(
        (stage.keeper.ended(), in_hand.now()),
        (vec![(3, Ended::GivesBack)], Some(1))
    );
    // And when all is dropped, nothing is left.
    in_hand.gives_back();
    let both = [1, 2].map(|id| (id, Ended::GivesBack));
    assert_eq!((stage.keeper.ended(), in_hand.is_empty()), (both.into(), true));
    let news = timeout(ms(100), in_hand.news()).await;
    assert!(news.is_err(), "it has nothing to hear of");
}

/// Two are under way, and it has a third one that it has not begun with.
async fn three(have_finished: bool) -> (Stage, InHand) {
    let (stage, in_hand) = two(have_finished).await;
    let given = Given {
        id: 3,
        what: What::Do("open the map".into()),
        said: String::new(),
        is_named: true,
        found: vec![],
        undoes: vec![],
    };
    in_hand.keeps(vec![given]);
    (stage, in_hand)
}

/// Only the first one was a question to them.
#[tokio::test(start_paused = true)]
async fn what_they_were_asked_about_ends_so_and_all_others_go_back() {
    let back = |id| (id, Ended::GivesBack);
    let (stage, in_hand) = three(true).await;
    in_hand.asks();
    let asks = (1, Ended::Asks("".into()));
    assert_eq!(stage.keeper.ended(), [asks, back(2), back(3)]);
    assert!(in_hand.is_empty() && stage.session.now.get().is_none());
    // They were not asked about a command that only waits.
    let (stage, in_hand) = two(false).await;
    assert!(in_hand.holds(Why::Sends).now_or_never().is_none());
    let waits = (1, Ended::Waits(Hold::Gate(Why::Sends)));
    assert_eq!(stage.keeper.ended(), [waits, back(2)]);
    in_hand.asks();
    assert_eq!(stage.keeper.ended(), [back(1)]);
    assert!(in_hand.is_empty() && !in_hand.is_holding());
}

/// Nobody else would do what it has not begun with, so of that the list has to hear.
#[tokio::test(start_paused = true)]
async fn what_is_forgotten_ends_without_a_word() {
    let (stage, in_hand) = three(true).await;
    in_hand.forgets();
    assert_eq!(stage.keeper.ended(), [(3, Ended::GivesBack)]);
    assert!(in_hand.is_empty() && stage.session.now.get().is_none());
    let (stage, in_hand) = two(false).await;
    assert!(in_hand.holds(Why::Sends).now_or_never().is_none());
    stage.keeper.ended();
    in_hand.forgets();
    assert!(stage.keeper.ended().is_empty() && in_hand.is_empty() && !in_hand.is_holding());
}

#[tokio::test(start_paused = true)]
async fn it_is_in_the_way_only_while_a_command_waits() {
    let (_stage, in_hand) = two(false).await;
    assert!(in_hand.gives_way().now_or_never().is_none());
    assert!(!in_hand.is_in_the_way(), "nobody asks for the turn of one that acts");
    for _ in 0..2 {
        assert!(in_hand.holds(Why::Sends).now_or_never().is_none());
        assert!(!in_hand.is_in_the_way());
        assert!(in_hand.gives_way().now_or_never().is_none());
        assert!(in_hand.is_in_the_way());
    }
    in_hand.gives_back();
    assert!(!in_hand.is_in_the_way());
}

#[test]
fn what_goes_back_and_all_their_words_are_done_alone() {
    let given = |what: What, undoes: &[u64]| Given {
        id: 1,
        what,
        said: String::new(),
        is_named: true,
        found: vec![],
        undoes: undoes.into(),
    };
    let step = || given(What::Do("open the mail".into()), &[]);
    let whole = || given(What::Whole("Open the mail.".into()), &[]);
    let back = || given(What::Do("open the mail".into()), &[4]);
    for (all, first) in [
        (vec![], 0),
        (vec![step(), step()], 2),
        (vec![step(), whole(), step()], 1),
        (vec![whole(), step()], 1),
        (vec![back(), step()], 1),
        (vec![step(), step(), back()], 2),
    ] {
        assert_eq!(in_one_go(&all), first, "{all:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn each_thing_has_words_for_the_model() {
    let quest = Quest {
        asks: "when does the train leave".into(),
        within: Within::Web,
    };
    let stage = Stage::new(["DONE"]);
    let writes = [
        Line::Text(1, "Ana".into()),
        Line::Add(1, Part::Words("I come later.".into())),
    ];
    stage.keeper.says("Write to Ana that I come later.", writes);
    let text = stage.keeper.changes(|list| list.get(1).unwrap().what.clone());
    for (what, says) in [
        (What::Do("open the mail".into()), "open the mail"),
        (What::Whole("Open the mail.".into()), "Open the mail."),
        (What::Answer("what time is it".into()), "answer them: what time is it"),
        (What::Find(quest), "find out: when does the train leave"),
        (text, "write to Ana: I come later."),
        (What::Send(2), "send it"),
    ] {
        assert_eq!(words(&what), says);
    }
}
