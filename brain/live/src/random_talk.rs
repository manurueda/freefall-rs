//! Random conversations, against the whole of Live. However the user pauses,
//! goes on and stops, and the internet goes and comes back: what they say is
//! done once, and after a stop not at all. With a list it is also done in the
//! order in which they said it, whatever becomes of the Director.

use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::rc::Rc;
use std::time::Duration;

use dardo_director::{Director, Lost, Now};
use dardo_gate::early::{Early, Way};
use dardo_kernel::noted::NoNotes;
use dardo_kernel::online::Online;
use dardo_kernel::phrases::Phrases;
use dardo_kernel::speech::Samples;
use dardo_kernel::{Conversation, Frame, Job, ModelError, Recognizer, SpeechError, StreamTiming};
use dardo_lines::LineId;
use dardo_list::{Helpers, Keeper, Line, NoScouts, Step};
use dardo_undo::{Taken, TakesBack};
use futures_util::StreamExt;
use futures_util::future::{LocalBoxFuture, ready};
use futures_util::stream::{LocalBoxStream, iter, pending};
use tokio::task::LocalSet;
use tokio::time::{Instant, sleep, timeout};

use crate::desk::Ordered;
use crate::testing::{World, quiet};
use crate::{Listed, Live, Meanwhile, Parts, Past};

const CONVERSATIONS: u64 = 12;
/// With a list there is more that can happen at the same moment.
const WITH_A_LIST: u64 = 48;
const SENTENCES: usize = 10;

/// It falls the same way each time.
#[derive(Clone)]
struct Dice(Rc<Cell<u64>>);

impl Dice {
    fn roll(&self, below: u64) -> u64 {
        let last = self.0.get();
        let next = last
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0.set(next);
        (next >> 33) % below
    }

    async fn wait(&self, up_to_ms: u64) {
        sleep(Duration::from_millis(self.roll(up_to_ms))).await;
    }
}

/// The words of a sentence are its number, and the sound is as loud as that.
const LOUD: i16 = 4000;

fn sentence(n: usize, ms: usize) -> Vec<i16> {
    vec![LOUD + n as i16; 24 * ms]
}

/// `between`: what the speech model writes between two sentences.
struct Hears {
    dice: Dice,
    between: &'static str,
}

impl Recognizer for Hears {
    fn name(&self) -> &str {
        "loudness"
    }

    fn transcribe(&self, samples: Samples, _rate: u32) -> LocalBoxFuture<'_, Result<String, SpeechError>> {
        let mut said: Vec<i16> = samples.iter().map(|it| it - LOUD).filter(|n| *n >= 0).collect();
        said.dedup();
        let words: Vec<String> = said.iter().map(i16::to_string).collect();
        Box::pin(async move {
            self.dice.wait(600).await;
            Ok(words.join(self.between))
        })
    }
}

/// The sentences in it.
fn numbers(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_numeric()).filter(|word| !word.is_empty())
}

/// What happened in a conversation, for whoever has to find out why it went wrong.
#[derive(Clone)]
struct Trace {
    began: Instant,
    all: Rc<RefCell<Vec<String>>>,
}

impl Trace {
    fn has(&self, what: impl Display) {
        let at = self.began.elapsed().as_millis();
        self.all.borrow_mut().push(format!("{at}: {what}"));
    }

    /// The newest first, some on each line.
    fn told(&self) -> String {
        let all = self.all.borrow();
        let last: Vec<&str> = all.iter().rev().map(String::as_str).collect();
        let lines: Vec<String> = last.chunks(7).map(|some| some.join(" < ")).collect();
        lines.join("\n")
    }
}

/// It does what it was told, and nothing that is done or may be.
struct Able(Dice, Trace);

impl Able {
    /// What is left to do after all that it was told. A note says when it is only a part of what they said.
    fn todo(text: &str) -> Vec<&str> {
        let (mut todo, mut last, mut part) = (vec![], vec![], None);
        let mut done: Vec<&str> = vec![];
        for line in text.lines() {
            if let Some(said) = line.strip_prefix("[the user said] ") {
                last = numbers(said).collect();
                todo.extend(last.iter().copied());
                part = None;
            } else if line.contains("Everything was stopped") {
                todo.clear();
            } else if line.contains("That is done") || line.contains("That was broken off") {
                todo.retain(|word| !last.contains(word));
            } else if line.ends_with("(ok)") || line.contains("(broken off") {
                todo.retain(|word| !line.starts_with(&command(word)));
                done.extend(numbers(line));
            } else if line.contains("All that they said is yours now") {
                part = None;
            } else if line.starts_with("[Dardo note] They ") && line.contains('"') {
                // Every second piece between two quotes stands in them. It may not have heard that in their own words.
                let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).flat_map(numbers).collect();
                let is_new = |word: &&str| !todo.contains(word) && !done.contains(word);
                let new: Vec<&str> = quoted.iter().copied().filter(is_new).collect();
                todo.extend(new);
                part = Some(quoted);
            }
        }
        if let Some(part) = part {
            todo.retain(|word| part.contains(word));
        }
        todo
    }
}

impl Conversation for Able {
    fn name(&self) -> &str {
        "able"
    }

    fn ready(&mut self) -> LocalBoxFuture<'_, Result<bool, ModelError>> {
        Box::pin(ready(Ok(true)))
    }

    fn ask<'a>(
        &'a mut self,
        text: &'a str,
        _images: &'a [Rc<Frame>],
        _timing: &'a StreamTiming,
    ) -> LocalBoxStream<'a, Result<String, ModelError>> {
        let todo = Able::todo(text);
        let said = text.lines().filter_map(|line| line.strip_prefix("[the user said] "));
        let heard: Vec<&str> = said.collect();
        self.1.has(format!("does {} of {}", todo.join(" "), heard.join("/")));
        let commands: Vec<String> = todo.into_iter().map(command).collect();
        let lines = commands.into_iter().chain(["DONE".to_owned()]).enumerate();
        let write = async |(n, line)| {
            self.0.wait(if n == 0 { 1500 } else { 200 }).await;
            Ok(format!("{line}\n"))
        };
        iter(lines).then(write).boxed_local()
    }
}

fn command(word: &str) -> String {
    format!("type \"{word}\"")
}

/// It writes one step for each sentence of which nothing is on the list. Now and then it waits for more, fails, or is never
/// heard of again.
struct Directs {
    dice: Dice,
    trace: Trace,
}

impl Director for Directs {
    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>> {
        let fate = self.dice.roll(12);
        let is_there = |number: &u64| now.entries.iter().any(|entry| entry.from.contains(number));
        let new = now.sentences.iter().filter(|it| !is_there(&it.number));
        let step = |words: &str| Step::Do(words.trim_end_matches('.').to_owned());
        let mut lines: Vec<Line> = new
            .map(|it| Line::Now(1_000 + it.number as u32, step(&it.words)))
            .collect();
        let asked: Vec<&str> = now.sentences.iter().map(|it| it.words.as_str()).collect();
        self.trace.has(format!("Director {fate}: {}", asked.join("/")));
        if fate == 0 {
            return pending().boxed_local();
        }
        if fate == 1 {
            return iter([Err(Lost::Late)]).boxed_local();
        }
        if fate < 4 && !now.finished {
            lines = vec![Line::Wait];
        }
        let write = async |line| {
            self.dice.wait(900).await;
            Ok(line)
        };
        iter(lines).then(write).boxed_local()
    }
}

/// Nobody takes anything back here.
struct Nothing;

impl TakesBack for Nothing {
    fn take_back<'a>(&'a self, _: &'a [LineId]) -> LocalBoxFuture<'a, Vec<Taken>> {
        Box::pin(ready(vec![]))
    }
}

fn a_list(dice: &Dice, trace: &Trace) -> Meanwhile {
    let allows = |_: &str, _: &str| Early::Yes(Way::Opens);
    Meanwhile {
        list: Listed {
            keeper: Keeper::new(Helpers::default(), Rc::new(NoScouts), Rc::new(NoNotes), allows),
            back: Rc::new(Nothing),
            sentences: Rc::default(),
        },
        director: Box::new(Directs {
            dice: dice.clone(),
            trace: trace.clone(),
        }),
    }
}

/// It is never there or gone for long.
async fn comes_and_goes(online: Online, dice: Dice, trace: Trace) {
    loop {
        dice.wait(5000).await;
        online.set(!online.is());
        trace.has(format!("online: {}", online.is()));
    }
}

async fn converse(seed: u64, has_a_list: bool) {
    let (dice, world) = (Dice(Rc::new(Cell::new(seed))), World::new());
    let (needs_no_model, stops, loses_internet) = (seed % 2 == 1, seed % 4 > 1, seed % 8 > 3);
    world.desk.takes.set(Duration::from_millis(dice.roll(30)));
    world.desk.is_ultra_fast.set(dice.roll(2) == 0);
    if needs_no_model {
        world.desk.is_harmless.set(true);
        let mut orders = world.desk.orders.borrow_mut();
        orders.resize(2 * SENTENCES, Ordered::Done("it".into()));
    }
    let trace = Trace {
        began: Instant::now(),
        all: Rc::default(),
    };
    let meanwhile = has_a_list.then(|| a_list(&dice, &trace));
    let list = meanwhile.as_ref().map(|it| it.list.keeper.clone());
    let parts = Parts {
        model: Box::new(Able(dice.clone(), trace.clone())),
        online: world.online.clone(),
        speech: Rc::new(Hears {
            dice: dice.clone(),
            between: if has_a_list { ". " } else { " " },
        }),
        phrases: Phrases::default(),
        silence: Duration::from_millis(500),
        finder: world.finder(),
        past: Past::default(),
        meanwhile,
    };
    let live = Live::start(parts).await.unwrap();
    let outages = loses_internet.then(|| {
        let goes = comes_and_goes(world.online.clone(), dice.clone(), trace.clone());
        Job::spawn(goes)
    });
    let hear = async |sound: Vec<i16>| {
        for chunk in sound.chunks(480) {
            live.hear(chunk.into());
            sleep(Duration::from_millis(20)).await;
        }
    };
    let each = |all: &[String]| -> Vec<usize> { all.iter().flat_map(|it| numbers(it)).flat_map(str::parse).collect() };
    let done = || {
        let mut done = each(&world.desk.lines.borrow());
        done.extend(each(&world.desk.ordered.borrow()));
        done.sort();
        done
    };
    // Each entry with its words, and how far it is in a few letters.
    let on_the_list = || {
        let shown = list.as_ref().map(|list| list.shown()).unwrap_or_default();
        let each = shown.iter().map(|it| {
            let how = format!("{:?}", it.how);
            format!("{} {how:.6}", it.words)
        });
        each.collect::<Vec<_>>().join(", ")
    };
    let (mut wanted, mut is_stopped) = (vec![], false);
    for n in 0..SENTENCES {
        if !is_stopped {
            wanted.push(n);
        }
        trace.has(format!("{n} [{}]", on_the_list()));
        hear(sentence(n, 220)).await;
        let before = done();
        hear(sentence(n, dice.roll(800) as usize)).await;
        trace.has(format!("silence [{}]", on_the_list()));
        if !has_a_list {
            assert_eq!(done(), before, "conversation {seed}: something began over sentence {n}");
        }
        // They go on with it after 420 ms at most, or begin another one after
        // 560: the silence that ends it is 500 ms long, more or less.
        let (from, more) = [(60, 160), (200, 220), (560, 400), (900, 2000)][dice.roll(4) as usize];
        let rest = from + dice.roll(more) as usize;
        let until = dice.roll(rest as u64) as usize;
        hear(quiet(until)).await;
        if stops && dice.roll(3) == 0 {
            live.stop();
            trace.has("Esc");
            wanted = done();
            // The rest of it is for nobody, unless it was done already.
            is_stopped = !wanted.contains(&n);
        }
        hear(quiet(rest - until)).await;
        is_stopped &= rest < 500;
    }
    hear(quiet(600)).await;
    drop(outages);
    world.online.set(true);
    sleep(Duration::from_secs(if has_a_list { 60 } else { 20 })).await;
    assert_eq!(done(), wanted, "conversation {seed}: {}", trace.told());
    if let Some(list) = &list {
        let lines = each(&world.desk.lines.borrow());
        assert!(lines.is_sorted(), "conversation {seed}: {lines:?}, {}", trace.told());
        assert!(
            !list.is_open(),
            "conversation {seed}: {:?}, {}",
            list.shown(),
            trace.told()
        );
    }
}

#[tokio::test(start_paused = true)]
async fn what_the_user_says_is_done_once() {
    for seed in 0..CONVERSATIONS {
        LocalSet::new().run_until(converse(seed, false)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn with_a_list_it_is_done_once_and_in_its_order() {
    for seed in 0..WITH_A_LIST {
        let talk = LocalSet::new();
        let talk = timeout(Duration::from_mins(60), talk.run_until(converse(seed, true)));
        talk.await.unwrap_or_else(|_| panic!("conversation {seed} hangs"));
    }
}
