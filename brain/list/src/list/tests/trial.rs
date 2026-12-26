//! They were taken to have finished, and go on before anything has come of the answer.

use super::*;

const CALENDAR: &str = "Open the calendar and look at Thursday.";
const JAZZ: &str = "And play some jazz.";

/// They say one more sentence.
pub fn says(list: &mut List, words: &str) {
    let last = list.heard().last().map_or(0, |last| last.number);
    list.hears(sentence(last + 1, words));
}

/// All that they said in this round goes to the first hand.
pub fn goes_whole(list: &mut List) -> Given {
    assert!(list.may_go_whole());
    let numbers = list.heard.iter().map(|sentence| sentence.number);
    let new: Vec<u64> = numbers.filter(|number| *number > list.round).collect();
    let words = list.words_from(&new);
    list.goes_whole(words, Instant::now()).0
}

/// One sentence went whole, as 1, and now they make a sound.
fn on_trial() -> List {
    let mut list = List::default();
    says(&mut list, CALENDAR);
    goes_whole(&mut list);
    list.talks();
    list
}

fn quest() -> Quest {
    Quest {
        asks: "when does the museum close".into(),
        within: Within::Web,
    }
}

#[test]
fn what_may_begin_at_once_keeps_the_answer_on_its_way() {
    for line in [
        Line::Now(1, step("open the calendar")),
        Line::Find(1, quest()),
        Line::Text(1, "Ana".into()),
    ] {
        let mut list = on_trial();
        assert_eq!(list.asks(), Some(Asked::default()));
        let (entries, sentences) = list.told();
        assert_eq!(
            (entries.len(), sentences.len()),
            (0, 1),
            "it is still to be written down"
        );
        for line in [line, Line::Ready(2, step("look at Thursday"))] {
            assert_eq!(list.tells(line, allows), []);
        }
        assert_eq!(list.answered(), []);
        assert_eq!((list.may_go_whole(), list.not_yet(1)), (false, vec![]));

        says(&mut list, JAZZ);
        assert_eq!(list.asks(), Some(Asked::default()), "at once");
        let (entries, sentences) = list.told();
        assert_eq!((entries.len(), sentences.len()), (1, 2));
        assert_eq!(entries[0].what, What::Whole(CALENDAR.into()));
        assert_eq!(entries[0].also, [1, 2]);
        let added = list.tells(Line::Now(3, step("play some jazz")), allows);
        assert_eq!((added, states(&list)), (vec![Event::Added(3)], vec!["taken", "now"]));
    }
}

#[test]
fn the_answer_to_a_question_is_their_first_sentence_again() {
    let mut list = on_trial();
    list.talks();
    assert!(list.has_heard(), "they go on with what is on trial");
    list.finishes();
    list.ends(1, Ended::Asks("Which one?".into()));
    list.talks();
    assert!(!list.has_heard() && list.may_go_whole());
}

#[test]
fn what_has_to_wait_anyway_is_one_question_with_all_their_words() {
    for line in [
        Line::Wait,
        Line::Done,
        Line::Ready(1, step("send the letter")),
        Line::Now(1, step("delete the last one")),
        Line::Now(1, Step::Answer("when am I free".into())),
        // These are about words that the hand has already.
        Line::Add(1, Part::Said(1)),
        Line::Change(1, step("open the mail")),
        Line::Undo(1),
        Line::UndoAll,
    ] {
        let mut list = on_trial();
        list.asks().unwrap();
        list.tells(line.clone(), allows);
        assert_eq!((list.answered(), states(&list)), (vec![], vec!["taken"]), "{line:?}");
        says(&mut list, JAZZ);
        assert_eq!((list.asks(), list.may_go_whole()), (None, true), "{line:?}");
        assert_eq!(list.not_yet(1), [Event::Changed(1)]);
        assert!(list.entries().is_empty() && list.has_heard() && list.goes_on());
        assert_eq!((list.asks(), list.may_go_whole()), (None, true));

        let given = goes_whole(&mut list);
        let both = format!("{CALENDAR} {JAZZ}");
        assert_eq!((given.what, given.said), (What::Whole(both.clone()), both));
        let whole = &list.entries()[0];
        assert_eq!((&whole.from[..], whole.is_added), (&[1, 2][..], false));
        list.talks();
        assert_eq!(list.asks(), Some(Asked::default()));
        assert_eq!(list.told().1.len(), 2, "it hears both once more");
    }
}

#[test]
fn what_something_came_of_stays_whatever_the_director_says() {
    let ways: [fn(&mut List); 2] = [|list| drop(list.did(1, 7)), |list| list.came_of(1)];
    for something_comes in ways {
        let mut list = on_trial();
        list.asks().unwrap();
        list.tells(Line::Ready(1, step("look at Thursday")), allows);
        something_comes(&mut list);
        list.tells(Line::Ready(2, step("say when I am free")), allows);
        list.answered();
        assert_eq!((list.may_go_whole(), list.not_yet(1)), (false, vec![]));
        assert_eq!(list.entries()[0].also, [1, 2]);
        says(&mut list, JAZZ);
        assert!(list.asks().is_some(), "that is for the list");
    }
}

/// Before they go on, so nobody asks it about those words any more.
#[test]
fn what_something_came_of_at_once_the_director_hears_of_as_it_is() {
    let mut list = List::default();
    says(&mut list, CALENDAR);
    goes_whole(&mut list);
    list.did(1, 7);
    list.talks();
    assert_eq!(list.asks(), None);
    says(&mut list, JAZZ);
    list.asks().unwrap();
    let (entries, _) = list.told();
    assert_eq!(entries[0].what, What::Whole(CALENDAR.into()));
    assert!(entries[0].also.is_empty(), "its own number counts");
}

#[test]
fn after_a_noise_all_is_as_before_it() {
    let mut list = on_trial();
    list.asks().unwrap();
    assert_eq!(list.finishes(), [Event::Finished]);
    let before = list.entries().to_vec();
    assert_eq!(list.tells(Line::Now(1, step("open the calendar")), allows), []);
    assert_eq!((list.answered(), list.lost(), list.asks()), (vec![], vec![], None));
    assert_eq!(list.entries(), before);
    // Nothing has come of it yet, and it was not answered.
    list.talks();
    assert!(list.asks().is_some());
    assert_eq!(list.not_yet(1), [Event::Changed(1)]);
}

#[test]
fn only_what_is_on_trial_can_go_away_and_only_once() {
    let mut list = on_trial();
    assert_eq!((list.not_yet(2), states(&list)), (vec![], vec!["taken"]));
    assert_eq!(list.not_yet(1), [Event::Changed(1)]);
    assert_eq!(list.not_yet(1), []);
    says(&mut list, JAZZ);
    let id = goes_whole(&mut list).id;
    list.did(id, 7);
    list.talks();
    assert_eq!((list.not_yet(id), states(&list)), (vec![], vec!["taken"]));
}

#[test]
fn an_answer_that_came_while_they_talked_goes_away_too() {
    for how in [
        done(),
        Ended::Done("You are free.".into()),
        Ended::Failed("there is no calendar".into()),
        Ended::Asks("Which Thursday?".into()),
    ] {
        let mut list = on_trial();
        list.ends(1, how.clone());
        says(&mut list, JAZZ);
        assert!(list.may_go_whole(), "{how:?}");
        assert_eq!(list.not_yet(1), [Event::Changed(1)], "{how:?}");
        assert_eq!((list.standing(), list.entries().len()), (Standing::default(), 0));
        let id = goes_whole(&mut list).id;
        assert_eq!((list.untold(), list.entries()[0].from.len()), (vec![], 2));
        assert!(list.ends(id, done()).contains(&Event::Over(1)));
    }
}

#[test]
fn an_answer_that_they_have_heard_stays() {
    // They are silent when it comes, or only made a sound.
    for makes_a_sound in [false, true] {
        let mut list = on_trial();
        if !makes_a_sound {
            list.finishes();
        }
        list.ends(1, Ended::Asks("Which Thursday?".into()));
        list.finishes();
        assert_eq!(list.untold(), [(1, Told::Asks("Which Thursday?".into()))]);
        says(&mut list, "The next one.");
        assert_eq!((list.not_yet(1), list.may_go_whole()), (vec![], true));
        let given = goes_whole(&mut list);
        assert_eq!(given.what, What::Whole("The next one.".into()));
        assert_eq!(given.said, format!("{CALENDAR} The next one."));
        assert_eq!(states(&list), ["dropped", "taken"]);
    }
}

#[test]
fn as_long_as_nothing_has_begun_nobody_asks_the_director() {
    let mut list = List::default();
    for words in ["Open the mail.", "And the calendar.", JAZZ, "And the map.", "Thanks."] {
        says(&mut list, words);
        assert_eq!((list.asks(), list.may_go_whole()), (None, true));
    }
    goes_whole(&mut list);
    assert_eq!(list.entries()[0].from, [1, 2, 3, 4, 5]);
}

#[test]
fn it_is_asked_once_for_each_trial() {
    let (mut list, mut asked) = (List::default(), vec![]);
    let mut last = None;
    for words in [CALENDAR, JAZZ, "And open the map.", "And the mail."] {
        says(&mut list, words);
        if let Some(id) = last {
            assert_eq!(list.not_yet(id), [Event::Changed(id)]);
        }
        last = Some(goes_whole(&mut list).id);
        // A noise, and then they go on.
        for _ in 0..2 {
            list.talks();
            while list.asks().is_some() {
                asked.push(list.told().1.len());
                list.tells(Line::Wait, allows);
                list.answered();
            }
            list.finishes();
        }
        list.talks();
    }
    assert_eq!(asked, [1, 2, 3, 4]);
}

/// What was said while it still thought about the first sentence is another question.
#[test]
fn it_hears_only_the_words_that_are_on_trial() {
    let mut list = on_trial();
    says(&mut list, JAZZ);
    list.asks().unwrap();
    let said: Vec<u64> = list.told().1.iter().map(|sentence| sentence.number).collect();
    assert_eq!(said, [1]);
    list.tells(Line::Now(1, step("open the calendar")), allows);
    list.answered();
    list.asks().unwrap();
    assert_eq!(list.told().1.len(), 2);
}

#[test]
fn when_the_director_fails_on_trial_all_goes_on_as_without_it() {
    let mut list = on_trial();
    list.asks().unwrap();
    assert_eq!((list.lost(), states(&list)), (vec![], vec!["taken"]));
    says(&mut list, JAZZ);
    assert_eq!((list.asks(), list.may_go_whole()), (None, true));
    list.not_yet(1);
    let id = goes_whole(&mut list).id;
    list.talks();
    assert_eq!(list.asks(), None, "it is asked nothing more in this order");

    // Now something has begun, and somebody would have to write down the rest.
    list.did(id, 7);
    says(&mut list, "And open the map.");
    assert_eq!((list.asks(), list.may_go_whole()), (None, false));
    assert_eq!(list.finishes(), [Event::Added(id + 1), Event::Finished]);
    assert_eq!(list.turn(id), Some(Turn::TakenBack));
    list.ends(id, Ended::GivesBack);
    let all = format!("{CALENDAR} {JAZZ} And open the map.");
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(all));
}

#[test]
fn the_numbers_of_every_trial_belong_to_what_stands_in_the_end() {
    let mut list = on_trial();
    let mut last = 1;
    for (number, words) in [(1, "And look at Friday."), (2, JAZZ)] {
        list.asks().unwrap();
        list.tells(Line::Ready(number, step("say when I am free")), allows);
        list.answered();
        says(&mut list, words);
        list.not_yet(last);
        last = goes_whole(&mut list).id;
        list.talks();
    }
    list.asks().unwrap();
    list.tells(Line::Now(7, step("play some jazz")), allows);
    list.answered();
    assert_eq!(list.get(last).unwrap().also, [1, 2, 7]);

    // The Director counts on from there, and no other entry gets one of these.
    says(&mut list, "And open the map.");
    list.asks().unwrap();
    assert_eq!(
        list.tells(Line::Now(8, step("open the map")), allows),
        [Event::Added(8)]
    );
}

/// The model may still write when nobody waits for that any more.
#[test]
fn what_it_says_to_a_question_that_was_given_up_changes_nothing() {
    let ways: [fn(&mut List); 3] = [
        |list| drop(list.finishes()),
        |list| drop(list.not_yet(1)),
        |list| drop(list.stops()),
    ];
    for gives_up in ways {
        let mut list = on_trial();
        list.asks().unwrap();
        list.tells(Line::Ready(1, step("look at Thursday")), allows);
        gives_up(&mut list);
        let before = list.entries().to_vec();
        for line in [Line::Now(1, step("open the mail")), Line::UndoAll, Line::Wait] {
            assert_eq!(list.tells(line, allows), []);
        }
        assert_eq!((list.lost(), list.answered()), (vec![], vec![]));
        assert_eq!(list.entries(), before);

        says(&mut list, JAZZ);
        list.not_yet(1);
        goes_whole(&mut list);
        list.talks();
        assert!(list.asks().is_some(), "the next question goes out");
    }
}

#[test]
fn what_they_add_is_for_the_list_until_all_that_was_there_is_done() {
    for how in [done(), Ended::Asks("Which map?".into())] {
        let mut list = List::default();
        says(&mut list, CALENDAR);
        goes_whole(&mut list);
        list.did(1, 7);
        says(&mut list, "And open the map.");
        assert!(!list.may_go_whole());
        list.asks().unwrap();
        list.tells(Line::Now(2, step("open the map")), allows);
        assert!(!list.may_go_whole(), "the Director has not answered");
        list.answered();
        list.finishes();
        list.ends(1, done());

        says(&mut list, JAZZ);
        assert!(!list.may_go_whole(), "the map waits for its turn");
        next(&mut list, FIRST);
        assert!(!list.may_go_whole(), "a hand is at it");
        list.ends(2, how);
        assert!(list.may_go_whole());
        assert_eq!(goes_whole(&mut list).what, What::Whole(JAZZ.into()));
    }
}

/// A scout has found it before they had finished, and no hand ever had it.
#[test]
fn what_was_looked_up_in_this_round_is_not_asked_again() {
    let mut list = List::new(Helpers {
        scouts: true,
        ..Helpers::default()
    });
    says(&mut list, "When does the museum close?");
    answers(&mut list, [Line::Find(1, quest())]);
    assert!(!list.may_go_whole());
    list.finds(
        &quest(),
        Finding::Answer(Material::of_a_page("At nine.", None).unwrap()),
    );
    assert_eq!((states(&list), list.may_go_whole()), (vec!["done"], false));
}

/// When a round ends the ears say nothing more about its sentences.
#[test]
fn what_they_said_in_a_round_stands_when_it_is_over() {
    let ends: [fn(&mut List); 2] = [|list| drop(goes_whole(list)), |list| drop(list.finishes())];
    for ends in ends {
        let mut list = List::default();
        says(&mut list, CALENDAR);
        says(&mut list, JAZZ);
        assert!(list.heard()[1].may_change);
        ends(&mut list);
        assert!(list.heard().iter().all(|sentence| !sentence.may_change));
    }
}

/// Nobody asked a model about it, and nothing that they say is lost.
#[test]
fn what_nobody_has_when_they_have_finished_goes_to_the_first_hand() {
    let mut list = List::default();
    says(&mut list, CALENDAR);
    assert_eq!(list.finishes(), [Event::Added(1), Event::Finished]);
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(CALENDAR.into()));

    // It is the answer to a question, too.
    list.ends(1, Ended::Asks("Which Thursday?".into()));
    list.untold();
    says(&mut list, "The next one.");
    list.finishes();
    assert_eq!(
        (states(&list), ids(&next(&mut list, FIRST))),
        (vec!["dropped", "now"], vec![2])
    );

    // The same beside an answer that is still on trial.
    let mut list = on_trial();
    says(&mut list, JAZZ);
    assert_eq!(list.finishes(), [Event::Added(2), Event::Finished]);
    assert_eq!(list.not_yet(1), [], "both of them count");
    list.ends(1, done());
    assert_eq!(next(&mut list, FIRST)[0].what, What::Whole(JAZZ.into()));
}
