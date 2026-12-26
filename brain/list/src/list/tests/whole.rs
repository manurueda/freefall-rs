//! One hand does all that they said there, and now they want some of it in another way.
//! It hears that in their own words.

use super::trial::{goes_whole, says};
use super::*;

const ALL: &str = "Open the calendar, play some jazz and look at the mail.";

/// The Director knows it by the numbers 1, 2 and 3, and a line ran for it.
fn of_three_parts() -> List {
    let mut list = List::default();
    says(&mut list, ALL);
    goes_whole(&mut list);
    list.talks();
    list.asks().unwrap();
    for (number, words) in [(1, "open the calendar"), (2, "play some jazz"), (3, "look at the mail")] {
        list.tells(Line::Now(number, step(words)), allows);
    }
    list.answered();
    list.did(1, 7);
    list
}

#[test]
fn every_line_about_it_is_a_change_in_their_words() {
    let quest = Quest {
        asks: "who plays that".into(),
        within: Within::Web,
    };
    let lines = |number| {
        [
            Line::Change(number, step("play some rock")),
            Line::Mend(number, 1, "rock".into()),
            Line::Add(number, Part::Said(2)),
            Line::Add(number, Part::Words("rock".into())),
            Line::Now(number, step("play some rock")),
            Line::Ready(number, step("play some rock")),
            Line::Find(number, quest.clone()),
            Line::Text(number, "Ana".into()),
        ]
    };
    for (line, is_done) in [1, 2, 3]
        .map(lines)
        .into_iter()
        .flatten()
        .zip([false, true, true].iter().cycle())
    {
        let mut list = of_three_parts();
        if *is_done {
            list.ends(1, done());
        }
        says(&mut list, "No, rock.");
        let events = answers(&mut list, [line.clone()]);
        let now = format!("{ALL} No, rock.");
        let whole = &list.entries()[0];
        assert_eq!(whole.what, What::Whole(now.clone()), "{line:?}");
        assert_eq!((&whole.from[..], &whole.also[..]), (&[1, 2][..], &[1, 2, 3][..]));
        assert_eq!(
            (&whole.ran[..], list.entries().len()),
            (&[7][..], 1),
            "nothing goes back"
        );
        match is_done {
            true => {
                assert_eq!(events, [Event::Changed(1), Event::Is(1)]);
                assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(now));
            }
            false => assert_eq!(list.turn(1), Some(Turn::Changes(What::Whole(now)))),
        }
    }
}

#[test]
fn it_goes_back_only_when_they_want_none_of_its_parts() {
    let mut list = of_three_parts();
    let mut all = ALL.to_owned();
    for (part, words) in [(2, "Leave the music."), (1, "And the calendar.")] {
        says(&mut list, words);
        answers(&mut list, [Line::Undo(part)]);
        all = format!("{all} {words}");
        assert_eq!(list.turn(1), Some(Turn::Changes(What::Whole(all.clone()))));
    }
    says(&mut list, "Leave the mail, too.");
    answers(&mut list, [Line::Undo(3)]);
    assert_eq!(list.turn(1), Some(Turn::TakenBack));
    list.ends(1, Ended::GivesBack);
    assert_eq!(next(&mut list, FIRST)[0].undoes, [7]);
}

#[test]
fn all_of_it_goes_back_at_once_when_they_say_so() {
    let mut list = of_three_parts();
    says(&mut list, "No, nothing of that.");
    answers(&mut list, [Line::UndoAll]);
    assert_eq!(list.turn(1), Some(Turn::TakenBack));

    // The Director never had to write it down, so it knows it by its own number.
    let mut list = List::default();
    says(&mut list, ALL);
    goes_whole(&mut list);
    list.did(1, 7);
    says(&mut list, "Rock, please.");
    answers(&mut list, [Line::Change(1, step("play some rock"))]);
    assert_eq!(list.entries()[0].what, What::Whole(format!("{ALL} Rock, please.")));
    says(&mut list, "No, nothing of that.");
    answers(&mut list, [Line::Undo(1)]);
    assert_eq!(list.turn(1), Some(Turn::TakenBack));
}

/// The first answer on trial went away, and the Director had not written anything down.
/// So for the Director the second one is 1, and 2 the next that it has to give.
#[test]
fn a_number_that_only_the_list_has_for_it_is_free_for_the_next_step() {
    let mut list = List::default();
    says(&mut list, "Open the calendar.");
    goes_whole(&mut list);
    says(&mut list, "And look at Thursday.");
    list.not_yet(1);
    assert_eq!(goes_whole(&mut list).id, 2);
    list.talks();
    list.asks().unwrap();
    list.tells(Line::Now(1, step("look at Thursday in the calendar")), allows);
    list.answered();
    says(&mut list, "And open the map.");
    assert_eq!(
        answers(&mut list, [Line::Now(2, step("open the map"))]),
        [Event::Added(3)]
    );

    // A change is about something that is there, whichever of its numbers has it.
    says(&mut list, "No, at Friday.");
    answers(&mut list, [Line::Change(2, step("look at Friday in the calendar"))]);
    let What::Whole(words) = &list.entries()[0].what else {
        panic!("{:?}", list.entries());
    };
    assert_eq!(words, "Open the calendar. And look at Thursday. No, at Friday.");
    says(&mut list, "Leave it.");
    answers(&mut list, [Line::Undo(2)]);
    assert_eq!(list.turn(2), Some(Turn::TakenBack));
}

/// "Leave the music and open the notes." Its hand hears all of that, so it opens them,
/// and nobody else does it as well.
#[test]
fn what_its_hand_hears_is_no_entry_beside_it() {
    let lines = [
        Line::Undo(2),
        Line::Now(4, step("open the notes")),
        Line::Text(5, "the notes".into()),
        Line::Add(5, Part::Words("Milk.".into())),
        Line::Ready(6, Step::Send(5)),
    ];
    // Also when it writes that down first.
    for undoes_at in [0, 1, 4] {
        let mut list = of_three_parts();
        says(&mut list, "Leave the music, open the notes and write: milk.");
        let mut lines = lines.to_vec();
        let undo = lines.remove(0);
        lines.insert(undoes_at, undo);
        answers(&mut list, lines);
        assert_eq!(
            (states(&list), &list.entries()[0].also[..]),
            (vec!["taken"], &[1, 3, 4, 5, 6][..])
        );
        assert!(
            list.quests().is_empty() && list.refused.is_empty(),
            "{:?}",
            list.refused
        );

        says(&mut list, "The notes of May.");
        answers(&mut list, [Line::Change(4, step("open the notes of May"))]);
        let What::Whole(words) = &list.entries()[0].what else {
            panic!("{:?}", list.entries());
        };
        assert!(words.ends_with("write: milk. The notes of May."), "{words}");
        says(&mut list, "And open the map.");
        assert_eq!(
            answers(&mut list, [Line::Now(7, step("open the map"))]),
            [Event::Added(7)]
        );
    }
}

#[test]
fn whoever_writes_a_text_as_a_part_of_it_sends_it() {
    let mut list = List::default();
    says(&mut list, "Write to Ana that I come later.");
    goes_whole(&mut list);
    list.talks();
    list.asks().unwrap();
    list.tells(Line::Text(1, "Ana".into()), allows);
    list.answered();
    says(&mut list, "Send it.");
    answers(&mut list, [Line::Ready(2, Step::Send(1))]);
    let whole = &list.entries()[0];
    assert_eq!((list.entries().len(), &whole.also[..]), (1, &[1, 2][..]));
    assert_eq!(
        whole.what,
        What::Whole("Write to Ana that I come later. Send it.".into())
    );
    assert_eq!(list.finishes(), [Event::Finished], "nothing was wrong with that line");
}

/// The first line cannot be. It says it better when it is asked once more, and then the
/// sentence is not new to it any more.
#[test]
fn a_line_that_is_put_right_brings_their_words_with_it() {
    let mut list = of_three_parts();
    says(&mut list, "Leave the music.");
    answers(&mut list, [Line::Undo(8)]);
    assert_eq!(list.finishes(), []);
    answers(&mut list, [Line::Undo(2)]);
    let words = What::Whole(format!("{ALL} Leave the music."));
    assert_eq!(list.turn(1), Some(Turn::Changes(words)));
    assert_eq!(list.entries()[0].from, [1, 2]);
}

#[test]
fn what_was_left_from_before_keeps_its_words_in_front() {
    let mut list = List::default();
    list.restores(vec!["Write to Ana.".into()]);
    list.takes_up();
    next(&mut list, FIRST);
    let mut all = String::from("Write to Ana.");
    for words in ["And to Paula.", "And to Eva."] {
        says(&mut list, words);
        answers(&mut list, [Line::Change(1, step("write to all of them"))]);
        all = format!("{all} {words}");
        assert_eq!(list.turn(1), Some(Turn::Changes(What::Whole(all.clone()))));
    }
}
