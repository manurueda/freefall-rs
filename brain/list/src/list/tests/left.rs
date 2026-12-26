//! What is not over, in the user's own words.

use super::trial::{goes_whole, says};
use super::*;

#[test]
fn what_is_left_is_told_in_their_own_words_and_once() {
    let mut list = heard(Helpers::default(), &["Look at the mail.", "Write to Ana that I come."]);
    let lines = [
        Line::Now(1, step("open the mail")),
        // Both come from the same sentences.
        Line::Text(2, "Ana".into()),
        Line::Ready(3, Step::Send(2)),
    ];
    answers(&mut list, lines);
    let both = "Look at the mail. Write to Ana that I come.";
    assert_eq!(list.left(), [both], "the Director heard them together");

    next(&mut list, FIRST);
    list.hears(sentence(3, "Then the calendar, please."));
    answers(&mut list, [Line::Now(4, step("open the calendar"))]);
    list.adds(By::Typed, What::Whole("rename the folder".into()));
    list.adds(By::Program("Notes".into()), What::Whole("play a song".into()));
    let calendar = "Then the calendar, please.";
    assert_eq!(list.left(), [both, calendar, "rename the folder"]);
    list.takes_back(Which::This(4));
    assert_eq!(list.left(), [both, "rename the folder"]);
}

#[test]
fn what_only_goes_back_is_not_left_and_what_begins_again_is() {
    let mut list = heard(Helpers::default(), &["Open the photos.", "And the map."]);
    answers(&mut list, [Line::Now(1, step("open the photos"))]);
    next(&mut list, FIRST);
    list.did(1, 5);
    list.hears(sentence(3, "No, the notes."));
    answers(&mut list, [Line::Change(1, step("open the notes"))]);
    let all = "Open the photos. And the map. No, the notes.";
    assert_eq!(list.left(), [all], "its hand has not let go yet");
    list.ends(1, Ended::GivesBack);
    assert_eq!((states(&list), list.left()), (vec!["undoing"], vec![all.to_owned()]));

    list.takes_back(Which::This(1));
    assert_eq!((states(&list), list.left()), (vec!["undoing"], vec![]));
    list.finishes();
    next(&mut list, FIRST);
    list.ends(1, Ended::Undone(vec![]));
    assert_eq!(list.left(), Vec::<String>::new());
}

#[test]
fn after_a_restart_the_same_is_left() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Call my mother."]);
    answers(&mut list, [Line::Now(1, step("open the mail"))]);
    list.hears(sentence(3, "Open the mail."));
    answers(&mut list, [Line::Ready(2, step("open the mail once more"))]);
    list.adds(By::Typed, What::Whole("play a song".into()));
    list.adds(By::Typed, What::Whole("play a song".into()));
    let left = list.left();
    assert_eq!(left.len(), 4, "they want that song twice: {left:?}");

    let mut after = List::default();
    after.restores(left.clone());
    assert_eq!(after.left(), left);
    after.takes_up();
    assert_eq!(after.left(), left, "it is not over because it goes on");
    // Of what was taken up the first hand has all.
    next(&mut after, FIRST);
    after.stops();
    assert_eq!(after.left(), Vec::<String>::new());
}

#[test]
fn something_is_open_until_all_that_they_said_and_typed_is_over() {
    let mut list = List::default();
    list.adds(By::Program("Notes".into()), What::Whole("play a song".into()));
    list.talks();
    assert!(!list.has_open(), "a noise, and what a program wants, are not theirs");
    list.hears(sentence(1, "Open the mail."));
    assert!(list.has_open(), "nobody has it yet");
    let id = list.goes_whole("Open the mail.".into(), Instant::now()).0.id;
    assert!(list.has_open());
    list.ends(id, done());
    assert!(!list.has_open());

    let (typed, _) = list.adds(By::Typed, What::Whole("rename the folder".into()));
    assert!(
        list.has_open() && !list.goes_on(),
        "they have finished with the last letter"
    );
    list.takes(typed, FIRST, Instant::now());
    list.ends(typed, done());
    assert!(!list.has_open());
}

#[test]
fn what_waits_for_an_answer_of_theirs_does_not_go_on_by_itself() {
    let mut list = heard(Helpers::default(), &["Write to Ana.", "Open the map."]);
    let lines = [Line::Now(1, step("write to Ana")), Line::Now(2, step("open the map"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.finishes();
    list.ends(1, Ended::Asks("Which Ana?".into()));
    list.untold();
    assert!(list.has_open(), "a hand still has the map");
    list.ends(2, Ended::GivesBack);
    assert!(!list.has_open(), "that stands behind the question");

    says(&mut list, "My cousin.");
    assert!(list.has_open(), "they talk");
    let id = goes_whole(&mut list).id;
    assert!(list.has_open());
    list.ends(id, done());
    assert!(list.has_open(), "now the map goes on");
    next(&mut list, FIRST);
    list.ends(2, done());
    assert!(!list.has_open());
}

#[test]
fn what_they_asked_to_wait_with_does_not_go_on_by_itself() {
    let mut list = heard(Helpers::default(), &["Call the hut.", "One moment."]);
    answers(&mut list, [Line::Ready(1, step("call the hut")), Line::Wait]);
    list.finishes();
    assert!(list.has_open(), "nobody knows yet whether it goes out");
    answers(&mut list, [Line::Wait]);
    assert!(!list.has_open());

    // Something goes on beside it, and something else stands behind it.
    for (step, goes_on) in [(step("play some jazz"), true), (step("open the map"), false)] {
        says(&mut list, "Meanwhile do that.");
        answers(&mut list, [Line::Now(9, step)]);
        list.finishes();
        answers(&mut list, [Line::Wait]);
        assert_eq!(list.has_open(), goes_on);
        let given = next(&mut list, FIRST);
        assert_eq!((given.len(), list.has_open()), (usize::from(goes_on), goes_on));
        given.into_iter().for_each(|given| drop(list.ends(given.id, done())));
        assert!(!list.has_open());
    }
    list.takes_back(Which::This(1));
    assert!(list.has_open(), "nothing is in front of the map any more");
}

#[test]
fn what_only_goes_back_is_still_under_way() {
    let mut list = List::default();
    says(&mut list, "Open the mail.");
    goes_whole(&mut list);
    list.did(1, 7);
    list.ends(1, done());
    list.takes_back(Which::This(1));
    assert!(list.has_open());
    next(&mut list, FIRST);
    list.ends(1, Ended::Undone(vec![]));
    assert!(!list.has_open());
}

#[test]
fn an_order_has_sentences_until_it_is_over() {
    let mut list = List::default();
    list.talks();
    assert!(!list.has_heard() && !list.goes_on(), "a sound is no order");
    says(&mut list, "Open the mail.");
    assert!(list.has_heard() && list.goes_on());
    let id = goes_whole(&mut list).id;
    assert!(list.has_heard() && !list.goes_on());
    list.talks();
    assert!(list.has_heard() && list.goes_on());
    list.finishes();
    list.ends(id, done());
    assert!(!list.has_heard() && !list.goes_on());
}

/// The conversation is gone, and their hands with it.
#[test]
fn what_is_open_when_nobody_talks_with_them_any_more_is_left() {
    let mut list = List::default();
    says(&mut list, "Look at the mail.");
    goes_whole(&mut list);
    list.did(1, 7);
    says(&mut list, "Write to Ana that I come.");
    let lines = [
        Line::Text(2, "Ana".into()),
        Line::Ready(3, Step::Send(2)),
        Line::Now(4, step("open the map")),
    ];
    answers(&mut list, lines);
    says(&mut list, "And look at the calendar.");
    let events = list.leaves();
    assert!(events.contains(&Event::Over(1)), "{events:?}");
    // The text, its sending and the map are the same words.
    let states_now = ["left", "left", "dropped", "dropped", "left"];
    assert_eq!(states(&list), states_now);
    let left = [
        "Look at the mail.",
        "Write to Ana that I come.",
        "And look at the calendar.",
    ];
    assert_eq!(list.left(), left);
    assert!(!list.has_open() && !list.goes_on());

    // Its hand lets go only now.
    assert_eq!(list.ends(1, Ended::GivesBack), []);
    assert_eq!((next(&mut list, FIRST), list.finishes()), (vec![], vec![]));
    assert_eq!(states(&list), states_now);

    list.takes_up();
    let given = next(&mut list, FIRST);
    let words: Vec<What> = left.map(|words| What::Whole(words.into())).into();
    assert_eq!(given.iter().map(|given| given.what.clone()).collect::<Vec<_>>(), words);
    assert_eq!(list.entries()[0].ran, [7], "what it did can still go back");
}

#[test]
fn what_goes_back_when_they_leave_goes_on_with_that_and_does_not_begin_again() {
    let mut list = heard(
        Helpers::default(),
        &["Open the photos.", "And the map.", "And the notes."],
    );
    let lines = [
        Line::Now(1, step("open the photos")),
        Line::Now(2, step("open the map")),
        Line::Now(3, step("open the notes")),
    ];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    (1..4).for_each(|id| drop(list.did(id, u64::from(id))));
    list.ends(1, done());
    says(
        &mut list,
        "No, the mail in place of the map, and no notes and no photos.",
    );
    let lines = [Line::Change(2, step("open the mail")), Line::Undo(3), Line::Undo(1)];
    answers(&mut list, lines);
    list.ends(2, Ended::GivesBack);
    assert_eq!(states(&list), ["undoing", "undoing", "taken"]);

    assert!(list.leaves().contains(&Event::Over(1)));
    assert_eq!(states(&list), ["undoing", "left", "undoing"]);
    // Somebody else puts the last one back once its hand has let go.
    assert_eq!(next(&mut list, Hand::Operator(1))[0].undoes, [1]);
    list.lets_go(FIRST);
    assert_eq!(next(&mut list, FIRST)[0].undoes, [3]);
    list.ends(1, Ended::Undone(vec![]));
    list.ends(3, Ended::Undone(vec![]));
    assert_eq!(
        (states(&list), next(&mut list, FIRST)),
        (vec!["undone", "left", "undone"], vec![])
    );
    says(&mut list, "Thanks.");
    assert_eq!(list.heard().len(), 1, "that is another order");
}

#[test]
fn what_was_left_before_is_left_once() {
    let mut list = List::default();
    assert_eq!(list.leaves(), []);
    list.restores(vec!["Write to Ana.".into()]);
    says(&mut list, "Open the mail.");
    goes_whole(&mut list);
    list.leaves();
    assert_eq!(list.left(), ["Write to Ana.", "Open the mail."]);
    list.talks();
    assert_eq!(list.leaves(), []);
    assert!(list.left().len() == 2 && !list.is_talking());
}
