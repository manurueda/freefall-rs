//! Whether anything came of a question can be read while the hand is at it.

use tokio::time::{Instant, sleep_until};

use super::whole::asks;
use super::*;

const WORDS: &str = "Open the mail.";

/// All their words are one question, which counts after half a second. What the cell says at these moments, in ms since
/// the question went out. `goes_on`: they talk again as soon as it counts.
async fn says_at(stage: &mut Stage, order: Option<Order>, goes_on: bool, moments: &[u64]) -> Vec<bool> {
    let request = asks(&mut stage.mind, WORDS);
    stage.keeper.hears(WORDS);
    let (keeper, begun, given) = (stage.keeper.clone(), stage.hand.has_begun(), SetOnce::new());
    let start = Instant::now();
    let they_talk = async {
        sleep(ms(500)).await;
        given.set(goes_whole(&keeper, WORDS)).unwrap();
        if goes_on {
            keeper.changes(|list| list.talks());
        }
    };
    let looks = async {
        let mut said = vec![];
        for moment in moments {
            sleep_until(start + ms(*moment)).await;
            said.push(begun.get());
        }
        said
    };
    let work = async {
        stage
            .hand
            .whole(&mut stage.mind, order, Some(&request), true, &given)
            .await;
        pending::<Infallible>().await
    };
    let Err(((), said)) = unless(join(they_talk, looks), work).await;
    said
}

/// It takes a second.
fn comes_to(came: Ordered) -> Option<Order> {
    Some(Order {
        is_harmless: false,
        acts: true,
        run: Box::pin(async move {
            sleep(ms(1_000)).await;
            came
        }),
    })
}

#[tokio::test(start_paused = true)]
async fn it_is_so_from_the_moment_when_a_line_or_an_order_begins() {
    let unknown = Ordered::Unknown {
        why: "There is none.".into(),
        tried: None,
    };
    let line = || after(ms(1_000), "press cmd+1\nDONE");
    for (order, says) in [
        // The reply is there after a second, and its line takes another one.
        (None, vec![(400, false), (900, false), (1_100, true), (2_600, true)]),
        (
            comes_to(Ordered::Done("press tab (ok)".into())),
            vec![(400, false), (600, true), (1_600, true)],
        ),
        // Nothing here is called so, and the model reads what they mean.
        (
            comes_to(unknown),
            vec![(400, false), (600, true), (1_600, false), (2_600, true)],
        ),
        (comes_to(Ordered::Nothing), vec![(600, true), (1_600, false)]),
    ] {
        let mut stage = Stage::new([line()]);
        stage.world.desk.takes.set(ms(1_000));
        let (moments, says): (Vec<u64>, Vec<bool>) = says.into_iter().unzip();
        assert_eq!(says_at(&mut stage, order, false, &moments).await, says, "{moments:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_word_counts_as_soon_as_they_see_it() {
    let gone = || Script::from(ModelError::other("it is signed out"));
    for (reply, goes_on, says) in [
        (after(ms(1_000), "DONE At five."), false, [(900, false), (1_100, true)]),
        // It has not ended: it waits for something that the screen does not show yet.
        ("One moment.\nLOOK".into(), false, [(400, false), (600, true)]),
        ("failed \"I see no mail.\"".into(), false, [(400, false), (600, true)]),
        // Whoever runs the hand tells them this.
        (gone(), false, [(400, false), (600, true)]),
        // And nobody shows anything while they talk.
        (after(ms(1_000), "DONE At five."), true, [(900, false), (1_100, false)]),
        ("failed \"I see no mail.\"".into(), true, [(400, false), (600, false)]),
        (gone(), true, [(400, false), (600, false)]),
        // It had nothing to say.
        ("SILENT".into(), false, [(400, false), (600, false)]),
    ] {
        let mut stage = Stage::new([reply.clone()]);
        let (moments, says): (Vec<u64>, Vec<bool>) = says.into_iter().unzip();
        let said = says_at(&mut stage, None, goes_on, &moments).await;
        assert_eq!(said, says, "{reply:?} {goes_on}");
    }
}

/// Then they hear that, so it has begun.
#[tokio::test(start_paused = true)]
async fn it_is_so_without_internet_and_when_the_model_takes_long() {
    let mut stage = Stage::new(["press cmd+1\nDONE"]);
    stage.world.online.set(false);
    // Another network may come at once.
    let moments = [1_900, 2_100];
    assert_eq!(says_at(&mut stage, None, false, &moments).await, [false, true]);
    let mut stage = Stage::new([after(Duration::from_secs(20), "press cmd+1\nDONE")]);
    let moments = [6_400, 6_600, 21_000];
    assert_eq!(says_at(&mut stage, None, false, &moments).await, [false, true, true]);
}

/// The gate refuses it, and nothing of it ran.
#[tokio::test(start_paused = true)]
async fn a_line_that_only_waits_has_not_begun() {
    for (reply, says) in [("press enter\nDONE", false), ("press cmd+n\npress enter\nDONE", true)] {
        let mut stage = Stage::new([reply]);
        stage.session.sends("press enter");
        let said = says_at(&mut stage, None, true, &[400, 600, 9_000]).await;
        assert_eq!(said, [false, says, says], "{reply}");
        assert_eq!(stage.keeper.ended(), [held(1, Why::Sends)]);
    }
    // And once it goes out it has.
    let mut stage = Stage::new(["press enter\nDONE"]);
    stage.session.sends("press enter");
    let (keeper, begun) = (stage.keeper.clone(), stage.hand.has_begun());
    let play = async {
        keeper.says("Send it.", [now(1, "send it")]);
        a_while().await;
        assert!(!begun.get());
        keeper.finishes();
        a_while().await;
        assert!(begun.get());
    };
    stage.works(play).await;
}

/// It is one cell as long as the hand lives, whoever asks for it and when.
#[tokio::test(start_paused = true)]
async fn each_question_begins_with_nothing() {
    let slow = |reply| after(ms(1_000), reply);
    let mut stage = Stage::new([slow("press cmd+1\nDONE"), slow("press cmd+2\nDONE")]);
    let (keeper, begun) = (stage.keeper.clone(), stage.hand.has_begun());
    assert!(!begun.get(), "nobody has asked anything");
    let play = async {
        for (id, step) in [(1, "open the mail"), (2, "open the notes")] {
            keeper.says("And that.", [now(id, step)]);
            sleep(ms(500)).await;
            assert!(!begun.get(), "{step}");
            sleep(ms(1_000)).await;
            assert!(begun.get(), "{step}");
        }
    };
    stage.works(play).await;
    assert_eq!(stage.session.ran(), ["1: press cmd+1", "2: press cmd+2"]);
    assert!(Rc::ptr_eq(&begun, &stage.hand.has_begun()) && Rc::ptr_eq(&begun, &stage.mind.begun));
}
