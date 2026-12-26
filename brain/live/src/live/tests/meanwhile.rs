//! A conversation with a list. Whoever says one thing after another sees and hears what they do without one, and what
//! they say on top of that changes the list while the hand works.

mod as_ever;
mod at_work;
mod lost;
mod on_trial;
mod unheard;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::iter::repeat_n;
use std::ops::Deref;

use dardo_director::{Lost, Now};
use dardo_gate::early::{Early, Way};
use dardo_kernel::noted::NoNotes;
use dardo_lines::LineId;
use dardo_list::{Helpers, Id, Line, NoScouts, Step};
use dardo_planner::How;
use dardo_undo::{Became, Taken, Thing};
use futures_util::StreamExt;
use futures_util::future::ready;
use futures_util::stream::{self, LocalBoxStream};
use tokio::time::Instant;

use super::*;
use crate::testing::FakeDesk;

/// What the Director does when it is asked.
#[derive(Clone)]
enum Answer {
    /// It writes these after so many milliseconds.
    Writes(u64, Vec<Line>),
    /// Nobody hears of it again.
    Never,
    Fails,
}

/// A Director that plays its answers in order. After them nothing follows from what they say.
#[derive(Default)]
struct Script {
    answers: RefCell<VecDeque<Answer>>,
    /// All that they had said each time, and whether they had finished.
    asked: RefCell<Vec<(String, bool)>>,
}

struct Scripted(Rc<Script>);

impl Director for Scripted {
    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>> {
        let said = now.sentences.iter().fold(String::new(), |before, it| it.after(&before));
        self.0.asked.borrow_mut().push((said, now.finished));
        let answer = self.0.answers.borrow_mut().pop_front();
        match answer.unwrap_or(Answer::Writes(0, vec![Line::Done])) {
            Answer::Never => stream::pending().boxed_local(),
            Answer::Fails => stream::iter([Err(Lost::Late)]).boxed_local(),
            Answer::Writes(after, lines) => {
                let writes = async move {
                    sleep(Duration::from_millis(after)).await;
                    stream::iter(lines).map(Ok)
                };
                stream::once(writes).flatten().boxed_local()
            }
        }
    }
}

/// It puts back all that it is asked to.
struct Back;

impl TakesBack for Back {
    fn take_back<'a>(&'a self, lines: &'a [LineId]) -> LocalBoxFuture<'a, Vec<Taken>> {
        Box::pin(ready(vec![is_back(lines)]))
    }
}

fn is_back(lines: &[LineId]) -> Taken {
    Taken {
        lines: lines.to_vec(),
        what: Thing::Front,
        became: Became::Back,
    }
}

/// The Director writes that this may begin.
fn now(id: Id, step: &str) -> Line {
    Line::Now(id, Step::Do(step.into()))
}

/// That it waits until they have finished.
fn at_the_end(id: Id, step: &str) -> Line {
    Line::Ready(id, Step::Do(step.into()))
}

/// Of a sentence that asks for one thing: an answer in a moment.
fn writes(lines: impl IntoIterator<Item = Line>) -> Answer {
    Answer::Writes(100, lines.into_iter().collect())
}

/// Whatever they name may begin. What each line does is asked again when it runs.
fn allows(_: &str, _: &str) -> Early {
    Early::Yes(Way::Opens)
}

struct WithAList {
    call: Call,
    keeper: Rc<Keeper>,
    director: Rc<Script>,
}

impl Deref for WithAList {
    type Target = Call;

    fn deref(&self) -> &Call {
        &self.call
    }
}

impl WithAList {
    /// They say these, the model replies so, and the Director answers like this.
    async fn start<R: Into<Reply>>(
        said: &[&str],
        replies: impl IntoIterator<Item = R>,
        answers: impl IntoIterator<Item = Answer>,
    ) -> WithAList {
        let director = Rc::new(Script::default());
        director.answers.borrow_mut().extend(answers);
        WithAList::with(ScriptedRecognizer::new(ok(said)), replies, director).await
    }

    async fn with<R: Into<Reply>>(
        speech: Rc<ScriptedRecognizer>,
        replies: impl IntoIterator<Item = R>,
        director: Rc<Script>,
    ) -> WithAList {
        let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), Rc::new(NoNotes), allows);
        let meanwhile = Meanwhile {
            list: Listed {
                keeper: keeper.clone(),
                back: Rc::new(Back),
                sentences: Rc::default(),
            },
            director: Box::new(Scripted(director.clone())),
        };
        let call = Call::made(Past::default(), Tongue::default(), speech, replies, Some(meanwhile)).await;
        WithAList { call, keeper, director }
    }

    /// They say something for so long, and are silent for so long after it, in milliseconds.
    async fn talks(&self, talks: usize, silent: usize) {
        self.hear(speech(talks)).await;
        self.hear(quiet(silent)).await;
    }

    /// Each line since somebody asked last.
    fn ran(&self) -> Vec<String> {
        self.world.desk.lines.take()
    }

    /// The words that they were told since then.
    fn told(&self) -> Vec<String> {
        let told = |news| match news {
            News::Says(words) => Some(words),
            _ => None,
        };
        self.news().into_iter().filter_map(told).collect()
    }

    /// What came out of all that they said: nothing is left of it, and the light is off.
    fn is_through(&self) -> bool {
        !self.keeper.is_open() && !self.live.is_at_work() && !self.world.desk.is_acting()
    }

    fn states(&self) -> Vec<String> {
        let entries = self.keeper.shown();
        entries.iter().map(|it| format!("{}: {:?}", it.id, it.how)).collect()
    }
}

/// So many lines run, and the one after them waits until they have finished.
fn sends_after(desk: &FakeDesk, lines: usize) {
    let sends = How::Denied("only_after_the_end: sends".into());
    let ends = repeat_n(How::Ran, lines).chain([sends]).map(Ok);
    desk.ends.borrow_mut().extend(ends);
}

/// The first letter of this reply comes after so many milliseconds.
fn after(ms: u64, reply: &str) -> Reply {
    Reply {
        before_first: Duration::from_millis(ms),
        ..Reply::from(reply)
    }
}

/// All that can happen has. Nothing that waits for ever takes longer than this.
const A_WHILE: usize = 20_000;

async fn plays(play: impl Future<Output = ()>) {
    let all = LocalSet::new();
    let play = tokio::time::timeout(Duration::from_mins(60), all.run_until(play));
    play.await.expect("nothing hangs");
}
