//! Some thousand orders in which lines, the user and what comes late can follow each
//! other. However they do: no word of the user is lost, what a line did that stays is
//! still there, and what is said of a thing is true.

mod story;

use std::collections::{BTreeMap, BTreeSet};
use std::mem::take;

use crate::taken::{Became, Stays};
use crate::testing::GONE;

use self::story::{ALL, FIELDS, Story, WINDOWS, Who};

const RUNS: u64 = 9_000;

/// Whether something was stopped. And whatever happened, all this has to be so.
fn takes_back(story: &mut Story, lines: &[u8], said: &mut BTreeSet<String>) -> bool {
    let seed = story.seed;
    let had: BTreeMap<&str, String> = ALL.map(|one| (one, story.says(one))).into();
    let drawn = &mut story.world.drawn;
    (drawn.done, drawn.looks) = (vec![], vec![]);
    let theirs = drawn.meanwhile.clone();
    let goals = story.world.kept.put_back(lines, drawn);
    // While they went back the user wrote something else there.
    let theirs = theirs.filter(|_| drawn.meanwhile.take().is_none());
    let is_new = |one: &str| theirs.as_ref().is_some_and(|(_, new, _)| *new == one);
    let (done, looks) = (take(&mut drawn.done), take(&mut drawn.looks));
    let is_stopped = goals.iter().any(|goal| goal.became == Became::Stuck(Stays::Stopped));
    let tells = |one: &str| {
        let (now, truth) = (story.says(one), &story.truth[one]);
        format!("{seed}: {one} is {now:?} after {done:?} of {lines:?}: {truth:?}")
    };

    for one in looks {
        assert!(story.known.contains(one), "no line was there: {}", tells(one));
    }
    for goal in goals {
        let (one, taken) = (goal.one, goal.taken());
        said.insert(format!("{:?}", taken.became));
        let is_ours = taken.lines.iter().all(|line| lines.contains(line));
        let is_in_order = !taken.lines.is_empty() && taken.lines.is_sorted();
        assert!(is_ours && is_in_order, "{:?}: {}", taken.lines, tells(one));
        // Only of a field it is said that something of these lines is still in it.
        let is_sure = FIELDS.contains(&one) || !story.vague.contains(one);
        if taken.became == Became::Back && is_sure && !is_new(one) {
            let is_back = [story.before(one, lines), GONE].contains(&story.says(one).as_str());
            assert!(is_back, "it is not back: {}", tells(one));
        }
    }
    for one in ALL {
        let puts: Vec<&String> = done.iter().filter(|put| put.starts_with(one)).collect();
        assert!(puts.len() <= 2, "too often: {}", tells(one));
        if let Some((Who::User, words)) = story.at(one, lines).last() {
            let as_they_have_it = format!("{one}: {words}");
            let is_theirs = puts.iter().all(|put| **put == as_they_have_it);
            assert!(is_theirs, "that was theirs: {}", tells(one));
        }
    }
    for one in FIELDS.into_iter().chain(WINDOWS).filter(|one| !is_new(one)) {
        let ((who, state), is_ours) = story.stays(one, lines);
        let (now, had) = (story.says(one), had[one].as_str());
        // What had gone with its window before stays gone.
        if now == GONE && had == GONE {
            continue;
        }
        if now == GONE {
            let is_free = match who {
                Who::Nobody => true,
                // They had put it back by hand, or nobody could know that they were there.
                Who::User => had == story.before(one, lines) || !story.is_seen(one),
                Who::Line(_) => false,
            };
            assert!(is_free, "it is lost: {}", tells(one));
            continue;
        }
        let does_as_told = seed % 2 == 0 && !is_stopped && !story.vague.contains(one);
        let has_to_be = match is_ours {
            false if story.is_unsure(one) => continue,
            false => had,
            true if does_as_told && FIELDS.contains(&one) => state.as_str(),
            true => continue,
        };
        assert!(now == has_to_be, "it should be {has_to_be:?}: {}", tells(one));
    }
    if let Some((_, one, words)) = theirs {
        assert!(story.says(one) == words, "they wrote {words:?}: {}", tells(one));
        story.notes(Who::User, one);
    }
    is_stopped
}

/// From the first line to the last word on what became of it.
fn whole_story(seed: u64, said: &mut BTreeSet<String>) {
    const CALM: [fn(&mut Story); 5] = [Story::line, Story::line, Story::line, Story::goes_on, Story::settles];
    const OTHERS: [fn(&mut Story); 7] = [
        Story::opens_late,
        Story::touches,
        Story::user,
        Story::user,
        Story::hushes,
        Story::sends,
        Story::forgets_the_oldest,
    ];
    let mut story = Story::new(seed);
    // On some days nobody touches the computer, and it does all that it is told.
    let is_calm = seed % 4 == 0;
    let acts = match is_calm {
        true => CALM.to_vec(),
        false => [&CALM[..], &OTHERS[..]].concat(),
    };
    for _ in 0..3 + story.dice.roll(12) {
        let act = story.dice.one(&acts);
        act(&mut story);
    }

    let kept = story.kept();
    let lines: Vec<u8> = kept.iter().copied().filter(|_| story.dice.roll(3) > 0).collect();
    match story.dice.roll(4) {
        _ if is_calm => {}
        0 => story.world.drawn.stops_after = story.dice.roll(3),
        1 => {
            let known = FIELDS.into_iter().filter(|one| story.known.contains(one));
            let known: Vec<&str> = known.collect();
            if !known.is_empty() {
                let (nth, one) = (1 + story.dice.roll(2), story.dice.one(&known));
                let words = story.new_words();
                story.world.drawn.meanwhile = Some((nth, one, words));
            }
        }
        _ => {}
    }
    if takes_back(&mut story, &lines, said) {
        story.world.drawn.stops_after = usize::MAX;
        assert!(!takes_back(&mut story, &lines, said), "{seed}: it goes on to the end");
    }
    let again = story.world.kept.put_back(&lines, &mut story.world.drawn);
    assert!(again.is_empty(), "{seed}: it was through");
    if is_calm {
        // One part after the other, all of it comes back.
        takes_back(&mut story, &kept, said);
        for one in FIELDS {
            assert!(["", GONE].contains(&story.says(one).as_str()), "{seed}: {one}");
        }
        for window in WINDOWS {
            assert_eq!(story.says(window), GONE, "{seed}: {window}");
        }
    }
}

#[test]
fn whatever_happens_nothing_of_others_is_lost_and_what_is_said_is_true() {
    let mut said = BTreeSet::new();
    let mut wrong: Vec<String> = vec![];
    std::panic::set_hook(Box::new(|_| {}));
    for seed in 0..RUNS {
        let run = std::panic::AssertUnwindSafe(|| whole_story(seed, &mut said));
        if let Err(why) = std::panic::catch_unwind(run) {
            let why = why.downcast_ref::<String>().cloned().unwrap_or_else(|| "?".into());
            wrong.push(why.replace('\n', " | "));
        }
    }
    let _ = std::panic::take_hook();
    let some: Vec<String> = wrong.iter().take(12).cloned().collect();
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), some.join("\n"));
    // All that can become of a thing came up.
    assert_eq!(said.len(), 7, "{said:?}");
}
