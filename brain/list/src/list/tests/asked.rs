//! A hand asked them something. Nothing is under way then, and what they say next is
//! for that hand.

use super::trial::{goes_whole, says};
use super::*;

/// What they want went whole to the first hand, and that asks them something.
fn asks_which_one() -> List {
    let mut list = heard(Helpers::default(), &["Write to Ana."]);
    let id = list.goes_whole("Write to Ana.".into(), Instant::now()).0.id;
    list.did(id, 3);
    list.ends(id, Ended::Asks("Which Ana?".into()));
    list.untold();
    list
}

#[test]
fn the_answer_to_a_question_goes_to_the_hand_that_asked() {
    let mut list = asks_which_one();
    assert!(list.may_go_whole(), "nobody is at anything");
    list.hears(sentence(2, "My cousin."));
    assert_eq!((list.asks(), list.may_go_whole()), (None, true), "it is for that hand");

    let (given, events) = list.goes_whole("My cousin.".into(), Instant::now());
    assert_eq!(given.said, "Write to Ana. My cousin.");
    let expected = [Event::Is(1), Event::Added(2), Event::Is(2), Event::Finished];
    assert_eq!(events, expected);
    assert_eq!(states(&list), ["dropped", "taken"]);
    assert_eq!(list.entries()[0].ran, [3], "what it did stays");
    assert_eq!(list.ends(2, done()).last(), Some(&Event::Over(1)));
}

/// Nothing goes on before they have answered, so the hand that asked gets all of it.
#[test]
fn whoever_says_more_than_an_answer_says_it_to_the_same_hand() {
    let mut list = asks_which_one();
    list.hears(sentence(2, "My cousin."));
    list.stands(2);
    list.hears(sentence(3, "And open the calendar."));
    assert!(list.asks().is_none() && list.may_go_whole());
    list.goes_whole("My cousin. And open the calendar.".into(), Instant::now());
    assert_eq!(list.entries()[1].from, [2, 3]);
}

/// The answer is for the list then: other hands work from it, too.
#[test]
fn while_something_else_is_under_way_an_answer_is_no_sentence_alone() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Write to Ana."]);
    let lines = [Line::Now(1, step("open the mail")), Line::Now(2, step("write to Ana"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.ends(2, Ended::Asks("Which Ana?".into()));
    assert!(!list.may_go_whole());
    list.hears(sentence(3, "My cousin."));
    assert!(list.asks().is_some());
}

/// "Which Ana?", and two steps stand behind that. Their answer goes whole to the hand
/// that asked, and maybe they have more to say to it.
#[test]
fn what_stands_behind_a_question_goes_on_after_the_answer() {
    for goes_on in [false, true] {
        let mut list = heard(
            Helpers::default(),
            &["Write to Ana.", "Open the map.", "Close the mail."],
        );
        let lines = [
            Line::Now(1, step("write to Ana")),
            Line::Now(2, step("open the map")),
            Line::Ready(3, step("close the mail")),
        ];
        answers(&mut list, lines);
        next(&mut list, FIRST);
        list.did(1, 7);
        list.finishes();
        list.ends(1, Ended::Asks("Which Ana?".into()));
        list.untold();
        list.ends(2, Ended::GivesBack);
        assert_eq!(
            (states(&list), next(&mut list, FIRST)),
            (vec!["asks", "now", "ready"], vec![])
        );

        says(&mut list, "My cousin.");
        assert!(list.asks().is_none() && list.may_go_whole());
        let mut id = goes_whole(&mut list).id;
        assert_eq!(
            states(&list),
            ["dropped", "taken", "now", "ready"],
            "it stands before the two"
        );
        assert_eq!(next(&mut list, FIRST), []);
        if goes_on {
            says(&mut list, "The one in Rome.");
            assert_eq!(list.not_yet(id), [Event::Changed(id), Event::Is(1)]);
            assert_eq!(list.entries()[0].state, State::Asks("Which Ana?".into()));
            assert_eq!(
                (states(&list), next(&mut list, FIRST)),
                (vec!["asks", "now", "ready"], vec![])
            );
            id = goes_whole(&mut list).id;
            assert_eq!(list.get(id).unwrap().from, [4, 5]);
        }
        // Given back, it comes again before the two.
        list.ends(id, Ended::GivesBack);
        assert_eq!(ids(&next(&mut list, FIRST)), [id, 2, 3]);
        [id, 2, 3].map(|id| list.ends(id, done()));
        assert_eq!(states(&list), ["dropped", "done", "done", "done"]);
        assert_eq!(list.get(1).unwrap().ran, [7], "nothing went back");
    }
}

/// Whatever they typed is an order of its own, which holds none of theirs open.
#[test]
fn an_answer_by_voice_ends_the_question_to_what_they_typed() {
    let mut list = List::default();
    let (typed, _) = list.adds(By::Typed, What::Whole("write to Ana".into()));
    list.takes(typed, FIRST, Instant::now());
    list.ends(typed, Ended::Asks("Which Ana?".into()));
    list.untold();
    list.hears(sentence(1, "My cousin."));
    assert_eq!(list.asks(), None);
    list.goes_whole("My cousin.".into(), Instant::now());
    assert_eq!(states(&list), ["dropped", "taken"]);
}
