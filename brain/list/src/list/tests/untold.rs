//! Nothing is said while they talk. What came of it meanwhile they hear once they have
//! finished.

use super::trial::{goes_whole, says};
use super::*;

fn with_words(words: &str) -> Ended {
    Ended::Done(words.into())
}

/// They say these, and a hand has all of them.
fn under_way(steps: &[&str]) -> List {
    let mut list = heard(Helpers::default(), &["Do that.", "And that."]);
    let lines = (1..).zip(steps).map(|(number, words)| Line::Now(number, step(words)));
    answers(&mut list, lines);
    assert_eq!(next(&mut list, FIRST).len(), steps.len());
    list
}

#[test]
fn what_came_while_they_talked_they_hear_once_and_in_the_order_of_the_list() {
    let mut list = under_way(&["look at the mail", "open the map", "look at the notes"]);
    list.ends(3, with_words("Nothing is in them."));
    list.ends(2, done());
    list.ends(1, with_words("Three are new."));
    assert_eq!(list.untold(), [], "they talk");
    list.finishes();
    let told = [
        (1, Told::Done("Three are new.".into())),
        (3, Told::Done("Nothing is in them.".into())),
    ];
    assert_eq!(list.untold(), told);
    assert_eq!(list.untold(), []);
}

#[test]
fn they_have_finished_when_the_director_has_answered_the_last_sentence() {
    let mut list = under_way(&["look at the mail", "open the map"]);
    list.ends(1, with_words("Three are new."));
    says(&mut list, "And some jazz.");
    list.asks().unwrap();
    list.finishes();
    assert_eq!(list.untold(), []);
    list.answered();
    assert_eq!(list.untold().len(), 1);
}

/// It is tried once more at the end. Only then it has failed.
#[test]
fn a_failure_is_told_as_such() {
    let mut list = under_way(&["open the chat of Ana"]);
    let fails = || Ended::Failed("there are three".into());
    list.ends(1, fails());
    list.finishes();
    assert_eq!(list.untold(), []);
    next(&mut list, FIRST);
    list.ends(1, fails());
    assert_eq!(list.untold(), [(1, Told::Failed("there are three".into()))]);
}

#[test]
fn what_went_back_is_told_too() {
    let mut list = under_way(&["open the mail"]);
    list.did(1, 7);
    list.ends(1, with_words("Three are new."));
    list.takes_back(Which::This(1));
    next(&mut list, FIRST);
    let taken = vec![Taken {
        lines: vec![7],
        what: Thing::Front,
        became: Became::Back,
    }];
    list.ends(1, Ended::Undone(taken.clone()));
    assert_eq!(list.untold(), []);
    list.finishes();
    assert_eq!(
        list.untold(),
        [(1, Told::Undone(taken))],
        "nobody needs its words any more"
    );
}

#[test]
fn a_question_that_they_have_answered_meanwhile_is_none() {
    let asks = || Ended::Asks("Which Ana?".into());
    let mut list = under_way(&["open the chat of Ana"]);
    list.ends(1, asks());
    says(&mut list, "My cousin.");
    answers(&mut list, [Line::Change(1, step("open the chat of Ana, my cousin"))]);
    list.finishes();
    assert_eq!(list.untold(), []);

    // What it says after it has gone on counts anew, also when that is the same.
    next(&mut list, FIRST);
    list.ends(1, asks());
    let told = [(1, Told::Asks("Which Ana?".into()))];
    assert_eq!((list.untold(), list.untold()), (told.to_vec(), vec![]));
    says(&mut list, "The one in Rome.");
    answers(&mut list, [Line::Change(1, step("open the chat of Ana in Rome"))]);
    list.finishes();
    next(&mut list, FIRST);
    list.ends(1, asks());
    assert_eq!(list.untold(), told);
}

/// They hear the question once they have finished, and what they said meanwhile waits
/// behind it.
#[test]
fn what_they_said_before_they_saw_a_question_does_not_answer_it() {
    let mut list = under_way(&["open the chat of Ana"]);
    list.ends(1, Ended::Asks("Which Ana?".into()));
    says(&mut list, "And some jazz.");
    list.finishes();
    assert_eq!(states(&list), ["asks", "now"]);
    assert_eq!(list.untold(), [(1, Told::Asks("Which Ana?".into()))]);
    assert_eq!((next(&mut list, FIRST), list.has_open()), (vec![], false));

    says(&mut list, "My cousin.");
    assert_eq!(goes_whole(&mut list).what, What::Whole("My cousin.".into()));
    assert_eq!(states(&list), ["dropped", "taken", "now"]);
    list.ends(3, done());
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);
}

#[test]
fn what_they_typed_is_theirs_and_what_a_program_wants_is_not() {
    let mut list = List::default();
    for (by, is_theirs) in [(By::Program("Notes".into()), false), (By::Typed, true)] {
        let (id, _) = list.adds(by, What::Whole("look at the mail".into()));
        list.takes(id, FIRST, Instant::now());
        list.ends(id, with_words("Three are new."));
        assert_eq!(list.untold().len(), usize::from(is_theirs));
    }
}

/// Without a writer whoever writes a text sends it, too, and says so once.
#[test]
fn a_text_and_its_sending_say_one_thing() {
    let mut list = heard(Helpers::default(), &["Write to Ana that I come.", "Send it."]);
    answers(&mut list, [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))]);
    list.finishes();
    next(&mut list, FIRST);
    list.ends(1, with_words("She has it."));
    assert_eq!(states(&list), ["done", "done"]);
    assert_eq!(list.untold(), [(1, Told::Done("She has it.".into()))]);
}

/// It may have been "no, not the hut". So nothing calls them before they say more, and
/// what is done they hear.
#[test]
fn what_waits_goes_on_waiting_when_nobody_understood_the_last_of_it() {
    let mut list = heard(Helpers::default(), &["Look at the mail.", "Then call the hut."]);
    let lines = [
        Line::Now(1, step("look at the mail")),
        Line::Ready(2, step("call the hut")),
    ];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.talks();
    list.misses_the_end();
    list.ends(1, with_words("Three are new."));
    assert_eq!((list.untold().len(), next(&mut list, FIRST)), (1, vec![]));
    assert!(!list.has_finished(2) && !list.has_open(), "{list:?}");
    list.talks();
    list.finishes();
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);
}

#[test]
fn what_nobody_understood_holds_no_order_open_when_nothing_waits_for_it() {
    let mut list = under_way(&["look at the mail", "open the map"]);
    list.ends(1, with_words("Three are new."));
    list.talks();
    list.misses_the_end();
    list.ends(2, done());
    assert!(!list.is_open, "{list:?}");
    assert_eq!(list.untold().len(), 1);
}

/// They asked to wait with the call, and are silent. The mail is no secret for that.
#[test]
fn what_is_done_is_told_also_when_something_waits_for_their_go() {
    let mut list = heard(
        Helpers::default(),
        &["Look at the mail.", "Then call the hut. But wait."],
    );
    let lines = [
        Line::Now(1, step("look at the mail")),
        Line::Ready(2, step("call the hut")),
        Line::Wait,
    ];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.ends(1, with_words("Three are new."));
    list.finishes();
    assert_eq!(list.untold(), [], "nobody knows yet whether the call goes out");
    answers(&mut list, [Line::Wait]);
    assert_eq!((list.untold().len(), list.has_finished(2)), (1, false));
}
