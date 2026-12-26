//! What went wrong when several things came together, each in a few steps. The
//! random lives look for more of that.

use dardo_writer::Text;

use super::trial::{goes_whole, says};
use super::*;

const SECOND: Hand = Hand::Operator(1);

/// "Write to Ana", and that it goes out.
fn a_text_and_its_sending() -> [Line; 2] {
    [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))]
}

/// They stopped it, and the hand that had it is still in the middle of a line.
#[test]
fn nobody_puts_back_what_was_stopped_before_its_hand_has_let_go() {
    for says_so in [true, false] {
        let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
        answers(&mut list, [Line::Now(1, step("open the mail"))]);
        next(&mut list, FIRST);
        list.did(1, 4);
        list.stops();
        list.takes_back(Which::This(1));
        assert_eq!(next(&mut list, SECOND), []);
        list.did(1, 5);
        // It may have been dropped with its line. Then it only asks for the next one.
        match says_so {
            true => assert_eq!(list.ends(1, Ended::GivesBack), []),
            false => assert!(list.lets_go(FIRST) && !list.lets_go(FIRST)),
        }
        assert_eq!(next(&mut list, SECOND)[0].undoes, [5, 4]);
        assert_eq!(next(&mut list, FIRST), [], "one of them is enough");
    }
}

/// They stopped it in the middle of a line, and before that has ended it is to be
/// another one.
#[test]
fn a_line_that_ends_after_a_stop_goes_back_before_anything_else() {
    let mut list = heard(Helpers::default(), &["Open the photos.", "And the map."]);
    answers(&mut list, [Line::Now(1, step("open the photos"))]);
    next(&mut list, FIRST);
    list.stops();
    list.hears(sentence(3, "No, wait."));
    list.hears(sentence(4, "Open the notes."));
    answers(&mut list, [Line::Change(1, step("open the notes"))]);
    assert_eq!(states(&list), ["now"], "nothing had run for it");
    assert_eq!(list.did(1, 4), [Event::Ran(1, 4), Event::Is(1)]);
    list.ends(1, Ended::GivesBack);
    assert_eq!(next(&mut list, SECOND)[0].undoes, [4]);
}

/// The Director failed at the map. Before they had finished everything else was done, so
/// all that is left goes to the first hand, and nothing of it goes there twice.
#[test]
fn what_goes_whole_makes_good_what_the_director_could_not_write_down() {
    let mut list = List::default();
    says(&mut list, "Open the mail.");
    goes_whole(&mut list);
    list.did(1, 4);
    says(&mut list, "And the map.");
    list.asks().unwrap();
    list.tells(Line::Ready(2, Step::Send(9)), allows);
    list.lost();
    list.ends(1, done());
    says(&mut list, "And the notes.");
    let given = goes_whole(&mut list);
    assert_eq!(given.what, What::Whole("And the map. And the notes.".into()));
    assert_eq!((states(&list), list.asks()), (vec!["done", "taken"], None));
    assert!(list.has_finished(given.id));
    list.talks();
    assert_eq!(list.asks(), None, "it is asked nothing more in this order");
    assert_eq!(list.not_yet(given.id), [Event::Changed(given.id)]);
}

/// They had finished for a moment, and went on before anybody could ask the Director.
#[test]
fn what_they_said_in_the_round_before_is_not_forgotten_behind_what_goes_whole() {
    let mut list = List::default();
    says(&mut list, "Open the mail.");
    goes_whole(&mut list);
    list.did(1, 4);
    says(&mut list, "And the map.");
    list.finishes();
    says(&mut list, "And the notes.");
    list.ends(1, done());
    assert!(!list.may_go_whole(), "somebody has to write down the map");
    list.asks().unwrap();
    assert_eq!(list.told().1.len(), 3);
}

/// They take the map back by a word of their own while the Director still writes.
#[test]
fn what_one_hand_has_since_does_not_begin_again_beside_it() {
    let mut list = List::default();
    says(&mut list, "Open the mail.");
    goes_whole(&mut list);
    list.did(1, 4);
    says(&mut list, "On Friday, and open the map.");
    list.asks().unwrap();
    let map = || Line::Now(2, step("open the map"));
    list.tells(map(), allows);
    list.takes_back(Which::This(2));
    list.tells(Line::Change(1, step("open the mail of Friday")), allows);
    assert_eq!(list.tells(map(), allows), []);
    assert_eq!(states(&list), ["taken", "dropped"]);
}

/// It was all of an order, so whoever does it knows what still holds of what it did.
#[test]
fn what_goes_back_stays_with_who_puts_it_back_when_it_becomes_another_one() {
    let mut list = heard(Helpers::default(), &["Open the mail."]);
    let id = list.goes_whole("Open the mail.".into(), Instant::now()).0.id;
    list.did(id, 4);
    list.ends(id, done());
    list.takes_back(Which::This(id));
    assert_eq!(next(&mut list, SECOND)[0].undoes, [4]);

    list.hears(sentence(2, "No, wait."));
    list.hears(sentence(3, "Open the notes."));
    answers(&mut list, [Line::Change(id, step("open the notes"))]);
    assert_eq!(next(&mut list, FIRST), [], "it is not back yet");
    list.ends(id, Ended::Undone(vec![]));
    let all = "Open the mail. No, wait. Open the notes.";
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(all.into()));
}

#[test]
fn what_they_add_to_an_order_that_is_over_belongs_to_the_new_one() {
    let mut list = heard(Helpers::default(), &["Write to Ana that I come.", "On Monday."]);
    answers(&mut list, [Line::Text(1, "Ana".into())]);
    list.finishes();
    next(&mut list, FIRST);
    assert_eq!(list.ends(1, done()).last(), Some(&Event::Over(1)));

    list.hears(sentence(3, "Oh, wait."));
    list.hears(sentence(4, "I bring the tent."));
    answers(&mut list, [Line::Add(1, Part::Said(4))]);
    assert_eq!(list.finishes(), [Event::Finished], "it was no noise");
    let What::Whole(words) = next(&mut list, FIRST).remove(0).what else {
        panic!("it is told in their own words");
    };
    assert!(words.ends_with("I bring the tent."), "{words}");
    assert_eq!(list.ends(1, done()), [Event::Is(1), Event::Over(2)]);
}

/// "Hm, what else." There was nothing else, and nothing that waits.
#[test]
fn a_wait_holds_up_no_order_of_which_nothing_waits() {
    let mut list = heard(Helpers::default(), &["Open the mail."]);
    answers(&mut list, [Line::Now(1, step("open the mail"))]);
    next(&mut list, FIRST);
    list.hears(sentence(2, "Hm, what else."));
    list.finishes();
    answers(&mut list, [Line::Wait]);
    assert!(!list.has_finished(1), "a line of it may still wait for their go");
    assert_eq!(list.ends(1, done()), [Event::Is(1), Event::Finished, Event::Over(1)]);
}

#[test]
fn as_long_as_a_text_is_not_written_its_sending_waits() {
    for how in [
        Ended::Asks("Which Ana?".into()),
        Ended::Wrote("I am late.".into()),
        Ended::Waits(Hold::Front),
        Ended::GivesBack,
    ] {
        let mut list = heard(Helpers::default(), &["Write to Ana.", "And send it."]);
        answers(&mut list, a_text_and_its_sending());
        list.finishes();
        next(&mut list, FIRST);
        assert_eq!(states(&list), ["taken", "taken"]);
        list.ends(1, how.clone());
        let send = &list.entries()[1];
        assert_eq!(
            (&send.what, &send.state),
            (&What::Send(1), &State::Ready(Hold::SaidSo)),
            "{how:?}"
        );
    }
}

/// "Write him a polite no": the hand has found the words, and has to wait with them.
/// The writer types them at the end. Without one a hand finds them once more, and hears
/// of that step alone.
#[test]
fn what_a_hand_has_written_is_the_writers_or_stays_the_step_that_it_was() {
    for writer in [true, false] {
        let helpers = Helpers {
            writer,
            ..Helpers::default()
        };
        let mut list = heard(helpers, &["Open the mail.", "Write him a polite no."]);
        let lines = [
            Line::Now(1, step("open the mail")),
            Line::Now(2, step("write him a polite no")),
        ];
        answers(&mut list, lines);
        next(&mut list, FIRST);
        list.ends(1, done());
        list.ends(2, Ended::Wrote("I am sorry, no.".into()));
        assert_eq!(states(&list), ["done", "ready"]);
        list.finishes();
        let (hand, what) = match writer {
            true => {
                let (to, text) = (
                    "here".into(),
                    Text::composed("I am sorry, no.".into(), Tongue::default()),
                );
                (Hand::Writer, What::Text { to, text })
            }
            false => (FIRST, What::Do("write him a polite no".into())),
        };
        assert_eq!(next(&mut list, hand)[0].what, what);
    }
}

/// They want to tell her when the train leaves, and a scout looks that up.
#[test]
fn a_text_waits_with_its_sending_so_it_goes_out_once() {
    let helpers = Helpers {
        scouts: true,
        ..Helpers::default()
    };
    let mut list = heard(helpers, &["Write to Ana when the train leaves.", "Send it."]);
    let quest = Quest {
        asks: "when does the train leave".into(),
        within: Within::Web,
    };
    let lines = [
        Line::Text(1, "Ana".into()),
        Line::Find(2, quest.clone()),
        Line::Ready(3, Step::Send(1)),
    ];
    answers(&mut list, lines);
    list.finishes();
    assert_eq!(next(&mut list, FIRST), []);
    list.finds(&quest, Finding::Nothing("no page has it".into()));
    assert_eq!(ids(&next(&mut list, FIRST)), [1, 2], "whoever writes it sends it");
    assert_eq!(states(&list), ["taken", "taken", "taken"]);
}

/// The text is of an order that is over, and grows once more.
#[test]
fn nothing_is_sent_before_its_text_is_written_whichever_order_that_is_of() {
    let helpers = Helpers {
        writer: true,
        ..Helpers::default()
    };
    let mut list = heard(helpers, &["Write here: the train is late.", "Thanks."]);
    answers(&mut list, [Line::Text(1, "here".into())]);
    list.finishes();
    next(&mut list, Hand::Writer);
    list.ends(1, done());

    list.hears(sentence(3, "Oh, I wait here."));
    list.hears(sentence(4, "And send it."));
    let lines = [Line::Ready(2, Step::Send(1)), Line::Add(1, Part::Said(3))];
    answers(&mut list, lines);
    assert_eq!(ids(&next(&mut list, Hand::Writer)), [1]);
    list.finishes();
    assert_eq!(next(&mut list, Hand::Writer), [], "it still writes");
    list.ends(1, done());
    assert_eq!(ids(&next(&mut list, Hand::Writer)), [2]);
}

#[test]
fn what_the_gate_holds_waits_again_whoever_gives_it_back() {
    let mut list = heard(Helpers::default(), &["Delete the last one.", "Open the notes."]);
    let lines = [
        Line::Now(1, step("delete the last one")),
        Line::Now(2, step("open the notes")),
    ];
    answers(&mut list, lines);
    list.finishes();
    assert_eq!(ids(&next(&mut list, FIRST)), [1, 2]);
    list.hears(sentence(3, "No, delete the notes."));
    answers(&mut list, [Line::Change(2, step("delete the notes"))]);
    list.ends(1, Ended::GivesBack);
    list.ends(2, Ended::GivesBack);
    let waits = State::Ready(Hold::Gate(Why::Deletes));
    assert!(list.entries().iter().all(|entry| entry.state == waits));
    assert_eq!(next(&mut list, FIRST), []);
}

/// What is sent can be given back, too, and is no earlier for that.
#[test]
fn what_is_told_or_sent_is_never_early_whatever_the_line_says() {
    let mut list = heard(Helpers::default(), &["Look at the bill.", "What do I owe?"]);
    answers(&mut list, [Line::Now(1, step("look at the bill"))]);
    list.hears(sentence(3, "Tell me only that."));
    let asks = Step::Answer("what do they owe".into());
    answers(&mut list, [Line::Now(1, asks)]);
    list.finishes();
    next(&mut list, FIRST);
    list.talks();
    list.ends(1, Ended::GivesBack);
    assert_eq!((states(&list), next(&mut list, FIRST)), (vec!["ready"], vec![]));
}

/// The Director is asked about the "Yes.", and nobody needs what it says.
#[test]
fn an_answer_to_somebody_else_holds_nothing_up() {
    let mut list = heard(Helpers::default(), &["Call the hut.", "Open the mail."]);
    let lines = [
        Line::Ready(1, step("call the hut")),
        Line::Now(2, step("open the mail")),
    ];
    answers(&mut list, lines);
    list.hears(sentence(3, "Yes."));
    assert!(list.asks().is_some());
    list.tells(Line::Now(3, step("say yes")), allows);
    assert_eq!(list.finishes(), []);
    assert_eq!(list.leaves_out(3), [Event::Is(3), Event::Finished]);
    assert_eq!(list.tells(Line::Now(4, step("say it again")), allows), []);
    assert_eq!((list.answered(), list.has_finished(1)), (vec![], true));
    assert_eq!(states(&list), ["ready", "now", "dropped"]);
}

/// It is as if nobody had asked about that "Yes.": it is neither a go nor a wait for
/// what they said before, and what was wrong before it still is.
#[test]
fn an_answer_to_somebody_else_changes_nothing_that_waits() {
    let call = || Line::Ready(1, step("call the hut"));
    let wrong = || Line::Ready(2, Step::Send(9));
    let refused = |list: &mut List| list.asks().map(|asked| asked.refused);
    for (before, because_of_it, asks) in [
        (vec![call()], Line::Wait, None),
        (vec![call(), Line::Wait], call(), Some(vec![])),
        (
            vec![call(), wrong()],
            Line::Done,
            Some(vec!["9: there is no 9 on the list".to_owned()]),
        ),
    ] {
        let mut list = heard(Helpers::default(), &["Call the hut.", "Open the mail."]);
        answers(&mut list, before);
        list.hears(sentence(3, "Yes."));
        list.finishes();
        list.asks().unwrap();
        list.tells(because_of_it, allows);
        let goes = !list.leaves_out(3).is_empty();
        assert_eq!((refused(&mut list), goes), (asks.clone(), asks.is_none()));
    }
}

/// The ears take a sentence back while the Director thinks about it.
#[test]
fn nothing_comes_of_a_sentence_that_was_never_said() {
    let mut list = heard(Helpers::default(), &["Open the mail."]);
    list.goes_whole("Open the mail.".into(), Instant::now());
    list.came_of(1);
    list.hears(sentence(2, "Open the notes."));
    assert!(list.asks().is_some());
    list.tells(Line::Now(2, step("open the notes")), allows);
    let never = Sentence {
        replaces: vec![2],
        ..sentence(3, "")
    };
    list.hears(never);
    assert_eq!(list.tells(Line::Now(3, step("open them big")), allows), []);
    list.answered();
    assert_eq!(states(&list), ["taken", "dropped"]);
    assert_eq!(list.finishes(), [Event::Finished]);
}

#[test]
fn a_line_that_is_written_again_comes_from_the_same_sentences() {
    let mut list = heard(Helpers::default(), &["Write to Ana.", "I come later."]);
    let words = || Line::Add(1, Part::Words("I come later.".into()));
    // It forgot to say that there is a text.
    answers(&mut list, [words()]);
    list.finishes();
    answers(&mut list, [Line::Text(1, "Ana".into()), words()]);
    let all = "Write to Ana. I come later.";
    assert_eq!(list.left(), [all]);
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(all.into()));
}

/// It is asked at the end about a call that waits. What it had been asked about last
/// was a noise.
#[test]
fn whatever_it_writes_at_the_end_comes_from_something_that_they_said() {
    let mut list = heard(Helpers::default(), &["Call the hut.", "One moment."]);
    answers(&mut list, [Line::Ready(1, step("call the hut")), Line::Wait]);
    list.hears(sentence(3, "Um."));
    answers(&mut list, [Line::Done]);
    let never = Sentence {
        replaces: vec![3],
        ..sentence(4, "")
    };
    list.hears(never);
    list.finishes();
    answers(&mut list, [Line::Text(2, "the hut".into())]);
    assert_eq!(list.entries()[1].from, [1, 2]);
}

#[test]
fn what_was_done_in_other_words_is_not_done_when_all_goes_to_one_hand() {
    let mut list = heard(Helpers::default(), &["Open the photos.", "And the map."]);
    answers(&mut list, [Line::Now(1, step("open the photos"))]);
    next(&mut list, FIRST);
    list.did(1, 4);
    list.hears(sentence(3, "No, the notes."));
    list.asks().unwrap();
    list.tells(Line::Change(1, step("open the notes")), allows);
    list.lost();
    list.finishes();
    list.ends(1, done());
    assert_eq!(
        (states(&list), &list.entries()[0].ran[..]),
        (vec!["dropped", "now"], &[4][..])
    );
}
