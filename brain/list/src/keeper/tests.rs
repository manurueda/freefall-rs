mod told;
mod waits;

use dardo_gate::early::{Way, Why};
use dardo_kernel::noted::NoNotes;
use futures_util::FutureExt;
use futures_util::future::{join, join3};
use tokio::time::sleep;

use super::*;
use crate::entry::Hold;
use crate::line::Step;
use crate::list::testing::asks;
use crate::quest::NoScouts;

const FIRST: Hand = Hand::Operator(0);
const SECOND: Hand = Hand::Operator(1);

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

/// A gate that knows one word.
fn allows(_: &str, step: &str) -> Early {
    match step.starts_with("delete") {
        true => Early::Waits(Why::Deletes),
        false => Early::Yes(Way::Opens),
    }
}

/// They have said these, and go on.
fn heard(said: &[&str]) -> Rc<Keeper> {
    let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), Rc::new(NoNotes), allows);
    for (number, words) in (1..).zip(said) {
        keeper.hears(sentence(number, words));
        keeper.stands(number - 1);
    }
    keeper
}

/// The Director is asked, as if something of what they say had begun, and answers with
/// these.
fn answers(keeper: &Keeper, lines: impl IntoIterator<Item = Line>) {
    asks(&mut keeper.list.borrow_mut()).expect("there is something to ask it");
    lines.into_iter().for_each(|line| keeper.tells(line));
    keeper.answered();
}

fn ids(given: &[Given]) -> Vec<Id> {
    given.iter().map(|given| given.id).collect()
}

fn done() -> Ended {
    Ended::Done(String::new())
}

fn seconds(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

/// When that is over, in seconds from now.
async fn ends_at(what: impl Future) -> f32 {
    let start = Instant::now();
    what.await;
    start.elapsed().as_secs_f32()
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn hands_that_wait_get_what_is_written_down_and_never_the_same() {
    let keeper = heard(&["Open the mail.", "And the calendar."]);
    let first = async {
        let given = ids(&keeper.next(FIRST).await);
        sleep(seconds(5.0)).await;
        keeper.ends(1, done());
        given
    };
    let second = async {
        let start = Instant::now();
        let given = ids(&keeper.next(SECOND).await);
        (given, start.elapsed().as_secs())
    };
    let director = async {
        sleep(seconds(1.0)).await;
        answers(&keeper, [Line::Now(1, step("open the mail"))]);
        sleep(seconds(1.0)).await;
        keeper.hears(sentence(3, "For this week."));
        answers(&keeper, [Line::Now(2, step("open the calendar of this week"))]);
    };
    let (first, second, ()) = join3(first, second, director).await;
    assert_eq!(first, [1]);
    assert_eq!(second, (vec![2], 6), "as soon as the mail is open");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_gives_up_waiting_has_taken_nothing() {
    let keeper = heard(&["Open the mail.", "And the notes."]);
    let director = async {
        sleep(seconds(1.0)).await;
        answers(&keeper, [Line::Now(1, step("open the mail"))]);
    };
    // It stops waiting at the very moment when there is something.
    let gives_up = unless(sleep(seconds(1.0)), keeper.next(FIRST));
    let ((), gave_up) = join(director, gives_up).await;
    assert_eq!(gave_up, Err(()));
    assert_eq!(ids(&keeper.next(SECOND).await), [1]);
    assert!(keeper.next(FIRST).now_or_never().is_none(), "the other one has it");
    assert!(keeper.news(1).now_or_never().is_none());
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn a_hand_hears_what_becomes_of_what_it_has() {
    let keeper = heard(&["Open the photos.", "And the map."]);
    let lines = [
        Line::Now(1, step("open the photos")),
        Line::Now(2, step("open the map")),
    ];
    answers(&keeper, lines);
    assert_eq!(ids(&keeper.next(FIRST).await), [1, 2]);
    let hears = async |id| {
        let start = Instant::now();
        let turn = keeper.news(id).await;
        (turn, start.elapsed().as_secs())
    };
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.hears(sentence(3, "No, the notes. And no map."));
        answers(&keeper, [Line::Change(1, step("open the notes"))]);
        sleep(seconds(1.0)).await;
        keeper.takes_back(Which::This(2));
    };
    let (notes, map, ()) = join3(hears(1), hears(2), they).await;
    assert_eq!(notes, (Turn::Changes(What::Do("open the notes".into())), 1));
    assert_eq!(map, (Turn::TakenBack, 2));

    let ends = async {
        sleep(seconds(1.0)).await;
        keeper.finishes();
    };
    assert_eq!(join(hears(1), ends).await.0, (Turn::Finished, 1));
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_has_to_wait_is_given_out_again_once_they_have_finished() {
    let keeper = heard(&["Open the mail.", "And answer Ana."]);
    answers(&keeper, [Line::Now(1, step("answer Ana"))]);
    let before = keeper.next(FIRST).await;
    keeper.did(1, Did { line: 4, on: None });
    keeper.ends(1, Ended::Waits(Hold::Gate(Why::Sends)));
    let they = async {
        assert!(!keeper.has_finished(1));
        sleep(seconds(1.0)).await;
        keeper.finishes();
    };
    let (again, ()) = join(keeper.next(FIRST), they).await;
    assert_eq!(again, before, "the hand has the line that goes out now");
    assert!(keeper.has_finished(1));
    assert_eq!((keeper.order(1), keeper.order(9)), (1, 0));
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn the_director_is_asked_as_soon_as_they_go_on_and_hears_what_was_wrong() {
    let keeper = heard(&["Open the mail."]);
    assert!(keeper.question().now_or_never().is_none(), "one hand gets all of it");
    let id = keeper.goes_whole("Open the mail.".into()).id;
    assert!(keeper.question().now_or_never().is_none(), "they have finished");
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.talks();
    };
    let (question, ()) = join(keeper.question(), they).await;
    let numbers = |question: &Question| -> Vec<u64> { question.sentences.iter().map(|it| it.number).collect() };
    assert_eq!((numbers(&question), question.finished), (vec![1], false));
    assert_eq!(question.entries, [], "what is on trial is still to be written down");

    // It stands by itself now, so the next sentence is for the Director.
    keeper.tells(Line::Now(1, step("open the mail")));
    keeper.hears(sentence(2, "And send it to Ana."));
    assert!(keeper.question().now_or_never().is_none(), "one question at a time");
    let answers = async {
        sleep(seconds(1.0)).await;
        keeper.answered();
    };
    let (question, ()) = join(keeper.question(), answers).await;
    let whole = &question.entries[0];
    assert_eq!((whole.id, &whole.also[..]), (id, &[1][..]));
    assert_eq!(whole.what, What::Whole("Open the mail.".into()));
    assert_eq!((numbers(&question), question.finished), (vec![1, 2], false));

    keeper.tells(Line::Ready(2, Step::Send(9)));
    keeper.finishes();
    keeper.answered();
    let question = keeper.question().await;
    assert_eq!(question.refused, ["9: there is no 9 on the list"]);
    assert!(question.finished && question.entries.len() == 1);
}

/// They only made a sound, and its words have a hand already. The next question goes out
/// as always, and that hand goes on.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_that_nobody_waits_for_is_no_loss() {
    let keeper = heard(&["Open the mail."]);
    let id = keeper.goes_whole("Open the mail.".into()).id;
    keeper.talks();
    keeper.question().await;
    keeper.finishes();
    keeper.lost();
    assert_eq!(keeper.news(id).await, Turn::Finished);
    keeper.came_of(id);
    keeper.hears(sentence(2, "And the map."));
    keeper.question().await;
    keeper.tells(Line::Now(2, step("open the map")));
    keeper.answered();
    keeper.finishes();
    assert_eq!(keeper.news(id).await, Turn::Finished);

    // This time somebody waited for it.
    keeper.hears(sentence(3, "And the calendar."));
    keeper.question().await;
    keeper.finishes();
    keeper.lost();
    assert_eq!(keeper.news(id).await, Turn::TakenBack);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn silence_is_counted_from_the_call_and_anew_when_they_talk_again() {
    let keeper = heard(&["Open the mail."]);
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.finishes();
        // A noise, a moment before it would be over.
        sleep(seconds(2.0)).await;
        keeper.talks();
        sleep(seconds(0.5)).await;
        keeper.finishes();
        // One that begins and ends at once counts, too.
        sleep(seconds(2.0)).await;
        keeper.talks();
        keeper.finishes();
    };
    let (silent_at, ()) = join(ends_at(keeper.silent_for(seconds(2.5))), they).await;
    assert_eq!(silent_at, 8.0);
    sleep(seconds(60.0)).await;
    assert_eq!(ends_at(keeper.silent_for(seconds(2.5))).await, 2.5);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn a_voice_is_when_they_begin_the_next_time() {
    let keeper = heard(&["Open the mail."]);
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.hears(sentence(2, "And the notes."));
        sleep(seconds(1.0)).await;
        keeper.finishes();
        sleep(seconds(1.0)).await;
        keeper.talks();
    };
    assert_eq!(join(ends_at(keeper.voice()), they).await.0, 3.0);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn it_is_over_when_nothing_of_theirs_is_left() {
    let keeper = heard(&[]);
    keeper.adds(By::Program("Notes".into()), What::Whole("play a song".into()));
    assert!(!keeper.is_open());
    assert_eq!(ends_at(keeper.over()).await, 0.0);

    keeper.hears(sentence(1, "Open the mail."));
    let typed = keeper.adds(By::Typed, What::Whole("rename the folder".into()));
    let hands = async {
        sleep(seconds(1.0)).await;
        let given = keeper.goes_whole("Open the mail.".into());
        keeper.takes(typed, SECOND);
        sleep(seconds(1.0)).await;
        keeper.ends(given.id, done());
        assert!(keeper.is_open());
        sleep(seconds(1.0)).await;
        keeper.ends(typed, done());
    };
    assert_eq!(join(ends_at(keeper.over()), hands).await.0, 3.0);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_was_left_before_waits_until_they_want_it() {
    let keeper = heard(&[]);
    let left = vec!["Write to Ana.".to_owned(), "Open the mail.".to_owned()];
    keeper.restores(left.clone());
    assert_eq!((keeper.left(), keeper.shown().len()), (left, 2));
    assert!(!keeper.is_open() && keeper.next(FIRST).now_or_never().is_none());
    let they = async {
        sleep(seconds(1.0)).await;
        keeper.takes_up();
    };
    assert_eq!(ids(&join(keeper.next(FIRST), they).await.0), [1, 2]);
    keeper.stops();
    assert!(keeper.left().is_empty() && keeper.standing().of == 0);
}
