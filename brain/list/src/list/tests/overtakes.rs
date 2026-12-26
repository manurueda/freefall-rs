//! "Close this tab. And go to the first one." Whoever goes first there closes another
//! tab. What may overtake something that waits, and what has to stay behind it.

use super::trial::says;
use super::*;

const MAP: &str = "open the map";
const JAZZ: &str = "play some jazz";

/// They still talk, and the Director has written these lines.
fn written(helpers: Helpers, lines: impl IntoIterator<Item = Line>) -> List {
    let mut list = heard(helpers, &["Do that.", "And that."]);
    answers(&mut list, lines);
    list
}

fn with_a_writer() -> Helpers {
    Helpers {
        writer: true,
        ..Helpers::default()
    }
}

#[test]
fn what_leads_elsewhere_does_not_overtake_what_waits_and_sound_does() {
    for waits in [
        Line::Ready(1, step("close this tab")),
        // The gate says that it has to.
        Line::Now(1, step("delete the last one")),
    ] {
        let mut list = written(Helpers::default(), [waits.clone(), Line::Now(2, step(MAP))]);
        assert_eq!(next(&mut list, FIRST), [], "{waits:?}");
        list.finishes();
        assert_eq!(
            ids(&next(&mut list, FIRST)),
            [1, 2],
            "in the order in which they said it"
        );

        let mut list = written(Helpers::default(), [waits, Line::Now(2, step(JAZZ))]);
        assert_eq!(ids(&next(&mut list, FIRST)), [2]);
    }
}

#[test]
fn a_line_that_a_hand_holds_is_not_overtaken_either() {
    for hold in [Hold::SaidSo, Hold::Gate(Why::Sends), Hold::Front] {
        let mut list = written(Helpers::default(), [Line::Now(1, step("answer Ana"))]);
        next(&mut list, FIRST);
        list.did(1, 7);
        list.ends(1, Ended::Waits(hold));
        says(&mut list, "And the map.");
        answers(&mut list, [Line::Now(2, step(MAP))]);
        assert_eq!(next(&mut list, FIRST), [], "{hold:?}");
        says(&mut list, "And some jazz.");
        answers(&mut list, [Line::Now(3, step(JAZZ))]);
        assert_eq!(ids(&next(&mut list, FIRST)), [3], "{hold:?}");
        list.finishes();
        assert_eq!(ids(&next(&mut list, FIRST)), [1, 2]);
    }
}

#[test]
fn what_only_goes_out_or_is_told_at_the_end_holds_up_nothing() {
    let asks = Step::Answer("when does the train leave".into());
    let mut list = written(Helpers::default(), [Line::Ready(1, asks), Line::Now(2, step(MAP))]);
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);

    let lines = [
        Line::Text(1, "Ana".into()),
        Line::Ready(2, Step::Send(1)),
        Line::Now(3, step(MAP)),
    ];
    let mut list = written(with_a_writer(), lines);
    assert_eq!(ids(&next(&mut list, Hand::Writer)), [1]);
    list.ends(1, done());
    assert_eq!(
        (states(&list), ids(&next(&mut list, FIRST))),
        (vec!["done", "ready", "now"], vec![3])
    );
}

/// "Tell it that the title is too small. And open the calendar." With a terminal in
/// front the text is for whoever works in there.
#[test]
fn a_text_for_where_they_are_is_written_and_sent_before_they_go_elsewhere() {
    for (to, begins) in [("here", vec![4]), ("Ana", vec![3, 4])] {
        for helpers in [Helpers::default(), with_a_writer()] {
            let lines = [
                Line::Text(1, to.into()),
                Line::Ready(2, Step::Send(1)),
                Line::Now(3, step(MAP)),
                Line::Now(4, step(JAZZ)),
            ];
            let mut list = written(helpers, lines);
            assert_eq!(ids(&next(&mut list, FIRST)), begins, "{to}, {helpers:?}");
        }
    }
}

#[test]
fn as_long_as_it_is_not_sent_nobody_goes_elsewhere() {
    let lines = [
        Line::Text(1, "here".into()),
        Line::Ready(2, Step::Send(1)),
        Line::Now(3, step(MAP)),
    ];
    let mut list = written(with_a_writer(), lines);
    next(&mut list, Hand::Writer);
    list.ends(1, done());
    assert_eq!(next(&mut list, FIRST), [], "it is written, and not sent");
    list.finishes();
    assert_eq!(next(&mut list, FIRST), []);
    assert_eq!(ids(&next(&mut list, Hand::Writer)), [2]);
    list.ends(2, done());
    assert_eq!(ids(&next(&mut list, FIRST)), [3]);
}

/// Somebody who looks something up leads nowhere, whoever does it.
#[test]
fn what_is_looked_up_waits_for_nothing_that_waits() {
    let quest = Quest {
        asks: "when does the train leave".into(),
        within: Within::Open,
    };
    for waits in [Line::Ready(1, step("close this tab")), Line::Text(1, "here".into())] {
        let mut list = written(Helpers::default(), [waits.clone(), Line::Find(2, quest.clone())]);
        assert_eq!(ids(&next(&mut list, FIRST)), [2], "{waits:?}");
    }
}

/// "Play some jazz. No, pause it."
#[test]
fn sound_waits_for_other_sound() {
    let mut list = written(Helpers::default(), [Line::Now(1, step(JAZZ))]);
    next(&mut list, FIRST);
    says(&mut list, "No.");
    answers(&mut list, [Line::Now(2, step("play nothing"))]);
    assert_eq!(next(&mut list, Hand::Operator(1)), []);
    list.ends(1, done());
    assert_eq!(ids(&next(&mut list, Hand::Operator(1))), [2]);
}
