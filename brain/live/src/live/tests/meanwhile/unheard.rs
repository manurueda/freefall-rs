//! Nobody hears them any more, they take the mouse, they press Esc, or the conversation ends: at any moment.

use super::*;

const TRAIN: &str = "then find the train";
/// While they talk, in the pause, when the model thinks, when a line runs, and while they talk on over it.
const MOMENTS: [usize; 7] = [300, 680, 900, 1_140, 1_400, 1_900, 2_400];

/// Two sentences with a second between them, and lines that take a second each.
async fn two_sentences() -> (WithAList, Vec<i16>) {
    let replies = [
        "press cmd+1\npress cmd+2\nDONE Here.",
        "press cmd+3\nDONE There.",
        "press cmd+4\nDONE",
    ];
    let call = WithAList::start(&["open the mail", TRAIN], replies, [writes([now(10, TRAIN)])]).await;
    call.world.desk.takes.set(Duration::from_secs(1));
    let sound = [speech(600), quiet(1_000), speech(600), quiet(1_000)].concat();
    (call, sound)
}

/// They mute it. What they have said until then counts, and is done to its end.
#[tokio::test(start_paused = true)]
async fn what_was_said_is_done_when_nobody_hears_them_any_more() {
    for at in MOMENTS {
        plays(async {
            let (call, sound) = two_sentences().await;
            call.hear(sound[..24 * at].to_vec()).await;
            let is_over = call.live.finishes();
            tokio::time::timeout(Duration::from_mins(1), is_over)
                .await
                .expect("it ends");
            let ran = call.ran();
            // One sentence was over in the first pause. Before that nobody could tell, and it is for nobody.
            let lines: &[&str] = match at {
                300 | 680 => &[],
                _ => &["press cmd+1", "press cmd+2"],
            };
            assert!(
                ran.starts_with(&lines.iter().map(|line| line.to_string()).collect::<Vec<_>>()),
                "{at}: {ran:?}"
            );
            assert!(call.is_through(), "{at}: {:?}", call.states());
            assert_eq!(call.world.desk.stops.get(), 0);
        })
        .await;
    }
}

/// The question went out in the pause, with the middle of a sentence in it: "Delete the".
#[tokio::test(start_paused = true)]
async fn the_middle_of_a_sentence_is_for_nobody_when_it_has_gone_out_too() {
    for (said, ran) in [
        ("Delete the", vec![]),
        ("Open the mail. Delete the", vec!["press cmd+2"]),
    ] {
        plays(async {
            let replies = ["press cmd+1\nDONE", "press cmd+2\nDONE Here."];
            let call = WithAList::start(&[said], replies, []).await;
            call.hear([speech(600), quiet(1_200)].concat()).await;
            assert_eq!((call.model.turns(), call.ran()), (1, vec![]), "{said}");
            let is_over = call.live.finishes();
            tokio::time::timeout(Duration::from_mins(1), is_over)
                .await
                .expect("it ends");
            assert_eq!(call.ran(), ran, "{said}");
            assert!(call.is_through(), "{said}: {:?}", call.states());
        })
        .await;
    }
}

/// The microphone is open again, and nothing has happened.
#[tokio::test(start_paused = true)]
async fn who_is_heard_again_before_the_end_goes_on() {
    plays(async {
        let (call, sound) = two_sentences().await;
        call.hear(sound[..24 * 1_400].to_vec()).await;
        let is_over = call.live.finishes();
        call.hear(quiet(200)).await;
        drop(is_over);
        call.talks(600, A_WHILE).await;
        assert_eq!(call.ran(), ["press cmd+1", "press cmd+2", "press cmd+3"]);
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// Without a list there is nothing to wait for.
#[tokio::test(start_paused = true)]
async fn without_a_list_it_is_over_at_once_and_their_hands_are_nothing() {
    plays(async {
        let call = Call::start(ok(&["open the mail"]), [PRESS]).await;
        call.live.their_hands();
        assert!(futures_util::FutureExt::now_or_never(call.live.finishes()).is_some());
        call.say().await;
        assert_eq!(call.lines(), ["press tab"]);
    })
    .await;
}

/// The hand lets go, and all of it is done when they have finished.
#[tokio::test(start_paused = true)]
async fn their_hand_on_the_mouse_stops_nothing_for_good() {
    for at in [1_900, 2_100] {
        plays(async {
            let (call, sound) = two_sentences().await;
            let (until, rest) = sound.split_at(24 * at);
            call.hear(until.to_vec()).await;
            assert!(call.world.desk.is_acting());
            call.live.their_hands();
            call.hear(rest[..480].to_vec()).await;
            assert!(!call.world.desk.is_acting(), "{at}: they have the mouse");
            call.ran();
            call.hear(rest[480..24 * 300].to_vec()).await;
            assert_eq!(call.ran(), [""; 0], "{at}: nothing begins in front of them");
            call.hear(rest[24 * 300..].to_vec()).await;
            call.hear(quiet(A_WHILE)).await;
            assert!(!call.ran().is_empty() && call.is_through(), "{at}: {:?}", call.states());
        })
        .await;
    }
    // Nobody is at work.
    plays(async {
        let (call, _) = two_sentences().await;
        call.live.their_hands();
        call.hear(quiet(1_000)).await;
        assert!(call.is_through() && call.ran().is_empty());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn esc_ends_all_of_it_at_any_moment() {
    for at in MOMENTS {
        plays(async {
            let (call, sound) = two_sentences().await;
            call.hear(sound[..24 * at].to_vec()).await;
            call.live.stop();
            call.hear(quiet(200)).await;
            assert!(!call.world.desk.is_acting(), "{at}");
            call.ran();
            call.hear(quiet(A_WHILE)).await;
            assert_eq!(call.ran(), [""; 0], "{at}");
            assert!(call.is_through(), "{at}: {:?}", call.states());
        })
        .await;
    }
}

/// The list outlives it, and nothing on it may wait for a hand that is gone.
#[tokio::test(start_paused = true)]
async fn the_conversation_can_end_at_any_moment() {
    for at in MOMENTS {
        plays(async {
            let (WithAList { call, keeper, .. }, sound) = two_sentences().await;
            call.hear(sound[..24 * at].to_vec()).await;
            let desk = call.world.desk.clone();
            drop(call.live);
            sleep(Duration::from_secs(1)).await;
            assert!(!desk.is_acting(), "{at}");
            let ran = desk.lines.borrow().len();
            sleep(Duration::from_secs(60)).await;
            assert_eq!(desk.lines.borrow().len(), ran, "{at}");
            assert!(!keeper.is_open(), "{at}: {:?}", keeper.shown());
        })
        .await;
    }
}
