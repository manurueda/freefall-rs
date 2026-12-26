//! However often it changes what is wanted, and whoever comes back meanwhile: what holds
//! for the pool holds after each change.

use super::*;

const WALKS: u64 = 30;
const CHANGES: usize = 100;
const TRAM: &str = "where does the tram stop";
const BOAT: &str = "how much is the boat";
const SEVEN: [&str; 7] = [MUSEUM, FERRY, TRAIN, TOWER, BRIDGE, TRAM, BOAT];

/// It falls the same way each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: u64) -> u64 {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn the_rules_hold_whatever_is_wanted_and_when() {
    let mut most = 0;
    for seed in 0..WALKS {
        most = most.max(walk(seed).await);
    }
    assert_eq!(most, 4, "at the same time, in all of them");
}

/// How many were out at the same time, at most.
async fn walk(seed: u64) -> usize {
    let mut dice = Dice(seed);
    // With the tram and the boat nobody ever comes back.
    let script: Vec<Comes> = FIVE
        .into_iter()
        .map(|asks| {
            let came = match dice.roll(4) {
                0 => Ok(Finding::Nothing("no page says it".into())),
                1 => Err("no connection".into()),
                _ => Ok(page("museum")),
            };
            (asks, 1 + dice.roll(4000), came)
        })
        .collect();
    let world = World::new(script);
    let mut last_wanted = HashMap::new();
    for _ in 0..CHANGES {
        let all: Vec<&str> = SEVEN.into_iter().filter(|_| dice.roll(2) == 0).collect();
        world.wants(&all).await;
        // Now and then for so long that no answer is kept.
        let rest = [dice.roll(1500), 6 * MINUTE][usize::from(dice.roll(10) == 0)];
        for ms in [0, rest] {
            after(ms).await;
            yield_now().await;
            last_wanted.extend(all.iter().map(|asks| (*asks, Instant::now())));
            holds(seed, &world, &all, &last_wanted);
        }
    }
    world.wants(&[]).await;
    each_ends_once(seed, world.noted());
    world.looks.most.get()
}

/// `last_wanted`: when somebody wanted each of them the last time.
fn holds(seed: u64, world: &World, all: &[&str], last_wanted: &HashMap<&str, Instant>) {
    let at_work = world.looks.at_work.borrow();
    for asks in at_work.iter() {
        let is_one = at_work.iter().filter(|other| *other == asks).count() == 1;
        let is_in_time = !all.is_empty() && last_wanted[asks.as_str()].elapsed() < GRACE;
        assert!(is_one && is_in_time, "walk {seed}: {asks}");
    }
    let has_no_place = at_work.len() == 4 && at_work.iter().all(|asks| all.contains(&asks.as_str()));
    for asks in all {
        let is_out = at_work.iter().any(|other| other == asks);
        assert!(
            is_out || has_no_place || world.found(asks).is_some(),
            "walk {seed}: nobody goes out for {asks}"
        );
    }
}

/// Each takes the lowest number that is free, and gives it back once.
fn each_ends_once(seed: u64, all: Vec<Noted>) {
    let mut is_out = [false; 4];
    for noted in all {
        match noted {
            Noted::Asked {
                who: Who::Scout(number),
                ..
            } => {
                let lowest = is_out.iter().position(|is_out| !is_out);
                assert_eq!(lowest, Some(usize::from(number)), "walk {seed}");
                is_out[usize::from(number)] = true;
            }
            Noted::Answered {
                who: Who::Scout(number),
                ..
            } => {
                assert!(is_out[usize::from(number)], "walk {seed}");
                is_out[usize::from(number)] = false;
            }
            other => panic!("walk {seed}: {other:?}"),
        }
    }
    assert_eq!(is_out, [false; 4], "walk {seed}");
}
