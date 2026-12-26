//! The invented orders hold together: each of their lines can be read, and the right
//! answers make of the real list what the keys of the order say.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use dardo_director::testing::{Order, Played, orders};
use dardo_director::{Director, Now, read};
use dardo_gate::early::{Early, Way};
use dardo_list::{Entry, Helpers, Id, Line, List, State, Step, What, Which, testing};
use futures_util::StreamExt;
use tokio::time::Instant;

/// Each with the id of its order, and all of them at once.
#[track_caller]
fn nothing_is(wrong: Vec<(String, String)>) {
    let all: Vec<String> = wrong.iter().map(|(id, why)| format!("{id}: {why}")).collect();
    assert!(all.is_empty(), "{} are wrong:\n{}", all.len(), all.join("\n"));
}

#[test]
fn no_file_is_left_out() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/orders");
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let files = files.filter(|path| path.extension().is_some_and(|kind| kind == "jsonl"));
    let written = files.map(|path| fs::read_to_string(path).unwrap());
    let there: usize = written
        .map(|orders| orders.lines().filter(|line| !line.trim().is_empty()).count())
        .sum();
    assert_eq!(orders().len(), there);
}

#[test]
fn each_order_is_there_once_and_has_an_answer_to_each_sentence() {
    let (mut ids, mut wrong) = (BTreeSet::new(), vec![]);
    for order in orders() {
        if !ids.insert(order.id.clone()) {
            wrong.push((order.id.clone(), "is there twice".to_owned()));
        }
        let (say, lines) = (order.say.len(), order.lines.len());
        if say != lines || order.lines.iter().any(Vec::is_empty) {
            wrong.push((
                order.id,
                format!("{say} sentences, {lines} answers, and none may be empty"),
            ));
        }
    }
    nothing_is(wrong);
}

#[test]
fn each_line_can_be_read_and_nothing_is_sent_at_once() {
    let mut wrong = vec![];
    for order in orders() {
        for line in order.lines.iter().flatten().chain(&order.finished) {
            match read(line).as_slice() {
                [] => wrong.push((order.id.clone(), format!("nobody can read {line}"))),
                [Line::Now(_, Step::Send(_))] => wrong.push((order.id.clone(), format!("{line} does not wait"))),
                _ => {}
            }
        }
    }
    nothing_is(wrong);
}

#[tokio::test(start_paused = true)]
async fn the_right_answers_make_the_list_that_the_order_wants() {
    all_played(1).await;
}

#[tokio::test(start_paused = true)]
async fn they_do_with_two_sentences_in_one_question() {
    all_played(2).await;
}

#[tokio::test(start_paused = true)]
async fn they_do_with_three_sentences_in_one_question() {
    all_played(3).await;
}

/// `at_once`: so many sentences are in each question.
async fn all_played(at_once: usize) {
    let mut wrong = vec![];
    for order in orders() {
        let whys = played(&order, at_once).await;
        wrong.extend(whys.into_iter().map(|why| (order.id.clone(), why)));
    }
    nothing_is(wrong);
}

/// They say it sentence by sentence, and those of a question have their answer before
/// the next one. What is wrong with the list then.
async fn played(order: &Order, at_once: usize) -> Vec<String> {
    let (mut list, mut director) = (List::new(Helpers::default()), Played::new(order));
    let (mut wrong, mut is_mended) = (vec![], false);
    for sentences in order.sentences(1, Instant::now()).chunks(at_once) {
        for sentence in sentences {
            list.hears(sentence.clone());
            list.stands(sentence.number - 1);
        }
        if let [only] = list.heard() {
            // Of one alone nobody tells the Director, unless it is over.
            let number = only.number;
            list.stands(number);
        }
        let refused = asks(&mut list, &mut director, order).await;
        wrong.extend(refused.into_iter().flatten().filter(|_| !is_mended));
        // What was added as they said it the list puts right by itself, so the line
        // that does the same finds nothing of the old sentence. One that nobody has
        // told the Director stands in no line.
        let is_told = |old: &u64| *old < sentences[0].number;
        is_mended = sentences.iter().flat_map(|it| &it.replaces).any(is_told);
    }
    list.finishes();
    while let Some(refused) = asks(&mut list, &mut director, order).await {
        wrong.extend(refused.into_iter().filter(|_| !is_mended));
        is_mended = false;
    }

    let is_there = |entry: &&Entry| !matches!(entry.state, State::Dropped | State::Undoing | State::Undone(_));
    let there = list
        .entries()
        .iter()
        .filter(is_there)
        .map(|entry| (entry.id, &entry.what));
    let there: BTreeMap<_, _> = there.collect();
    for (id, key) in &order.keys {
        let lacks = there.get(id).map(|what| {
            let (to, words) = says(what);
            key.lacks(to, &words)
        });
        let lacks = lacks.unwrap_or_else(|| vec!["is not there at the end".into()]);
        wrong.extend(lacks.into_iter().map(|why| format!("{id} {why}")));
    }
    for (id, what) in there {
        if !order.keys.contains_key(&id) && !matches!(what, What::Send(_)) {
            wrong.push(format!("{id} is there at the end and has no key"));
        }
    }
    wrong
}

/// One question, if there is any, and the right answer to it. The lines of the answer
/// before it that were not taken.
async fn asks(list: &mut List, director: &mut Played, order: &Order) -> Option<Vec<String>> {
    let asked = testing::asks(list)?;
    let now = Now {
        front: &order.front,
        entries: list.entries(),
        sentences: list.heard(),
        refused: &asked.refused,
        finished: asked.finished,
    };
    let lines: Vec<_> = director.hears(now).collect().await;
    let ids = |list: &List| -> BTreeSet<Id> { list.entries().iter().map(|entry| entry.id).collect() };
    let told = ids(list);
    for line in lines {
        let line = line.expect("this one is never lost");
        let is_all = line == Line::UndoAll;
        list.tells(line, |_, _| Early::Yes(Way::Opens));
        if is_all {
            // The list takes back only what it had told of. What came before this line in
            // the same answer is not wanted either.
            for id in ids(list).difference(&told) {
                list.takes_back(Which::This(*id));
            }
        }
    }
    list.answered();
    Some(asked.refused)
}

/// Where it goes, if it is a text, and all of its words.
fn says(what: &What) -> (&str, String) {
    match what {
        What::Text { to, text } => (to.as_str(), text.whole()),
        What::Whole(words) | What::Do(words) | What::Answer(words) => ("", words.clone()),
        What::Find(quest) => ("", quest.asks.clone()),
        What::Send(_) => ("", String::new()),
    }
}
