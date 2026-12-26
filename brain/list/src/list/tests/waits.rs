//! They asked to wait. Whether what waits may go out all the same, the Director says
//! once more at the end.

use super::*;

/// The question at the end, with nothing new in it.
fn last_question() -> Option<Asked> {
    Some(Asked {
        finished: true,
        refused: vec![],
    })
}

/// They say one more sentence, and the Director makes these lines of it.
fn says(list: &mut List, words: &str, lines: impl IntoIterator<Item = Line>) {
    let last = list.heard().last().map_or(0, |last| last.number);
    list.hears(sentence(last + 1, words));
    answers(list, lines);
}

/// They want a call, and then a moment.
fn call_and_wait() -> List {
    let mut list = heard(Helpers::default(), &["Call the hut.", "One moment, I get a pen."]);
    // Beside the line it counts as after it.
    answers(&mut list, [Line::Wait, Line::Ready(1, step("call the hut"))]);
    list
}

#[test]
fn whatever_else_they_say_after_a_wait_is_no_go() {
    for (says_go, goes) in [(Line::Done, true), (Line::Wait, false)] {
        let mut list = call_and_wait();
        says(
            &mut list,
            "Meanwhile play some jazz.",
            [Line::Now(2, step("play some jazz"))],
        );
        assert_eq!(list.finishes(), [], "nobody has said that it may go out");
        assert!(!list.has_finished(1) && ids(&next(&mut list, FIRST)) == [2]);

        assert_eq!(list.asks(), last_question());
        list.tells(says_go, allows);
        list.answered();
        assert_eq!((list.has_finished(1), list.asks()), (goes, None), "it is asked once");
        list.ends(2, done());
        let given = ids(&next(&mut list, FIRST));
        assert_eq!(given, if goes { vec![1] } else { vec![] });
    }
}

/// It thought of the map, and not of the call.
#[test]
fn an_answer_to_the_last_sentence_is_none_to_the_last_question() {
    let mut list = call_and_wait();
    list.hears(sentence(3, "Meanwhile open the map."));
    list.finishes();
    assert_eq!(
        answers(&mut list, [Line::Now(2, step("open the map"))]),
        [Event::Added(2)]
    );
    assert!(!list.has_finished(1));
    assert_eq!(answers(&mut list, [Line::Done]), [Event::Finished]);
}

#[test]
fn a_line_about_it_after_the_wait_says_go() {
    for line in [
        Line::Ready(1, step("call the hut")),
        Line::Change(1, step("call the hut at the lake")),
    ] {
        let mut list = call_and_wait();
        says(&mut list, "Now call them.", [line]);
        assert_eq!((list.asks(), list.finishes()), (None, vec![Event::Finished]));
    }
}

#[test]
fn more_for_a_text_is_a_go_for_its_sending() {
    for goes_on in [true, false] {
        let mut list = heard(Helpers::default(), &["Write to Ana that I come.", "Send it."]);
        let lines = [
            Line::Text(1, "Ana".into()),
            Line::Add(1, Part::Words("I come.".into())),
            Line::Ready(2, Step::Send(1)),
        ];
        answers(&mut list, lines);
        says(&mut list, "Um, what else.", [Line::Wait]);
        let next = match goes_on {
            true => Line::Add(1, Part::Said(4)),
            false => Line::Now(3, step("open the calendar")),
        };
        says(&mut list, "I bring the tent.", [next]);
        assert_eq!(list.finishes().is_empty(), !goes_on);
        assert_eq!(list.asks(), if goes_on { None } else { last_question() });
    }
}

#[test]
fn for_what_may_begin_anyway_nobody_is_asked() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Hm, what else."]);
    answers(&mut list, [Line::Now(1, step("open the mail")), Line::Wait]);
    assert_eq!((list.finishes(), list.asks()), (vec![Event::Finished], None));
}

/// Nothing goes out with an answer, whatever they asked to wait with.
#[test]
fn nobody_is_asked_whether_they_may_be_told_something() {
    let asks = Step::Answer("when does the train leave".into());
    for (waits, last) in [(asks, None), (step("call the hut"), last_question())] {
        let mut list = heard(Helpers::default(), &["Do that.", "One moment."]);
        answers(&mut list, [Line::Ready(1, waits), Line::Wait]);
        assert_eq!(list.finishes().is_empty(), last.is_some());
        assert_eq!(list.asks(), last);
    }
}

#[test]
fn what_the_gate_or_a_hand_holds_waits_for_a_go_too() {
    let mut list = heard(
        Helpers::default(),
        &["Answer Ana.", "Delete the last one.", "One moment."],
    );
    let lines = [
        Line::Now(1, step("answer Ana")),
        Line::Now(2, step("delete the last one")),
        Line::Wait,
    ];
    answers(&mut list, lines);
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
    list.ends(1, Ended::Waits(Hold::Gate(Why::Sends)));
    assert_eq!(list.finishes(), []);
    let lines = [Line::Undo(2), Line::Wait];
    assert_eq!(answers(&mut list, lines), [Event::Is(2)]);
    assert!(!list.has_finished(1), "that waits, too");
}

/// It was under way, and now it is another call.
#[test]
fn what_goes_back_first_and_waits_after_that_is_asked_about_too() {
    let mut list = call_and_wait();
    list.finishes();
    answers(&mut list, [Line::Done]);
    next(&mut list, FIRST);
    list.did(1, 6);
    says(
        &mut list,
        "No, the mill. But wait.",
        [Line::Change(1, step("call the mill")), Line::Wait],
    );
    assert_eq!(list.finishes(), [], "its hand has not even let go");
    list.ends(1, Ended::GivesBack);
    assert_eq!((states(&list), list.asks()), (vec!["undoing"], last_question()));
}
