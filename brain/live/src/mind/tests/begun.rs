//! Whoever runs the mind can read whether anything came of the request while the mind is at it.

use super::*;

/// It takes a second.
fn comes_to(came: Ordered) -> Option<Order> {
    Some(Order {
        is_harmless: false,
        acts: true,
        run: Box::pin(async move {
            sleep(Duration::from_secs(1)).await;
            came
        }),
    })
}

/// It begins to answer after so many seconds, and writes these pieces, one a second.
fn after(seconds: u64, pieces: &[&str]) -> Script {
    Script {
        deltas: pieces.iter().map(|&piece| piece.into()).collect(),
        before_first: Duration::from_secs(seconds),
        between: Duration::from_secs(1),
        ..Script::default()
    }
}

/// Wherever the work is dropped: what stood in the cell until then is what is true after that.
#[tokio::test(start_paused = true)]
async fn at_each_moment_it_says_what_shows_once_the_work_is_dropped() {
    let lines = || after(1, &["press tab\npress enter\n", "DONE"]);
    let cases: [&dyn Fn(&World) -> (Option<Order>, Script); 6] = [
        &|_| (None, lines()),
        &|_| (comes_to(Ordered::Done("press tab (ok)".into())), lines()),
        &|_| {
            let unknown = Ordered::Unknown {
                why: "There is none.".into(),
                tried: None,
            };
            (comes_to(unknown), lines())
        },
        &|world| {
            world.desk.first.replace(Some(OPEN.into()));
            (None, after(3, &["press tab\n", "DONE"]))
        },
        // They are told that it takes long, and then it begins with half a line.
        &|_| (None, after(8, &["press", " tab\n", "DONE"])),
        &|world| {
            world.online.set(false);
            (None, lines())
        },
    ];
    for (case, prepares) in cases.iter().enumerate() {
        let mut seen = vec![];
        for half_seconds in 0..24 {
            let world = World::new();
            world.desk.takes.set(Duration::from_secs(1));
            let (order, reply) = prepares(&world);
            let model = ScriptedModel::new([reply]);
            let mut mind = mind(&world, &model);
            let request = Request {
                words: "go to the next one".into(),
                goes_on: false,
                interrupted: None,
            };
            let begun = mind.begun.clone();
            let sure = SetOnce::new_with(Some(()));
            let work = mind.carry_out(order, Some(&request), true, &sure);
            let _ = timeout(Duration::from_millis(500 * half_seconds + 250), work).await;
            assert_eq!(begun.get(), !mind.did_nothing(), "case {case}, {half_seconds}");
            seen.push(begun.get());
        }
        assert!(seen.contains(&true), "case {case}: something came of it");
    }
}

/// So whoever talks with them goes on as ever: what they say next is a part of what they asked for.
#[tokio::test(start_paused = true)]
async fn a_word_that_they_saw_is_no_line() {
    let (world, model) = (World::new(), ScriptedModel::new(["One moment.\nLOOK"]));
    let mut mind = mind(&world, &model);
    mind.history.tell("open the film");
    let sure = SetOnce::new_with(Some(()));
    let work = mind.answer("open the film", None, true, &sure);
    assert!(timeout(Duration::from_millis(500), work).await.is_err());
    assert_eq!(world.desk.news.take(), [says("One moment.")]);
    assert!(mind.did_nothing() && mind.begun.get());
}
