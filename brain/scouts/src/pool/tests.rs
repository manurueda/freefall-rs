mod at_random;

use std::collections::HashMap;

use dardo_kernel::noted::Kept;
use dardo_list::{Place, Within};
use futures_util::FutureExt;
use tokio::task::yield_now;
use tokio::time::sleep;

use super::*;

const MUSEUM: &str = "when does the museum close on Sunday";
const FERRY: &str = "when does the last ferry leave";
const TRAIN: &str = "which platform has the night train";
const TOWER: &str = "how high is the old tower";
const BRIDGE: &str = "is the bridge open today";
const FIVE: [&str; 5] = [MUSEUM, FERRY, TRAIN, TOWER, BRIDGE];
/// Nobody has to go out for this one.
const KNOWN: &str = "the page of the museum";
const MINUTE: u64 = 60_000;

/// After so many milliseconds one is back with that.
type Comes = (&'static str, u64, Result<Finding, String>);

/// Plays whoever looks something up, and counts them.
#[derive(Default)]
struct Played {
    /// With what is not in here nobody ever comes back.
    script: HashMap<&'static str, (u64, Result<Finding, String>)>,
    /// What nobody has to go out for, by the name of its page.
    known: Cell<&'static str>,
    /// What somebody went out for, in that order.
    asked: RefCell<Vec<String>>,
    /// What somebody is at now.
    at_work: RefCell<Vec<String>>,
    /// The most that ever were at work at the same time.
    most: Cell<usize>,
}

impl Looks for Played {
    fn at_once(&self, quest: &Quest) -> Option<Finding> {
        (quest.asks == KNOWN).then(|| page(self.known.get()))
    }

    fn look<'a>(&'a self, quest: &'a Quest, used: &'a Cell<Tokens>) -> LocalBoxFuture<'a, Result<Finding, String>> {
        Box::pin(async move {
            self.asked.borrow_mut().push(quest.asks.clone());
            self.at_work.borrow_mut().push(quest.asks.clone());
            self.most.set(self.most.get().max(self.at_work.borrow().len()));
            let _at_work = AtWork(self, &quest.asks);
            used.set(tokens(0));
            let Some((after, came)) = self.script.get(quest.asks.as_str()) else {
                return pending().await;
            };
            sleep(Duration::from_millis(*after)).await;
            used.set(tokens(40));
            came.clone()
        })
    }
}

/// One is, until this is dropped.
struct AtWork<'a>(&'a Played, &'a str);

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        self.0.at_work.borrow_mut().retain(|asks| asks != self.1);
    }
}

struct World {
    looks: Rc<Played>,
    notes: Rc<Kept>,
    pool: Pool,
}

impl World {
    fn new(script: impl IntoIterator<Item = Comes>) -> World {
        let script = script.into_iter().map(|(asks, after, came)| (asks, (after, came)));
        let looks = Rc::new(Played {
            script: script.collect(),
            ..Played::default()
        });
        let notes = Rc::new(Kept::default());
        World {
            pool: Pool::new(looks.clone(), notes.clone()),
            looks,
            notes,
        }
    }

    /// That is all that somebody wants to know now. The scouts hear it, and no time passes.
    async fn wants(&self, all: &[&str]) {
        let all: Vec<Quest> = all.iter().map(|asks| quest(asks)).collect();
        self.pool.wants(&all);
        yield_now().await;
    }

    fn found(&self, asks: &str) -> Option<Finding> {
        self.pool.found(&quest(asks))
    }

    /// What somebody went out for since the last time.
    fn asked(&self) -> Vec<String> {
        self.looks.asked.take()
    }

    fn at_work(&self) -> usize {
        self.looks.at_work.borrow().len()
    }

    /// What was noted since the last time.
    fn noted(&self) -> Vec<Noted> {
        self.notes.take().into_iter().map(|(_, noted)| noted).collect()
    }
}

fn quest(asks: &str) -> Quest {
    Quest {
        asks: asks.into(),
        within: Within::Web,
    }
}

fn page(name: &str) -> Finding {
    Finding::Place(Place::Page(format!("https://{name}.example/")))
}

fn tokens(output: u64) -> Tokens {
    Tokens {
        input: 9000,
        output,
        ..Tokens::default()
    }
}

fn goes(number: u8) -> Noted {
    Noted::Asked {
        who: Who::Scout(number),
        sentences: 0,
    }
}

fn ends(number: u8, how: Answer, output: u64) -> Noted {
    Noted::Answered {
        who: Who::Scout(number),
        how,
        tokens: Some(tokens(output)),
    }
}

async fn after(ms: u64) {
    sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn four_go_at_once_and_the_fifth_when_one_is_back() {
    let world = World::new([(TRAIN, 3000, Ok(page("train")))]);
    assert_eq!(world.found(TRAIN), None, "nobody has asked for it");
    world.wants(&FIVE).await;
    assert_eq!(world.asked(), FIVE[..4]);
    after(2999).await;
    assert_eq!(world.found(TRAIN), None, "it is out");
    assert_eq!(world.found(BRIDGE), None, "it waits for a place");
    assert_eq!(world.asked(), [""; 0]);
    after(2).await;
    assert_eq!(world.found(TRAIN), Some(page("train")));
    assert_eq!(world.asked(), [BRIDGE]);
    assert_eq!((world.at_work(), world.looks.most.get()), (4, 4));
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn the_same_question_has_one_scout_however_often_it_is_wanted() {
    let world = World::new([(MUSEUM, 2000, Ok(page("museum")))]);
    world.wants(&[MUSEUM, FERRY, MUSEUM]).await;
    world.wants(&[FERRY, MUSEUM]).await;
    assert_eq!(world.at_work(), 2);
    after(3000).await;
    world.wants(&[FERRY, FERRY, TRAIN, MUSEUM]).await;
    assert_eq!(world.found(MUSEUM), Some(page("museum")));
    assert_eq!(world.asked(), [MUSEUM, FERRY, TRAIN]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn a_question_that_changes_stops_its_scout_after_a_second() {
    let world = World::new([(MUSEUM, 1500, Ok(page("museum")))]);
    world.wants(&[MUSEUM]).await;
    world.wants(&[FERRY]).await;
    assert_eq!(world.asked(), [MUSEUM, FERRY]);
    after(999).await;
    // What else is wanted meanwhile gives it no more time.
    world.wants(&[FERRY, TRAIN]).await;
    assert_eq!(world.at_work(), 3);
    after(2).await;
    assert_eq!(world.at_work(), 2);
    after(1000).await;
    assert_eq!(world.found(MUSEUM), None, "it left nothing");
    assert!(world.pool.changed().now_or_never().is_none(), "nobody has come back");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_wants_it_again_within_the_second_has_lost_nothing() {
    // It is still at work by then, or came back just when nobody wanted it.
    for takes in [2000, 1200] {
        let world = World::new([(MUSEUM, takes, Ok(page("museum")))]);
        world.wants(&[MUSEUM]).await;
        after(1000).await;
        world.wants(&[FERRY]).await;
        after(900).await;
        world.wants(&[FERRY, MUSEUM]).await;
        after(200).await;
        assert_eq!(world.found(MUSEUM), Some(page("museum")), "{takes}");
        assert_eq!(world.asked(), [MUSEUM, FERRY], "{takes}");
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn all_stop_at_once_when_nobody_wants_anything() {
    let world = World::new([]);
    world.wants(&FIVE).await;
    world.wants(&[]).await;
    assert_eq!(world.at_work(), 0);
    assert_eq!(world.asked(), FIVE[..4], "the fifth never went");

    // Also when something else is wanted in the same moment.
    world.wants(&[MUSEUM]).await;
    world.pool.wants(&[]);
    world.wants(&[FERRY]).await;
    assert_eq!(world.asked(), [MUSEUM, FERRY]);
    assert_eq!(world.at_work(), 1);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_waits_takes_the_place_of_one_that_nobody_wants() {
    let world = World::new([]);
    world.wants(&FIVE[..4]).await;
    world.wants(&[MUSEUM, TRAIN, TOWER]).await;
    after(500).await;
    world.wants(&[TRAIN, TOWER]).await;
    assert_eq!(world.at_work(), 4);
    world.noted();
    world.wants(&[TRAIN, TOWER, BRIDGE]).await;
    assert_eq!(world.asked(), FIVE);
    assert_eq!((world.at_work(), world.looks.most.get()), (4, 4));
    // The one of the ferry had been out in vain for longer.
    assert_eq!(world.noted(), [ends(1, Answer::ThrownAway, 0), goes(1)]);
    after(1001).await;
    assert_eq!(world.noted(), [ends(0, Answer::ThrownAway, 0)]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_is_there_again_until_five_minutes_after_they_wanted_it() {
    let world = World::new([(MUSEUM, 1000, Ok(page("museum")))]);
    world.wants(&[MUSEUM]).await;
    after(20 * MINUTE).await;
    world.wants(&[FERRY]).await;
    after(4 * MINUTE).await;
    world.wants(&[MUSEUM]).await;
    assert_eq!(world.found(MUSEUM), Some(page("museum")));
    assert_eq!(world.asked(), [MUSEUM, FERRY]);

    world.wants(&[FERRY]).await;
    after(4 * MINUTE).await;
    world.wants(&[TRAIN]).await;
    after(2 * MINUTE).await;
    assert_eq!(world.found(MUSEUM), None);
    world.wants(&[MUSEUM]).await;
    assert_eq!(world.found(MUSEUM), None);
    assert_eq!(world.asked(), [TRAIN, MUSEUM]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_nobody_found_is_looked_up_again_the_next_time() {
    for came in [
        Ok(Finding::Nothing("no page says it".into())),
        Err("no page says it".into()),
    ] {
        let world = World::new([(MUSEUM, 1000, came)]);
        world.wants(&[MUSEUM]).await;
        after(2000).await;
        world.wants(&[FERRY, MUSEUM]).await;
        assert_eq!(world.found(MUSEUM), Some(Finding::Nothing("no page says it".into())));
        assert_eq!(world.asked(), [MUSEUM, FERRY], "somebody has wanted it all the time");
        world.wants(&[FERRY]).await;
        assert_eq!(world.found(MUSEUM), None);
        world.wants(&[FERRY, MUSEUM]).await;
        assert_eq!(world.asked(), [MUSEUM]);
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_waits_hears_of_everybody_who_is_back() {
    let world = World::new([
        (MUSEUM, 1000, Ok(page("museum"))),
        (FERRY, 2000, Ok(page("ferry"))),
        (TRAIN, 5000, Ok(page("train"))),
        (TOWER, 6000, Ok(page("tower"))),
    ]);
    let start = Instant::now();
    world.wants(&FIVE[..4]).await;
    assert!(world.pool.changed().now_or_never().is_none(), "nobody is back");

    after(3000).await;
    assert!(world.pool.changed().now_or_never().is_some());
    assert!(world.found(MUSEUM).is_some() && world.found(FERRY).is_some());
    assert!(world.pool.changed().now_or_never().is_none(), "both could be read");

    world.pool.changed().await;
    assert_eq!(start.elapsed().as_millis(), 5000);
    assert!(world.found(TRAIN).is_some());

    // Whoever gave up waiting just then hears of it the next time.
    let mut waits = world.pool.changed();
    assert!((&mut waits).now_or_never().is_none());
    after(2000).await;
    drop(waits);
    assert!(world.pool.changed().now_or_never().is_some());
    assert!(world.found(TOWER).is_some());
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn all_of_them_go_with_the_pool() {
    let world = World::new([]);
    world.wants(&[MUSEUM, FERRY]).await;
    assert_eq!(world.noted(), [goes(0), goes(1)]);
    let World { looks, notes, pool } = world;
    drop(pool);
    yield_now().await;
    assert!(looks.at_work.borrow().is_empty());
    let noted: Vec<Noted> = notes.take().into_iter().map(|(_, noted)| noted).collect();
    assert_eq!(noted, [ends(0, Answer::ThrownAway, 0), ends(1, Answer::ThrownAway, 0)]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn each_is_noted_when_it_goes_out_and_once_when_it_is_over() {
    let world = World::new([
        (MUSEUM, 1000, Ok(page("museum"))),
        (FERRY, 2000, Ok(Finding::Nothing("no page says it".into()))),
        (TRAIN, 3000, Err("no connection".into())),
    ]);
    let start = Instant::now();
    world.wants(&FIVE).await;
    after(3500).await;
    world.wants(&[BRIDGE]).await;
    world.wants(&[BRIDGE, FERRY]).await;
    after(1500).await;
    world.wants(&[]).await;
    let noted = world.notes.take().into_iter();
    let noted: Vec<_> = noted.map(|(at, noted)| ((at - start).as_millis(), noted)).collect();
    assert_eq!(
        noted,
        [
            (0, goes(0)),
            (0, goes(1)),
            (0, goes(2)),
            (0, goes(3)),
            (1000, ends(0, Answer::Used, 40)),
            (1000, goes(0)),
            (2000, ends(1, Answer::ThrownAway, 40)),
            (3000, ends(2, Answer::Failed, 40)),
            (3500, goes(1)),
            (4500, ends(3, Answer::ThrownAway, 0)),
            (5000, ends(0, Answer::ThrownAway, 0)),
            (5000, ends(1, Answer::ThrownAway, 0)),
        ]
    );
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn nobody_goes_out_for_what_nobody_wants() {
    let world = World::new([]);
    after(10 * MINUTE).await;
    world.wants(&[]).await;
    after(10 * MINUTE).await;
    assert_eq!(world.asked(), [""; 0]);
    assert!(world.noted().is_empty());
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_is_known_at_once_takes_no_place() {
    let world = World::new([]);
    world.looks.known.set("museum");
    assert_eq!(world.found(KNOWN), None, "nobody has asked for it");
    let all = [KNOWN, MUSEUM, FERRY, TRAIN, TOWER];
    world.pool.wants(&all.map(quest));
    assert_eq!(world.found(KNOWN), Some(page("museum")), "nobody waits for it");
    yield_now().await;
    assert_eq!(world.asked(), all[1..]);
    assert_eq!(world.noted(), [goes(0), goes(1), goes(2), goes(3)]);
    assert!(world.pool.changed().now_or_never().is_none(), "nobody has come back");

    // It costs nothing to know it anew, and it can be something else by then.
    world.looks.known.set("gallery");
    world.wants(&all).await;
    assert_eq!(world.found(KNOWN), Some(page("museum")), "somebody still wants it");
    world.wants(&all[1..]).await;
    world.wants(&all).await;
    assert_eq!(world.found(KNOWN), Some(page("gallery")));
}
