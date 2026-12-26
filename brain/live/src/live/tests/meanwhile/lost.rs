//! The internet, the model or the Director is gone, or something comes that nobody has asked for.

use super::*;

const TRAIN: &str = "then find the train";

/// Whatever becomes of the Director, all that they said is done in the end.
#[tokio::test(start_paused = true)]
async fn without_the_director_their_own_words_say_what_to_do() {
    for answer in [Answer::Never, Answer::Fails, writes([Line::Undo(77)])] {
        // The first is still at work when they go on, or nothing has come of it.
        for (first, takes) in [(0, 3_000), (0, 0), (3_000, 0)] {
            plays(async {
                let replies = [
                    after(first, "press cmd+1\nDONE"),
                    "press cmd+2\nDONE".into(),
                    "press cmd+3\nDONE".into(),
                ];
                let answers = [answer.clone(), answer.clone(), answer.clone()];
                let call = WithAList::start(&["open the mail", TRAIN], replies, answers).await;
                call.world.desk.takes.set(Duration::from_millis(takes));
                call.talks(600, 1_000).await;
                call.talks(600, A_WHILE).await;
                assert!(!call.ran().is_empty());
                let last = call.model.prompt(call.model.turns() - 1);
                assert!(last.contains(TRAIN), "{last}");
                assert!(call.is_through(), "{first} {takes}: {:?}", call.states());
            })
            .await;
        }
    }
}

/// They hear once that it waits, and all that they say meanwhile is there when the internet is back.
#[tokio::test(start_paused = true)]
async fn what_they_say_without_internet_is_done_when_it_is_back() {
    plays(async {
        let replies = ["press cmd+1\nDONE Both."; 3];
        let call = WithAList::start(&["open the mail", TRAIN], replies, []).await;
        call.loses_internet().await;
        call.talks(600, 1_000).await;
        assert_eq!(call.told(), [ENGLISH.meanwhile.offline]);
        call.talks(600, 5_000).await;
        assert_eq!((call.model.turns(), call.ran()), (0, vec![]));
        call.world.online.set(true);
        call.hear(quiet(A_WHILE)).await;
        let told = call.model.prompt(0);
        assert!(told.contains("open the mail") && told.contains(TRAIN), "{told}");
        assert_eq!((call.ran(), call.model.turns()), (vec!["press cmd+1".into()], 1));
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// They went on before anything came of the first, and then both of it waited.
#[tokio::test(start_paused = true)]
async fn what_waits_for_the_internet_is_not_told_twice() {
    plays(async {
        let said = ["open the mail", "and book a seat", TRAIN];
        let replies = [after(3_000, "press cmd+1\nDONE"), "press cmd+2\nDONE All.".into()];
        let call = WithAList::start(&said, replies, []).await;
        call.talks(600, 1_000).await;
        call.talks(600, 60).await;
        call.loses_internet().await;
        call.hear(quiet(1_500)).await;
        call.talks(600, 1_500).await;
        assert_eq!((call.ran(), call.model.turns()), (vec![], 1), "it waits");
        call.world.online.set(true);
        call.hear(quiet(A_WHILE)).await;
        let told = call.model.prompt(call.model.turns() - 1);
        for words in ["open the mail", "book a seat", TRAIN] {
            assert_eq!(told.matches(words).count(), 1, "{words}: {told}");
        }
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// Asked at once, the model would do the last before what they had said first.
#[tokio::test(start_paused = true)]
async fn what_they_say_without_internet_comes_after_what_stands_on_the_list() {
    plays(async {
        let said = ["open the mail", TRAIN, "and book a seat"];
        let replies = ["press cmd+1\nDONE", "press cmd+2\nDONE", "press cmd+3\nDONE"];
        let answers = [writes([now(10, TRAIN)]), writes([now(11, "book a seat")])];
        let call = WithAList::start(&said, replies, answers).await;
        call.world.desk.takes.set(Duration::from_secs(3));
        call.talks(600, 1_000).await;
        call.talks(600, 700).await;
        // The first is done without it, and the second waits.
        call.loses_internet().await;
        assert_eq!((call.ran(), call.model.turns()), (vec!["press cmd+1".into()], 1));
        call.talks(600, 3_000).await;
        call.world.online.set(true);
        call.hear(quiet(A_WHILE)).await;
        assert_eq!(call.ran(), ["press cmd+2", "press cmd+3"]);
        assert_eq!(call.model.turns(), 3, "each once");
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}

/// A job that ends, and what an app asks, wait until the hand is through with the list.
#[tokio::test(start_paused = true)]
async fn what_nobody_asked_for_waits_until_the_list_is_done() {
    plays(async {
        let said = ["tidy the desktop", "open the mail", TRAIN];
        let replies = [
            "delegate \"tidy up\"\nDONE On it.",
            "press cmd+1\nDONE Here.",
            "press cmd+2\nDONE There.",
            "It is tidy now.",
        ];
        let call = WithAList::start(&said, replies, [writes([now(10, TRAIN)])]).await;
        let desk = &call.world.desk;
        // It does not act on the screen that the others need.
        desk.jobs_take.set(Duration::from_secs(4));
        call.talks(600, 1_000).await;
        assert_eq!(call.told(), ["On it."]);
        desk.takes.set(Duration::from_secs(2));
        call.talks(600, 1_000).await;
        call.talks(600, A_WHILE).await;
        assert_eq!(call.ran(), ["press cmd+1", "press cmd+2"]);
        assert_eq!(call.told(), ["Here.", "There.", "It is tidy now."]);
        let told = call.model.prompt(3);
        assert!(told.contains("Delegated task #1 ended"), "{told}");
        assert!(call.is_through(), "{:?}", call.states());
    })
    .await;
}
