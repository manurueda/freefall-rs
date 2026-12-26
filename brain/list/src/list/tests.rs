mod asked;
mod cases;
mod left;
mod overtakes;
mod random;
mod trial;
mod untold;
mod waits;
mod whole;

use std::time::Duration;

use dardo_gate::early::{Early, Way, Why};
use dardo_undo::{Became, Stays, Taken, Thing};
use tokio::time::Instant;

use super::testing::asks;
use super::*;
use crate::line::{Line, Part, Step};
use crate::quest::{Material, Within};
use crate::shown::{How, Standing};
use crate::work::{Ended, Given, Turn};

const FIRST: Hand = Hand::Operator(0);

fn sentence(number: u64, words: &str) -> Sentence {
    Sentence {
        number,
        words: words.into(),
        goes_on: None,
        replaces: vec![],
        began: Instant::now(),
        ended: Instant::now(),
        may_change: true,
    }
}

fn step(words: &str) -> Step {
    Step::Do(words.into())
}

/// A gate that knows two words.
fn allows(_: &str, step: &str) -> Early {
    match step.split(' ').next() {
        Some("delete") => Early::Waits(Why::Deletes),
        Some("play") => Early::Yes(Way::Plays),
        _ => Early::Yes(Way::Opens),
    }
}

/// They say the words, one sentence after the other.
fn heard(helpers: Helpers, said: &[&str]) -> List {
    let mut list = List::new(helpers);
    for (number, words) in (1..).zip(said) {
        list.hears(sentence(number, words));
        list.stands(number - 1);
    }
    list
}

/// The Director is asked, and it answers with these.
fn answers(list: &mut List, lines: impl IntoIterator<Item = Line>) -> Vec<Event> {
    asks(list).expect("there is something to ask it");
    let mut events: Vec<Event> = lines.into_iter().flat_map(|line| list.tells(line, allows)).collect();
    events.extend(list.answered());
    events
}

fn next(list: &mut List, hand: Hand) -> Vec<Given> {
    list.next(hand, Instant::now()).0
}

fn ids(given: &[Given]) -> Vec<Id> {
    given.iter().map(|given| given.id).collect()
}

fn states(list: &List) -> Vec<&'static str> {
    list.entries().iter().map(|entry| entry.state.name()).collect()
}

fn done() -> Ended {
    Ended::Done(String::new())
}

#[test]
fn one_sentence_alone_asks_nobody_and_goes_whole_to_the_first_hand() {
    let mut list = List::default();
    list.hears(sentence(1, "Open the mail."));
    assert!(list.asks().is_none() && list.may_go_whole());

    let (given, events) = list.goes_whole("Open the mail.".into(), Instant::now());
    let id = given.id;
    assert_eq!(
        (given.what, given.said.as_str()),
        (What::Whole("Open the mail.".into()), "Open the mail.")
    );
    assert_eq!(events, [Event::Added(1), Event::Is(1), Event::Finished]);
    assert!(list.has_finished(id));
    assert_eq!(list.entries()[0].state, State::Taken(FIRST));
    assert_eq!(list.ends(id, done()), [Event::Is(1), Event::Over(1)]);
}

#[test]
fn a_noise_is_no_order() {
    let mut list = List::default();
    assert_eq!(list.talks(), []);
    assert_eq!(list.finishes(), []);
    list.hears(sentence(1, "Yes."));
    list.leaves_out(1);
    assert_eq!(list.finishes(), []);
    let (_, events) = list.goes_whole("Open the mail.".into(), Instant::now());
    assert!(events.contains(&Event::Finished) && list.entries()[0].order == 1);
}

#[test]
fn what_can_be_taken_back_begins_while_they_talk_and_the_rest_waits_for_the_end() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Send the letter to Ana."]);
    assert_eq!(asks(&mut list).map(|asked| asked.finished), Some(false));
    assert_eq!(asks(&mut list), None, "one question at a time");
    list.tells(Line::Now(1, step("open the mail")), allows);
    list.tells(Line::Ready(2, step("send the letter to Ana")), allows);
    assert_eq!(list.answered(), []);

    let given = next(&mut list, FIRST);
    assert_eq!(ids(&given), [1]);
    assert_eq!(given[0].said, "Open the mail. Send the letter to Ana.");
    assert!(given[0].is_named && !list.has_finished(1));
    list.ends(1, done());
    assert_eq!(next(&mut list, FIRST), []);

    assert_eq!(list.finishes(), [Event::Finished]);
    assert!(list.has_finished(2));
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);
    assert_eq!(list.ends(2, done()), [Event::Is(2), Event::Over(1)]);
}

#[test]
fn nothing_goes_out_before_the_director_has_answered_the_last_sentence() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Send the letter."]);
    answers(
        &mut list,
        [Line::Now(1, step("open the mail")), Line::Ready(2, step("send it"))],
    );
    next(&mut list, FIRST);
    list.hears(sentence(3, "No, leave it there."));
    list.asks().unwrap();
    assert_eq!(list.finishes(), []);
    assert!(!list.has_finished(2));
    list.tells(Line::Undo(2), allows);
    assert_eq!(list.answered(), [Event::Finished]);
    assert_eq!(states(&list), ["taken", "dropped"]);
}

#[test]
fn what_the_gate_holds_waits_and_holds_up_nothing_that_leads_nowhere() {
    let mut list = heard(Helpers::default(), &["Delete the last one.", "Play some jazz."]);
    let lines = [
        Line::Now(1, step("delete the last one")),
        Line::Now(2, step("play some jazz")),
    ];
    answers(&mut list, lines);
    assert_eq!(list.entries()[0].state, State::Ready(Hold::Gate(Why::Deletes)));
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);

    // The gate looks again at each line, and may hold what its words did not say.
    list.ends(2, Ended::Waits(Hold::Gate(Why::Unknown)));
    assert_eq!(next(&mut list, FIRST), []);
    list.finishes();
    assert_eq!(ids(&next(&mut list, FIRST)), [1, 2]);
}

#[test]
fn a_step_waits_for_the_one_before_it_when_another_hand_has_that() {
    let mut list = heard(Helpers::default(), &["Open the album.", "Go down to the lights."]);
    answers(&mut list, [Line::Now(1, step("open the album"))]);
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
    list.hears(sentence(3, "And make it bigger."));
    answers(&mut list, [Line::Now(2, step("make it bigger"))]);
    assert_eq!(next(&mut list, Hand::Operator(1)), []);
    list.ends(1, done());
    assert_eq!(ids(&next(&mut list, Hand::Operator(1))), [2]);
}

#[test]
fn what_they_add_stops_nothing_that_is_under_way() {
    let mut list = heard(Helpers::default(), &["Write a letter to Ana."]);
    list.goes_whole("Write a letter to Ana.".into(), Instant::now());
    list.did(1, 7);
    list.turn(1);

    assert_eq!(list.hears(sentence(2, "And open the calendar.")), [Event::GoesOn]);
    assert!(!list.has_finished(1), "it may be about that letter");
    let events = answers(&mut list, [Line::Now(2, step("open the calendar"))]);
    assert_eq!(events, [Event::Added(2)]);
    assert_eq!(list.turn(1), None);
    assert_eq!(list.entries()[0].state, State::Taken(FIRST));
    assert!(list.entries()[1].is_added && !list.entries()[0].is_added);

    assert_eq!(list.finishes(), [Event::Finished]);
    assert_eq!(list.turn(1), Some(Turn::Finished));
    assert!(list.has_finished(1));
}

#[test]
fn a_change_reaches_who_is_at_it_and_puts_back_first_what_was_for_other_words() {
    let mut list = heard(Helpers::default(), &["Open the photos.", "No, the notes."]);
    answers(&mut list, [Line::Now(1, step("open the photos"))]);
    next(&mut list, FIRST);
    list.did(1, 7);

    list.hears(sentence(3, "I mean the notes."));
    answers(&mut list, [Line::Change(1, step("open the notes"))]);
    assert_eq!(list.turn(1), Some(Turn::Changes(What::Do("open the notes".into()))));
    list.ends(1, Ended::GivesBack);
    assert_eq!(list.entries()[0].state, State::Undoing);

    let given = next(&mut list, FIRST);
    assert_eq!((&given[0].undoes[..], given.len()), (&[7][..], 1));
    assert_eq!(next(&mut list, FIRST), [], "somebody is at it");
    list.ends(1, Ended::Undone(vec![]));
    let given = next(&mut list, FIRST);
    assert_eq!((given[0].id, &given[0].what), (1, &What::Do("open the notes".into())));
    assert!(given[0].undoes.is_empty() && list.entries()[0].ran.is_empty());
}

#[test]
fn the_same_again_changes_nothing() {
    let mut list = heard(Helpers::default(), &["Open the photos.", "Yes, the photos."]);
    answers(&mut list, [Line::Now(1, step("open the photos"))]);
    next(&mut list, FIRST);
    list.ends(1, done());
    list.hears(sentence(3, "The photos."));
    assert_eq!(answers(&mut list, [Line::Change(1, step("open the photos"))]), []);
    assert_eq!(states(&list), ["done"]);
}

#[test]
fn what_they_do_not_want_never_begins_or_goes_back() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Now(2, step("open the notes")),
    ];
    answers(&mut list, lines);
    assert_eq!(ids(&next(&mut list, FIRST)), [1, 2]);
    list.did(1, 4);
    list.did(1, 5);
    list.ends(1, done());

    list.hears(sentence(3, "No, none of that."));
    answers(&mut list, [Line::UndoAll]);
    assert_eq!(list.turn(2), Some(Turn::TakenBack));
    assert_eq!(states(&list), ["undoing", "taken"]);
    list.ends(2, Ended::GivesBack);
    assert_eq!(states(&list), ["undoing", "dropped"], "nothing of the second ran");

    let given = next(&mut list, FIRST);
    assert_eq!((given[0].id, &given[0].undoes[..]), (1, &[5, 4][..]));
    let taken = vec![Taken {
        lines: vec![5, 4],
        what: Thing::Front,
        became: Became::Back,
    }];
    list.ends(1, Ended::Undone(taken.clone()));
    assert_eq!(list.entries()[0].state, State::Undone(taken));
    assert_eq!(list.finishes(), [Event::Finished, Event::Over(1)]);
}

#[test]
fn what_the_same_answer_wrote_before_is_not_wanted_either() {
    let mut list = heard(Helpers::default(), &["Open the calendar.", "No, forget all of that."]);
    asks(&mut list).unwrap();
    list.adds(By::Typed, What::Whole("play some jazz".into()));
    for line in [Line::Now(1, step("open the calendar")), Line::UndoAll] {
        list.tells(line, allows);
    }
    list.answered();
    assert_eq!(states(&list), ["now", "dropped"], "what they typed meanwhile stays");
}

#[test]
fn no_not_that_is_what_was_under_way_when_they_began_to_say_so() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
    let start = Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Now(2, step("open the notes")),
    ];
    answers(&mut list, lines);
    list.takes(1, FIRST, after(100));
    list.did(1, 1);
    list.ends(1, done());
    list.takes(2, FIRST, after(900));
    list.did(2, 2);
    list.ends(2, done());

    list.takes_back(Which::Last(after(500)));
    assert_eq!(states(&list), ["undoing", "done"]);
    list.takes_back(Which::Last(after(1000)));
    assert_eq!(states(&list), ["undoing", "undoing"]);
    assert_eq!(list.takes_back(Which::Last(after(2000))), []);
}

#[test]
fn a_number_that_somebody_else_has_is_another_one_for_all_of_that_answer() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
    answers(&mut list, [Line::Now(1, step("open the mail"))]);
    list.hears(sentence(3, "And the calendar."));
    list.asks().unwrap();
    // Meanwhile another program asks for something.
    let (typed, _) = list.adds(By::Program("Notes".into()), What::Whole("Play a song".into()));
    assert_eq!(typed, 2);
    assert_eq!(
        list.tells(Line::Now(2, step("open the calendar")), allows),
        [Event::Added(3)]
    );
    assert_eq!(
        list.tells(Line::Change(2, step("open the calendar of May")), allows)
            .len(),
        2
    );
    list.answered();
    assert_eq!(list.get(3).unwrap().what, What::Do("open the calendar of May".into()));

    // From now on it knows whose the 2 is.
    list.hears(sentence(4, "In the big one."));
    list.asks().unwrap();
    assert_eq!(list.tells(Line::Change(2, step("open it big")), allows), []);
    list.answered();
    list.hears(sentence(5, "Please."));
    let refused = list.asks().unwrap().refused;
    assert_eq!(refused, ["2: they did not say that one. UNDO 2 takes it back"]);
}

#[test]
fn a_line_that_cannot_be_is_said_again_once_and_then_all_goes_whole() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Send it to Ana."]);
    answers(&mut list, [Line::Now(1, step("open the mail"))]);
    next(&mut list, FIRST);
    list.ends(1, done());
    list.hears(sentence(3, "And that is all."));
    let wrong = || [Line::Ready(4, Step::Send(9)), Line::Add(1, Part::Said(3))];
    answers(&mut list, wrong());
    assert_eq!(list.finishes(), [], "it has to be asked once more");

    let asked = list.asks().unwrap();
    assert!(asked.finished);
    assert_eq!(asked.refused, ["9: there is no 9 on the list", "1: 1 is no text"]);
    wrong().into_iter().for_each(|line| drop(list.tells(line, allows)));
    assert_eq!(list.answered(), [Event::Added(2), Event::Finished]);
    assert_eq!(list.asks(), None);
    let all = "Open the mail. Send it to Ana. And that is all.";
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(all.into()));
}

#[test]
fn when_it_only_waits_it_is_asked_once_more_at_the_end() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Call my mother."]);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Ready(2, step("call my mother")),
    ];
    answers(&mut list, lines);
    list.hears(sentence(3, "Wait, where is my comb."));
    answers(&mut list, [Line::Wait]);
    assert_eq!(list.finishes(), []);
    assert_eq!(list.asks().map(|asked| asked.finished), Some(true));
    list.tells(Line::Done, allows);
    assert_eq!(list.answered(), [Event::Finished]);
}

#[test]
fn who_asks_it_to_wait_has_to_say_go() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Call my mother."]);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Ready(2, step("call my mother")),
    ];
    answers(&mut list, lines);
    list.hears(sentence(3, "But wait a minute."));
    answers(&mut list, [Line::Wait]);
    list.finishes();
    assert_eq!(answers(&mut list, [Line::Wait]), []);
    assert_eq!((list.asks(), list.has_finished(2)), (None, false));
    assert_eq!(ids(&next(&mut list, FIRST)), [1], "that can be taken back");
    list.ends(1, done());
    // A noise says nothing.
    list.talks();
    assert_eq!((list.finishes(), next(&mut list, FIRST)), (vec![], vec![]));

    list.hears(sentence(4, "Now call her."));
    answers(&mut list, [Line::Ready(2, step("call my mother"))]);
    assert_eq!(list.finishes(), [Event::Finished]);
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);
}

#[test]
fn without_an_answer_all_that_they_said_goes_whole_at_the_end() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
    let lines = [Line::Now(1, step("open the mail")), Line::Ready(2, step("send it"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.ends(1, done());
    list.hears(sentence(3, "And write that down."));
    list.asks().unwrap();
    assert_eq!(list.lost(), []);
    assert_eq!(list.asks(), None, "it is asked nothing more in this order");
    assert_eq!(list.finishes(), [Event::Is(2), Event::Added(3), Event::Finished]);
    assert_eq!(states(&list), ["done", "dropped", "now"]);
    assert_eq!(ids(&next(&mut list, FIRST)), [3]);
}

#[test]
fn a_stop_ends_all_of_it_and_puts_nothing_back() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Open the notes."]);
    let lines = [Line::Now(1, step("open the mail")), Line::Ready(2, step("send it"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    assert_eq!(list.stops().last(), Some(&Event::Over(1)));
    assert_eq!(states(&list), ["dropped", "dropped"]);
    // Its line was under way.
    assert_eq!(list.did(1, 8), [Event::Ran(1, 8)]);
    assert_eq!(list.ends(1, Ended::GivesBack), []);
    // They can still want that back.
    list.takes_back(Which::All);
    assert_eq!(next(&mut list, FIRST)[0].undoes, [8]);
}

#[test]
fn without_a_writer_a_text_is_written_at_the_end_in_their_own_words() {
    let said = ["Open the mail.", "Write to Ana that I come later.", "Send it."];
    let mut list = heard(Helpers::default(), &said);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Text(2, "Ana".into()),
        Line::Add(2, Part::Words("I come later.".into())),
        Line::Ready(3, Step::Send(2)),
    ];
    answers(&mut list, lines);
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
    list.ends(1, done());
    assert_eq!(next(&mut list, FIRST), []);

    list.finishes();
    let given = next(&mut list, FIRST);
    assert_eq!(ids(&given), [2], "whoever writes it sends it");
    let What::Whole(words) = &given[0].what else {
        panic!("{given:?}");
    };
    assert!(words.contains("Write to Ana") && words.ends_with("Send it."), "{words}");
    assert_eq!(states(&list), ["done", "taken", "taken"]);
    assert_eq!(list.ends(2, done()), [Event::Is(2), Event::Is(3), Event::Over(1)]);
}

#[test]
fn a_writer_has_the_text_as_soon_as_its_place_is_there() {
    let helpers = Helpers {
        writer: true,
        ..Helpers::default()
    };
    let mut list = heard(helpers, &["Open the notes.", "Write: the train is late."]);
    let lines = [
        Line::Now(1, step("open the notes")),
        Line::Text(2, "the notes".into()),
        Line::Add(2, Part::Words("The train is late.".into())),
    ];
    answers(&mut list, lines);
    assert_eq!(next(&mut list, Hand::Writer), []);
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
    list.ends(1, done());
    let given = next(&mut list, Hand::Writer);
    assert!(matches!(&given[0].what, What::Text { text, .. } if text.whole() == "The train is late."));

    list.hears(sentence(3, "I wait here."));
    answers(&mut list, [Line::Add(2, Part::Said(3)), Line::Ready(3, Step::Send(2))]);
    let Some(Turn::Changes(What::Text { text, .. })) = list.turn(2) else {
        panic!("it grows");
    };
    assert_eq!(text.whole(), "The train is late. I wait here.");
    assert_eq!(list.shown()[1].letters, 31);
    list.finishes();
    list.ends(2, done());
    assert_eq!(ids(&next(&mut list, Hand::Writer)), [3]);
}

#[test]
fn without_its_text_nothing_is_sent() {
    let mut list = heard(Helpers::default(), &["Write to Ana.", "No, do not."]);
    let lines = [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))];
    answers(&mut list, lines);
    list.takes_back(Which::This(1));
    assert_eq!(states(&list), ["dropped", "dropped"]);
}

#[test]
fn a_scout_looks_things_up_beside_the_work() {
    let helpers = Helpers {
        scouts: true,
        ..Helpers::default()
    };
    let quest = |asks: &str| Quest {
        asks: asks.into(),
        within: Within::Web,
    };
    let mut list = heard(helpers, &["When does the museum close?", "Open the mail."]);
    let lines = [
        Line::Find(1, quest("when does the museum close")),
        Line::Now(2, step("open the mail")),
        Line::Ready(3, step("send Ana that hour")),
    ];
    answers(&mut list, lines);
    assert_eq!(ids(&next(&mut list, FIRST)), [2], "it does not wait for the scout");
    list.ends(2, done());
    list.hears(sentence(3, "On Sunday."));
    answers(
        &mut list,
        [Line::Change(1, step("when does the museum close on Sunday"))],
    );
    assert_eq!(list.quests(), [quest("when does the museum close on Sunday")]);
    list.finishes();
    assert_eq!(next(&mut list, FIRST), []);

    let found = Finding::Answer(Material::of_a_page("At nine.", None).unwrap());
    list.finds(&quest("when does the museum close on Sunday"), found.clone());
    assert_eq!(list.quests(), []);
    let given = next(&mut list, FIRST);
    assert_eq!((given[0].id, &given[0].found[0].1), (3, &found));
}

#[test]
fn what_was_heard_wrong_is_mended_and_what_was_never_said_is_not_wanted() {
    let mut list = heard(Helpers::default(), &["Open the male.", "Open the notes."]);
    answers(&mut list, [Line::Now(1, step("open the male"))]);
    let right = Sentence {
        replaces: vec![1],
        ..sentence(3, "Open the mail.")
    };
    list.hears(right);
    assert_eq!(list.said(), "Open the mail. Open the notes.");
    assert!(list.asks().is_some());
    list.answered();

    let never = Sentence {
        replaces: vec![2, 3],
        ..sentence(4, "")
    };
    list.hears(never);
    assert_eq!((list.said().as_str(), &states(&list)[..]), ("", &["dropped"][..]));
}

#[test]
fn what_was_done_can_be_taken_back_until_the_next_order_is_over() {
    let mut list = List::default();
    for (number, line) in [(1, 11), (2, 12), (3, 13)] {
        list.hears(sentence(number, "Open the mail."));
        let id = list.goes_whole("Open the mail.".into(), Instant::now()).0.id;
        list.did(id, line);
        let events = list.ends(id, done());
        let forgotten = events.iter().find(|event| matches!(event, Event::Forgotten(_)));
        let last = Event::Forgotten(vec![line - 1]);
        assert_eq!(forgotten, (number > 1).then_some(&last));
    }
    assert_eq!(list.entries().len(), 1);
    assert_eq!(list.entries()[0].id, 3, "no number comes twice");
}

#[test]
fn what_was_typed_or_comes_from_a_program_waits_for_no_voice() {
    let mut list = heard(Helpers::default(), &["Open the mail."]);
    let (typed, _) = list.adds(By::Typed, What::Whole("Rename the folder".into()));
    let (program, _) = list.adds(By::Program("Notes".into()), What::Whole("Play a song".into()));
    assert!(list.has_finished(typed) && list.has_finished(program) && !list.has_finished(9));
    assert_eq!(next(&mut list, FIRST), [], "whoever they went to does them");

    // They can say what they think of what they typed.
    assert!(asks(&mut list).is_some());
    list.tells(Line::Undo(typed), allows);
    list.answered();
    assert_eq!(states(&list), ["dropped", "now"]);
}

#[test]
fn a_step_that_fails_before_all_is_said_is_tried_once_more_at_the_end() {
    let mut list = heard(Helpers::default(), &["Open the mail of Ana.", "The one of May."]);
    answers(&mut list, [Line::Now(1, step("open the mail of Ana"))]);
    next(&mut list, FIRST);
    list.ends(1, Ended::Failed("there are three".into()));
    assert_eq!((states(&list), next(&mut list, FIRST)), (vec!["ready"], vec![]));
    list.finishes();
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
    list.ends(1, Ended::Failed("there are three".into()));
    assert_eq!(states(&list), ["failed"]);
}

#[test]
fn an_answer_to_what_a_hand_asked_goes_on_from_there() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "And the chat of Ana."]);
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Now(2, step("open the chat of Ana")),
    ];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.ends(1, done());
    list.did(2, 3);
    list.ends(2, Ended::Asks("Which Ana?".into()));
    assert_eq!(list.shown()[1].how, How::Asks("Which Ana?".into()));
    list.hears(sentence(3, "My cousin."));
    answers(&mut list, [Line::Change(2, step("open the chat of Ana, my cousin"))]);
    assert_eq!(
        (states(&list), &list.entries()[1].ran[..]),
        (vec!["done", "now"], &[3][..])
    );
}

#[test]
fn what_was_left_before_begins_only_when_they_want_it() {
    let mut list = List::default();
    list.restores(vec!["Write to Ana".into()]);
    assert_eq!((next(&mut list, FIRST), list.finishes()), (vec![], vec![]));
    assert_eq!(list.takes_up(), [Event::Is(1)]);
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
}

#[test]
fn a_screen_sees_where_they_are() {
    let mut list = heard(
        Helpers::default(),
        &["Open the mail.", "Write to Ana.", "Open the notes."],
    );
    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Text(2, "Ana".into()),
        Line::Ready(3, Step::Send(2)),
        Line::Now(4, step("open the notes")),
    ];
    answers(&mut list, lines);
    list.takes(1, FIRST, Instant::now());
    let standing = |present, nth, of, ended| Standing {
        present,
        nth,
        of,
        ended,
    };
    assert_eq!(list.standing(), standing(Some(1), 1, 3, None));
    list.ends(1, done());
    list.takes(4, FIRST, Instant::now());
    assert_eq!(list.standing(), standing(Some(4), 3, 3, Some(1)));
    list.takes_back(Which::This(2));
    list.ends(4, done());
    assert_eq!(list.standing(), standing(None, 2, 2, Some(4)));
}

#[test]
fn a_hand_that_holds_a_line_hears_of_it_until_it_may_go_out() {
    let mut list = heard(Helpers::default(), &["Write to Ana.", "And to Paula."]);
    let lines = [Line::Now(1, step("write to Ana")), Line::Now(2, step("write to Paula"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.did(1, 5);
    list.ends(1, Ended::Waits(Hold::Gate(Why::Sends)));
    list.ends(2, Ended::Waits(Hold::Gate(Why::Sends)));
    assert_eq!(list.turn(1), None);

    list.hears(sentence(3, "No, only to Paula, and to Eva."));
    let lines = [Line::Undo(1), Line::Change(2, step("write to Paula and Eva"))];
    answers(&mut list, lines);
    assert_eq!(list.turn(1), Some(Turn::TakenBack));
    let what = What::Do("write to Paula and Eva".into());
    assert_eq!(list.turn(2), Some(Turn::Changes(what)));
    assert_eq!(states(&list), ["undoing", "now"]);
    next(&mut list, FIRST);
    list.ends(1, Ended::Undone(vec![]));
    assert_eq!(ids(&next(&mut list, FIRST)), [2]);
    assert_eq!(list.turn(2), None, "it has it again, as it is now");
}

#[test]
fn what_a_hand_had_not_heard_when_it_was_done_is_done_again() {
    let helpers = Helpers {
        writer: true,
        ..Helpers::default()
    };
    let mut list = heard(helpers, &["Write Ana: the train is late.", "Open the notes."]);
    let lines = [
        Line::Text(1, "Ana".into()),
        Line::Add(1, Part::Words("The train is late.".into())),
        Line::Now(2, step("open the notes")),
    ];
    answers(&mut list, lines);
    next(&mut list, Hand::Writer);
    next(&mut list, FIRST);
    list.did(2, 9);
    list.hears(sentence(3, "I wait here. And I mean the mail."));
    let lines = [
        Line::Add(1, Part::Words("I wait here.".into())),
        Line::Change(2, step("open the mail")),
    ];
    answers(&mut list, lines);
    list.ends(1, done());
    list.ends(2, done());
    assert_eq!(states(&list), ["now", "undoing"]);
}

#[test]
fn a_text_that_the_writer_cannot_write_goes_to_the_first_operator() {
    let helpers = Helpers {
        writer: true,
        ..Helpers::default()
    };
    let mut list = heard(helpers, &["Write to Ana that I come.", "Send it."]);
    let lines = [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))];
    answers(&mut list, lines);
    next(&mut list, Hand::Writer);
    list.ends(1, Ended::GivesBack);
    assert_eq!(
        (next(&mut list, Hand::Writer), next(&mut list, FIRST)),
        (vec![], vec![])
    );
    list.finishes();
    assert_eq!(next(&mut list, Hand::Operator(1)), []);
    let given = next(&mut list, FIRST);
    assert_eq!(given[0].what, What::Whole("Write to Ana that I come. Send it.".into()));
    assert_eq!((given.len(), states(&list)), (1, vec!["taken", "taken"]));
}

#[test]
fn whoever_writes_a_text_hears_that_it_is_not_to_be_sent() {
    let mut list = heard(Helpers::default(), &["Write to Ana that I come.", "Send it."]);
    answers(&mut list, [Line::Text(1, "Ana".into()), Line::Ready(2, Step::Send(1))]);
    list.finishes();
    next(&mut list, FIRST);
    list.turn(1);
    list.hears(sentence(3, "No, do not send it."));
    answers(&mut list, [Line::Undo(2)]);
    assert!(matches!(list.turn(1), Some(Turn::Changes(What::Whole(_)))));
    assert_eq!(states(&list), ["taken", "dropped"]);
    list.ends(1, Ended::GivesBack);
    list.finishes();
    assert_eq!(ids(&next(&mut list, FIRST)), [1]);
}

#[test]
fn what_no_scout_finds_a_hand_looks_for_on_the_screen() {
    let helpers = Helpers {
        scouts: true,
        ..Helpers::default()
    };
    let quest = Quest {
        asks: "when does the train leave".into(),
        within: Within::Open,
    };
    let mut list = heard(helpers, &["When does the train leave?", "Open the mail."]);
    answers(&mut list, [Line::Find(1, quest.clone())]);
    assert_eq!((list.quests(), next(&mut list, FIRST)), (vec![quest.clone()], vec![]));
    list.finds(&quest, Finding::Nothing("no tab has it".into()));
    assert_eq!(list.quests(), []);
    let given = next(&mut list, FIRST);
    assert_eq!((&given[0].what, given[0].is_named), (&What::Find(quest), false));
}

/// A word for a password is in "passport", and nobody can tell. So it is no scout's, and
/// lost it is not either.
#[test]
fn what_may_hold_a_secret_waits_for_their_last_word_and_is_done_on_the_screen() {
    let helpers = Helpers {
        scouts: true,
        ..Helpers::default()
    };
    let quest = Quest {
        asks: "who takes passport photos on Elm Street".into(),
        within: Within::Web,
    };
    let mut list = heard(helpers, &["Who takes passport photos?", "On Elm Street."]);
    answers(&mut list, [Line::Find(1, quest.clone())]);
    assert_eq!((list.quests(), next(&mut list, FIRST)), (vec![], vec![]));
    assert_eq!(list.refused, Vec::<String>::new());
    list.finishes();
    let given = next(&mut list, FIRST);
    assert_eq!((list.quests(), &given[0].what), (vec![], &What::Find(quest)));
}

#[test]
fn when_all_goes_to_one_hand_the_others_leave_it_as_it_is() {
    let mut list = heard(Helpers::default(), &["Open the mail.", "Write to Ana."]);
    let lines = [Line::Now(1, step("open the mail")), Line::Now(2, step("write to Ana"))];
    answers(&mut list, lines);
    next(&mut list, FIRST);
    list.ends(1, done());
    list.did(2, 6);
    list.hears(sentence(3, "And to Paula."));
    list.asks().unwrap();
    list.lost();
    list.finishes();
    assert_eq!(list.turn(2), Some(Turn::TakenBack));
    assert_eq!(next(&mut list, FIRST), [], "it still has the other one");
    list.ends(2, Ended::GivesBack);
    assert_eq!(states(&list), ["done", "dropped", "now"], "nothing goes back");
    assert_eq!(ids(&next(&mut list, FIRST)), [3]);
}

#[test]
fn what_a_program_wants_goes_on_beside_their_orders() {
    let mut list = List::default();
    let (id, _) = list.adds(By::Program("Notes".into()), What::Whole("Play a song".into()));
    list.takes(id, FIRST, Instant::now());
    for number in 1..3 {
        list.hears(sentence(number, "Open the mail."));
        assert!(
            list.may_go_whole() && list.asks().is_none(),
            "nothing of theirs is open"
        );
        let whole = list.goes_whole("Open the mail.".into(), Instant::now()).0.id;
        assert!(list.ends(whole, done()).contains(&Event::Over(number as u32)));
    }
    assert_eq!(states(&list), ["taken", "done"]);
    assert_eq!(list.shown().len(), 2);
    list.takes_back(Which::All);
    assert_eq!(states(&list), ["taken", "dropped"], "that one is not theirs");
}

/// It can change each time that they begin to talk. Their own words are the same.
#[test]
fn a_text_is_in_the_language_that_they_speak_when_it_begins() {
    let mut list = heard(Helpers::default(), &["Write to Ana."]);
    list.knows(vec!["Dardo".into()]);
    for (number, tongue) in [(1, Tongue::ENGLISH), (2, Tongue::SPANISH)] {
        list.speaks(tongue);
        list.hears(sentence(u64::from(number) + 1, "Escribe a Ana."));
        answers(&mut list, [Line::Text(number, "Ana".into())]);
        let text = What::Text {
            to: "Ana".into(),
            text: dardo_writer::Text::new(tongue),
        };
        assert_eq!(list.get(number).unwrap().what, text);
        assert_eq!(list.names, ["Dardo"]);
    }
}

#[test]
fn a_text_and_a_step_do_not_become_each_other() {
    let mut list = heard(Helpers::default(), &["Call my sister.", "Write to Ana."]);
    let lines = [Line::Ready(1, step("call my sister")), Line::Text(2, "Ana".into())];
    answers(&mut list, lines);
    list.hears(sentence(3, "To Paula."));
    let lines = [
        Line::Text(1, "Paula".into()),
        Line::Now(2, step("open the chat of Paula")),
        Line::Text(2, "Paula".into()),
    ];
    answers(&mut list, lines);
    assert_eq!(list.shown()[1].words, "Paula");
    list.finishes();
    let refused = list.asks().unwrap().refused;
    assert_eq!(refused, ["1: 1 is no text", "2: 2 is a text"]);
}

#[test]
fn what_could_not_go_back_because_they_stopped_it_can_be_asked_for_once_more() {
    let mut list = heard(Helpers::default(), &["Open the mail."]);
    let id = list.goes_whole("Open the mail.".into(), Instant::now()).0.id;
    list.did(id, 3);
    list.ends(id, done());
    let mut goes_back = |became| {
        let goes = !list.takes_back(Which::This(id)).is_empty();
        next(&mut list, FIRST);
        let taken = Taken {
            lines: vec![3],
            what: Thing::Opened,
            became,
        };
        list.ends(id, Ended::Undone(vec![taken]));
        goes
    };
    assert!(goes_back(Became::Stuck(Stays::Stopped)));
    assert!(goes_back(Became::Back));
    assert!(!goes_back(Became::Back), "it is back");
}
