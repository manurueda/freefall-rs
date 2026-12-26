//! The test plays the Director: it says when a line is written and when the answer is over.

use std::cell::{Cell, RefCell};

use dardo_gate::early::{Early, Way};
use dardo_kernel::noted::NoNotes;
use dardo_kernel::{Job, ModelError, Sentence};
use dardo_list::{Did, Ended, Helpers, Id, NoScouts, Question, Step, Turn, Work};
use futures_util::future::{LocalBoxFuture, join};
use futures_util::stream::poll_fn;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep};

use super::*;
use crate::testing::FakeDesk;

/// What the Director was asked, and where it answers.
#[derive(Default)]
struct Script {
    /// It takes so long to get warm.
    warms_in: Cell<Duration>,
    /// So often it was told to.
    warmed: Cell<usize>,
    asked: RefCell<Vec<(Front, Question)>>,
    /// Its answer to the last question goes there, until it is over.
    answer: RefCell<Option<UnboundedSender<Result<Line, Lost>>>>,
}

impl Script {
    fn says(&self, line: Result<Line, Lost>) {
        self.answer.borrow().as_ref().unwrap().send(line).unwrap();
    }

    fn ends(&self) {
        self.answer.take();
    }

    /// Somebody waits for the rest of its answer.
    fn is_heard(&self) -> bool {
        self.answer.borrow().as_ref().is_some_and(|answer| !answer.is_closed())
    }

    /// The numbers of the sentences in each question.
    fn asked_about(&self) -> Vec<Vec<u64>> {
        let asked = self.asked.borrow();
        asked.iter().map(|(_, question)| said(question)).collect()
    }
}

struct Played(Rc<Script>);

impl Director for Played {
    fn warm(&mut self) -> LocalBoxFuture<'_, ()> {
        self.0.warmed.set(self.0.warmed.get() + 1);
        Box::pin(sleep(self.0.warms_in.get()))
    }

    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>> {
        let question = Question {
            entries: now.entries.to_vec(),
            sentences: now.sentences.to_vec(),
            refused: now.refused.to_vec(),
            finished: now.finished,
        };
        self.0.asked.borrow_mut().push((now.front.clone(), question));
        let (answer, mut lines) = unbounded_channel();
        self.0.answer.replace(Some(answer));
        Box::pin(poll_fn(move |cx| lines.poll_recv(cx)))
    }
}

/// They talk, a hand works, and the Director is asked beside both.
struct Call {
    keeper: Rc<Keeper>,
    desk: Rc<FakeDesk>,
    director: Rc<Script>,
    /// So many sentences.
    said: Cell<u64>,
    directs: Job<Infallible>,
}

impl Call {
    fn begins() -> Call {
        Call::warm_after(0.0)
    }

    fn warm_after(time: f32) -> Call {
        let allows = |_: &str, _: &str| Early::Yes(Way::Opens);
        let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), Rc::new(NoNotes), allows);
        let (desk, director) = (Rc::<FakeDesk>::default(), Rc::<Script>::default());
        director.warms_in.set(seconds(time));
        let directs = directs(Box::new(Played(director.clone())), keeper.clone(), desk.clone());
        Call {
            keeper,
            desk,
            director,
            said: Cell::default(),
            directs: Job::spawn(directs),
        }
    }

    /// A question is under way, and they go on.
    async fn asked() -> Call {
        let call = Call::begins();
        moment().await;
        call.orders("Open the mail.");
        call.says("And the notes.");
        moment().await;
        call
    }

    fn says(&self, words: &str) {
        let (number, now) = (self.said.get() + 1, Instant::now());
        self.said.set(number);
        self.keeper.stands(number - 1);
        self.keeper.hears(Sentence {
            number,
            words: words.into(),
            goes_on: None,
            replaces: vec![],
            began: now,
            ended: now,
            may_change: true,
        });
    }

    /// They say that, and a hand is at it: a line of it has run. So whatever they say next is for the Director.
    fn orders(&self, words: &str) -> Id {
        self.says(words);
        let id = self.keeper.goes_whole(words.into()).id;
        self.keeper.did(id, Did { line: 1, on: None });
        id
    }
}

fn said(question: &Question) -> Vec<u64> {
    question.sentences.iter().map(|sentence| sentence.number).collect()
}

fn opens(number: Id, what: &str) -> Line {
    Line::Now(number, Step::Do(format!("open {what}")))
}

fn seconds(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

/// Whatever can be done now is done after that.
async fn moment() {
    sleep(Duration::from_millis(10)).await;
}

/// What came of it, and after how many seconds.
async fn timed<T>(what: impl Future<Output = T>) -> (T, f32) {
    let start = Instant::now();
    (what.await, start.elapsed().as_secs_f32())
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_they_add_is_asked_about_while_they_still_talk() {
    let call = Call::asked().await;
    assert_eq!(call.director.asked_about(), [[1, 2]]);
    assert!(!call.director.asked.borrow()[0].1.finished);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn each_line_is_on_the_list_as_soon_as_it_is_written() {
    let call = Call::asked().await;
    for (number, what) in [(2, "the notes"), (3, "the last one")] {
        call.director.says(Ok(opens(number, what)));
        moment().await;
        let list = call.keeper.shown();
        let last = list.last().map(|last| (last.id, last.words.clone()));
        assert_eq!(last, Some((number, format!("open {what}"))));
        assert!(call.director.is_heard(), "more may come");
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_they_say_during_an_answer_is_one_question_as_soon_as_that_is_over() {
    let call = Call::asked().await;
    for words in ["And the map.", "And the calendar."] {
        call.says(words);
        sleep(seconds(1.0)).await;
    }
    assert_eq!(call.director.asked_about().len(), 1, "one at a time");
    call.director.ends();
    moment().await;
    assert_eq!(call.director.asked_about()[1..], [[1, 2, 3, 4]]);
}

/// Then all of it goes to one hand, and whoever has a part of it gives that back.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_is_lost_two_and_a_half_seconds_after_their_end_or_its_last_line() {
    for (line_at, lost_at) in [(None, 2.5), (Some(2.0), 4.5)] {
        let call = Call::asked().await;
        sleep(seconds(60.0)).await;
        assert!(call.director.is_heard(), "while they talk nobody is in a hurry");
        call.keeper.finishes();
        let writes = async {
            if let Some(at) = line_at {
                sleep(seconds(at)).await;
                call.director.says(Ok(opens(2, "the notes")));
            }
        };
        let (lost, ()) = join(timed(call.keeper.news(1)), writes).await;
        assert_eq!(lost, (Turn::TakenBack, lost_at));
        assert!(!call.director.is_heard());
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn one_that_fails_is_asked_again_with_the_next_order_and_not_before() {
    let call = Call::asked().await;
    call.director.says(Err(Lost::Gone(ModelError::other("no network"))));
    moment().await;
    assert!(!call.director.is_heard());
    call.says("And the map.");
    moment().await;
    assert_eq!(call.director.asked_about().len(), 1);

    call.keeper.stops();
    call.orders("Open the photos.");
    call.says("And the calendar.");
    moment().await;
    assert_eq!(call.director.asked_about()[1..], [[4, 5]]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn a_line_that_was_not_taken_goes_back_to_it_with_the_reason() {
    let call = Call::asked().await;
    call.director.says(Ok(Line::Undo(9)));
    call.director.ends();
    moment().await;
    call.says("And the map.");
    moment().await;
    let asked = call.director.asked.borrow();
    let refused: Vec<_> = asked.iter().map(|(_, question)| question.refused.as_slice()).collect();
    assert!(
        matches!(refused[..], [[], [why]] if why.starts_with("9: ")),
        "{refused:?}"
    );
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn it_is_warm_from_the_start_and_again_when_they_begin_to_talk() {
    let call = Call::begins();
    let so_far = || (call.director.warmed.get(), call.director.asked_about().len());
    moment().await;
    assert_eq!(so_far(), (1, 0));
    for order in 1..=2 {
        call.keeper.talks();
        moment().await;
        assert_eq!(so_far(), (order + 1, order - 1), "their first sound is no question");
        call.orders("Open the mail.");
        call.says("And the notes.");
        moment().await;
        assert_eq!(so_far(), (order + 1, order), "what waits does not wait for that, too");
        call.keeper.stops();
        moment().await;
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn what_they_say_while_it_warms_is_asked_about_as_soon_as_it_is_warm() {
    let call = Call::warm_after(1.0);
    call.orders("Open the mail.");
    call.says("And the notes.");
    sleep(seconds(0.5)).await;
    call.says("And the map.");
    sleep(seconds(0.4)).await;
    assert!(call.director.asked_about().is_empty());
    sleep(seconds(0.2)).await;
    assert_eq!(call.director.asked_about(), [[1, 2, 3]]);
}

/// A model can take a minute to end the answer that was dropped last.
#[tokio::test(flavor = "local", start_paused = true)]
async fn they_wait_no_longer_for_one_that_does_not_get_warm() {
    let call = Call::warm_after(60.0);
    call.orders("Open the mail.");
    call.says("And the notes.");
    sleep(seconds(1.0)).await;
    call.keeper.finishes();
    assert_eq!(timed(call.keeper.news(1)).await, (Turn::TakenBack, 2.5));

    sleep(seconds(60.0)).await;
    assert!(call.director.asked_about().is_empty(), "it is warm now, and too late");
    call.keeper.stops();
    call.orders("Open the photos.");
    call.says("And the calendar.");
    moment().await;
    assert_eq!(call.director.asked_about(), [[3, 4]]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn an_answer_that_nobody_needs_any_more_is_dropped_and_what_they_say_next_is_asked_about() {
    let call = Call::asked().await;
    call.keeper.stops();
    call.director.says(Ok(opens(2, "the notes")));
    moment().await;
    assert!(!call.director.is_heard());
    let is_there = call.keeper.shown().iter().any(|shown| shown.words == "open the notes");
    assert!(!is_there, "that line came too late");

    call.orders("Open the photos.");
    call.says("And the calendar.");
    moment().await;
    assert_eq!(call.director.asked_about(), [[1, 2], [3, 4]]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn it_is_told_the_app_in_front_the_whole_list_and_what_they_said_in_this_order() {
    let call = Call::begins();
    let mail = call.orders("Open the mail.");
    call.keeper.ends(mail, Ended::Done(String::new()));
    call.orders("Open the calendar.");
    call.says("When does the train leave?");
    moment().await;
    call.director.ends();
    call.desk.front_app.replace(Some("Calendar".into()));
    call.says("And write that down.");
    call.keeper.finishes();
    moment().await;

    let asked = call.director.asked.borrow();
    let told = asked.iter().map(|(front, question)| {
        let entries: Vec<Id> = question.entries.iter().map(|entry| entry.id).collect();
        (front.clone(), entries, said(question), question.finished)
    });
    let calendar = Front {
        app: "Calendar".into(),
        writes: false,
    };
    let expected = [
        (Front::default(), vec![1, 2], vec![2, 3], false),
        (calendar, vec![1, 2], vec![2, 3, 4], true),
    ];
    assert_eq!(told.collect::<Vec<_>>(), expected);
}

/// The next one has the same list.
#[tokio::test(flavor = "local", start_paused = true)]
async fn a_conversation_that_ends_leaves_no_question_open() {
    let call = Call::asked().await;
    drop(call.directs);
    moment().await;
    assert!(!call.director.is_heard());
    assert!(call.keeper.needs_no_answer().now_or_never().is_some());
    let still_there = (Rc::strong_count(&call.keeper), Rc::strong_count(&call.director));
    assert_eq!(still_there, (1, 1));
}
