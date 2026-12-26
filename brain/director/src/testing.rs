//! Invented orders, as people say them, and a Director that knows the right answer to
//! each: for the tests of whoever works from its lines.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use async_stream::stream;
use dardo_kernel::Sentence;
use dardo_list::{Id, Line, Part, Step};
use dardo_text::sentences::needs_no_space;
use dardo_text::text::squash;
use dardo_text::unicode::{lower_without_marks, nfkc};
use futures_util::stream::{LocalBoxStream, empty};
use serde::Deserialize;
use tokio::time::{Instant, sleep};

use crate::{Director, Front, Lost, Now, read};

/// Each file in `orders`.
const FILES: [&str; 17] = [
    include_str!("../orders/ar.jsonl"),
    include_str!("../orders/de.jsonl"),
    include_str!("../orders/el.jsonl"),
    include_str!("../orders/en-b.jsonl"),
    include_str!("../orders/en.jsonl"),
    include_str!("../orders/es-b.jsonl"),
    include_str!("../orders/es-mix.jsonl"),
    include_str!("../orders/es.jsonl"),
    include_str!("../orders/fr.jsonl"),
    include_str!("../orders/it.jsonl"),
    include_str!("../orders/ja.jsonl"),
    include_str!("../orders/ko.jsonl"),
    include_str!("../orders/nl.jsonl"),
    include_str!("../orders/pl.jsonl"),
    include_str!("../orders/pt.jsonl"),
    include_str!("../orders/vi.jsonl"),
    include_str!("../orders/zh.jsonl"),
];
/// As people were heard to speak.
const WORDS_A_SECOND: f64 = 2.9;
/// The same where nothing stands between two words.
const SIGNS_A_SECOND: f64 = 5.0;
/// When an order does not say how long one is.
const PAUSE: Duration = Duration::from_millis(700);
/// So long the real one takes, in the middle.
const FIRST_LINE: Duration = Duration::from_millis(800);
const NEXT_LINE: Duration = Duration::from_millis(50);

/// What somebody says, and the right answer to each sentence. Sentences and entries
/// count from 1.
#[derive(Debug, Clone)]
pub struct Order {
    pub id: String,
    pub lang: String,
    pub kind: String,
    /// They mix two languages.
    pub mix: bool,
    pub front: Front,
    pub say: Vec<String>,
    pub lines: Vec<Vec<String>>,
    /// The right answer once they have finished.
    pub finished: Vec<String>,
    /// For each entry that is there at the end, but for what sends a text.
    pub keys: BTreeMap<Id, Key>,
    /// The quiet after each sentence but the last.
    pub pauses: Vec<Duration>,
    pub breaks: Vec<Break>,
    /// Each of these is the rest of the sentence before it.
    pub goes_on: Vec<usize>,
    /// The first stands in place of the second, whose words were heard wrong.
    pub instead: BTreeMap<usize, usize>,
}

/// What an entry says at the end, whoever words it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Key {
    /// Where a text goes.
    pub to: Vec<String>,
    /// All of these are in it. "a|b": either will do.
    pub has: Vec<String>,
    /// And none of these.
    pub not: Vec<String>,
}

/// Quiet in the middle of a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Break {
    pub sentence: usize,
    /// So many letters of it come before.
    pub after: usize,
    pub lasts: Duration,
}

/// All of them, in the order of the files.
pub fn orders() -> Vec<Order> {
    FILES.iter().flat_map(|jsonl| parse(jsonl)).collect()
}

/// For whoever has files of their own. What else stands in a line is passed over.
pub fn parse(jsonl: &str) -> Vec<Order> {
    let mut orders = vec![];
    for (number, line) in (1..).zip(jsonl.lines()) {
        if !line.trim().is_empty() {
            let written: Written = serde_json::from_str(line).unwrap_or_else(|why| panic!("line {number}: {why}"));
            orders.push(written.into());
        }
    }
    orders
}

/// An order as a file says it.
#[derive(Deserialize)]
struct Written {
    id: String,
    lang: String,
    kind: String,
    front: String,
    #[serde(default)]
    writes: bool,
    #[serde(default)]
    mix: bool,
    say: Vec<String>,
    lines: Vec<Vec<String>>,
    #[serde(default = "nothing_follows")]
    finished: Vec<String>,
    #[serde(default)]
    keys: BTreeMap<Id, Key>,
    #[serde(default)]
    pauses: Vec<u64>,
    /// After so many letters, and for so many milliseconds.
    #[serde(default)]
    breaks: BTreeMap<usize, Vec<(usize, u64)>>,
    #[serde(default)]
    goes_on: Vec<usize>,
    #[serde(default)]
    instead: BTreeMap<usize, usize>,
}

fn nothing_follows() -> Vec<String> {
    vec!["DONE".into()]
}

impl From<Written> for Order {
    fn from(written: Written) -> Order {
        let breaks = written.breaks.into_iter().flat_map(|(sentence, its)| {
            its.into_iter().map(move |(after, lasts)| Break {
                sentence,
                after,
                lasts: Duration::from_millis(lasts),
            })
        });
        Order {
            id: written.id,
            lang: written.lang,
            kind: written.kind,
            mix: written.mix,
            front: Front {
                app: written.front,
                writes: written.writes,
            },
            say: written.say,
            lines: written.lines,
            finished: written.finished,
            keys: written.keys,
            pauses: written.pauses.into_iter().map(Duration::from_millis).collect(),
            breaks: breaks.collect(),
            goes_on: written.goes_on,
            instead: written.instead,
        }
    }
}

impl Order {
    /// As the ears tell them, one after the other from `start` on. `first`: the number
    /// of the first one.
    pub fn sentences(&self, first: u64, start: Instant) -> Vec<Sentence> {
        let number = |at: usize| first + at as u64 - 1;
        let (mut all, mut began, mut before) = (vec![], start, "");
        for (at, words) in (1..).zip(&self.say) {
            let breaks = self.breaks.iter().filter(|it| it.sentence == at);
            let ended = began + takes(words) + breaks.map(|it| it.lasts).sum::<Duration>();
            let is_wide = before.ends_with(needs_no_space) && words.starts_with(needs_no_space);
            let between = if is_wide { "" } else { " " };
            all.push(Sentence {
                number: number(at),
                words: words.clone(),
                goes_on: self.goes_on.contains(&at).then(|| between.to_owned()),
                replaces: self.instead.get(&at).map(|old| number(*old)).into_iter().collect(),
                began,
                ended,
                may_change: true,
            });
            began = ended + self.pauses.get(at - 1).copied().unwrap_or(PAUSE);
            before = words;
        }
        all
    }
}

fn takes(words: &str) -> Duration {
    Duration::from_secs_f64(match words.chars().any(needs_no_space) {
        true => words.chars().count() as f64 / SIGNS_A_SECOND,
        false => words.split_whitespace().count() as f64 / WORDS_A_SECOND,
    })
}

impl Key {
    /// All that is not so of an entry with these `words`. `to`: where it goes, for a
    /// text.
    pub fn lacks(&self, to: &str, words: &str) -> Vec<String> {
        let (to, words) = (folded(to), folded(words));
        let is_in = |stem: &str, text: &str| stem.split('|').any(|one| text.contains(&folded(one)));
        let has = self.has.iter().filter(|stem| !is_in(stem, &words));
        let not = self.not.iter().filter(|stem| is_in(stem, &words));
        let goes = self.to.iter().filter(|stem| !is_in(stem, &to));
        let has = has.map(|stem| format!("lacks {stem:?}"));
        let not = not.map(|stem| format!("still has {stem:?}"));
        let goes = goes.map(|stem| format!("is not to {stem:?}"));
        has.chain(not).chain(goes).collect()
    }
}

/// For a comparison: small letters without accents, with one blank between two words.
fn folded(words: &str) -> String {
    let plain = squash(&lower_without_marks(&nfkc(words)));
    plain.chars().flat_map(letters).collect()
}

/// A Korean sign is two or three letters, and a word mostly changes in the last one:
/// what they "보낸" begins with "보내".
fn letters(sign: char) -> impl Iterator<Item = char> {
    let code = u32::from(sign);
    let parts = match code.checked_sub(0xAC00).filter(|at| *at < 11_172) {
        Some(at) => {
            let last = (at % 28 > 0).then_some(0x11A7 + at % 28);
            [Some(0x1100 + at / 588), Some(0x1161 + at % 588 / 28), last]
        }
        None => [Some(code), None, None],
    };
    parts.into_iter().flatten().filter_map(char::from_u32)
}

/// All that one line of an answer stands for: that comes at once.
type Meant = Vec<Line>;

/// A Director that says the right lines of an order, each time a moment after it was
/// asked.
pub struct Played {
    lines: Vec<Vec<Meant>>,
    finished: Vec<Meant>,
    first: Duration,
    between: Duration,
    loses: BTreeMap<usize, Lost>,
    /// So many of its sentences have their answer.
    answered: usize,
    /// So many sentences of the session came before its first one. `None`: it was not
    /// asked yet.
    before: Option<u64>,
    /// These it never heard: another one was there in their place when it was asked.
    instead: BTreeMap<u64, u64>,
    /// The numbers that its entries have in this session, and the highest of all.
    ids: BTreeMap<Id, Id>,
    highest: Id,
    asked: Rc<RefCell<Vec<Vec<u64>>>>,
}

impl Played {
    pub fn new(order: &Order) -> Played {
        let read = |line: &String| {
            let meant = read(line);
            assert!(!meant.is_empty(), "{}: nobody can read {line}", order.id);
            meant
        };
        Played {
            lines: order
                .lines
                .iter()
                .map(|lines| lines.iter().map(read).collect())
                .collect(),
            finished: order.finished.iter().map(read).collect(),
            first: FIRST_LINE,
            between: NEXT_LINE,
            loses: BTreeMap::new(),
            answered: 0,
            before: None,
            instead: BTreeMap::new(),
            ids: BTreeMap::new(),
            highest: 0,
            asked: Rc::default(),
        }
    }

    /// `first`: until its first line. `between`: from each line to the next.
    pub fn takes(self, first: Duration, between: Duration) -> Played {
        Played { first, between, ..self }
    }

    /// When it is asked about that sentence, it says nothing but this, once.
    pub fn loses(mut self, sentence: usize, how: Lost) -> Played {
        self.loses.insert(sentence, how);
        self
    }

    /// The numbers of the sentences that were new in each question.
    pub fn asked(&self) -> Rc<RefCell<Vec<Vec<u64>>>> {
        self.asked.clone()
    }

    /// `None`: nothing is new, so there is no question.
    fn answers(&mut self, now: &Now) -> Option<Vec<Result<Meant, Lost>>> {
        let numbers = now.sentences.iter().map(|sentence| sentence.number);
        if self.before.is_none() {
            // The first one may have been heard wrong, and is gone by now.
            let replaced = now.sentences.iter().flat_map(|sentence| &sentence.replaces);
            let first = numbers.clone().chain(replaced.copied()).min();
            self.before = first.map(|first| first - 1);
        }
        let before = self.before.unwrap_or_default();
        let heard = before + self.answered as u64;
        let new: Vec<u64> = numbers.filter(|number| *number > heard).collect();
        if new.is_empty() && now.refused.is_empty() && !now.finished {
            return None;
        }
        let last = new.iter().max().map_or(self.answered, |last| (last - before) as usize);
        let are_several = new.len() > 1;
        self.asked.borrow_mut().push(new);
        if let Some(how) = (self.answered + 1..=last).find_map(|at| self.loses.remove(&at)) {
            return Some(vec![Err(how)]);
        }
        for sentence in now.sentences {
            let never_heard = sentence.replaces.iter().filter(|old| **old > heard);
            self.instead.extend(never_heard.map(|old| (*old, sentence.number)));
        }

        let says = |at: usize, line: &Meant| match &line[..] {
            [Line::Add(id, Part::Words(words))] if are_several => words_from(at as u64, *id, words),
            _ => line.clone(),
        };
        let mut lines: Vec<Meant> = vec![];
        for (at, its) in (1..=last).zip(&self.lines).skip(self.answered) {
            lines.extend(its.iter().map(|line| says(at, line)));
        }
        self.answered = last;
        // It hears them all at once, so it waits only for what comes after the last one.
        let waits = lines.last().is_some_and(|line| *line == [Line::Wait]);
        lines.retain(|line| !matches!(line[..], [Line::Wait | Line::Done]));
        if now.finished && self.answered >= self.lines.len() {
            // They asked it to wait: that stays so, and beside other lines, too.
            let rest = self.finished.iter().filter(|line| **line != [Line::Done]);
            lines.extend(rest.map(|line| says(last, line)));
            self.finished.retain(|line| *line == [Line::Wait]);
        } else if waits {
            lines.push(vec![Line::Wait]);
        }
        if lines.is_empty() {
            lines.push(vec![Line::Done]);
        }
        let taken = now.entries.iter().map(|entry| entry.id).max();
        self.highest = self.highest.max(taken.unwrap_or(0));
        let mut here = |line: Meant| -> Meant { line.into_iter().map(|one| self.here(one, before)).collect() };
        Some(lines.into_iter().map(|line| Ok(here(line))).collect())
    }

    /// The same line with the numbers of this session.
    fn here(&mut self, line: Line, before: u64) -> Line {
        match line {
            Line::Now(id, step) => Line::Now(self.id(id), self.step(step)),
            Line::Ready(id, step) => Line::Ready(self.id(id), self.step(step)),
            Line::Change(id, step) => Line::Change(self.id(id), self.step(step)),
            Line::Find(id, quest) => Line::Find(self.id(id), quest),
            Line::Text(id, to) => Line::Text(self.id(id), to),
            Line::Add(id, Part::Said(number)) => Line::Add(self.id(id), Part::Said(self.sentence(before + number))),
            Line::Add(id, words) => Line::Add(self.id(id), words),
            Line::Mend(id, number, words) => Line::Mend(self.id(id), self.sentence(before + number), words),
            Line::Undo(id) => Line::Undo(self.id(id)),
            Line::UndoAll | Line::Wait | Line::Done => line,
        }
    }

    fn step(&mut self, step: Step) -> Step {
        match step {
            Step::Send(text) => Step::Send(self.id(text)),
            step => step,
        }
    }

    /// For a sentence that it never heard, the one that was there in its place.
    fn sentence(&self, number: u64) -> u64 {
        self.instead.get(&number).copied().unwrap_or(number)
    }

    /// A new entry gets the next number that is free, as from the real one.
    fn id(&mut self, id: Id) -> Id {
        *self.ids.entry(id).or_insert_with(|| {
            self.highest += 1;
            self.highest
        })
    }
}

/// Of several sentences a line has to say which one its words come from, as `read`
/// gives `ADD 3 s4 "words"`.
fn words_from(sentence: u64, id: Id, words: &str) -> Meant {
    let as_said = Line::Add(id, Part::Said(sentence));
    vec![as_said, Line::Mend(id, sentence, words.to_owned())]
}

impl Director for Played {
    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>> {
        let Some(answer) = self.answers(&now) else {
            return Box::pin(empty());
        };
        let (mut wait, between) = (self.first, self.between);
        Box::pin(stream! {
            for line in answer {
                sleep(wait).await;
                match line {
                    Ok(meant) => {
                        for one in meant {
                            yield Ok(one);
                        }
                    }
                    Err(how) => yield Err(how),
                }
                wait = between;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use dardo_list::{Entry, What};
    use futures_util::StreamExt;

    use super::*;

    const ORDER: &str = r#"
{"id":"en-text-900","lang":"en","kind":"text","front":"Mail","writes":true,"mix":true,
"say":["Open the timetable.","Tell Ana that","I am lake.","I am late.","Wait a moment."],
"lines":[["NOW 1 open the timetable"],["TEXT 2 to Ana","READY 3 send 2"],["ADD 2 s3"],["CHANGE 2 s3 \"I am late.\""],["WAIT"]],
"finished":["WAIT"],"keys":{"1":{"has":["timetable"]},"2":{"to":["ana"],"has":["late"],"not":["lake"]}},
"pauses":[400,90,1000,300],"breaks":{"2":[[4,300],[8,200]]},"goes_on":[3],"instead":{"4":3},"at":[1,2]}
"#;

    fn order() -> Order {
        parse(&ORDER.replace('\n', "")).remove(0)
    }

    fn short(say: &str, lines: &str) -> Order {
        let order = format!(r#"{{"id":"x","lang":"en","kind":"steps","front":"Mail","say":{say},"lines":{lines}}}"#);
        parse(&order).remove(0)
    }

    /// Each with the milliseconds after the question.
    async fn answer(played: &mut Played, now: Now<'_>) -> Vec<(u128, Result<Line, Lost>)> {
        let (asked, mut lines, mut all) = (Instant::now(), played.hears(now), vec![]);
        while let Some(line) = lines.next().await {
            all.push((asked.elapsed().as_millis(), line));
        }
        all
    }

    fn a_step(words: &str) -> Step {
        Step::Do(words.into())
    }

    fn nothing_yet(front: &Front) -> Now<'_> {
        Now {
            front,
            entries: &[],
            sentences: &[],
            refused: &[],
            finished: false,
        }
    }

    #[test]
    fn an_order_is_all_that_its_line_says() {
        let order = order();
        assert_eq!(
            (&*order.id, &*order.lang, &*order.kind, order.mix),
            ("en-text-900", "en", "text", true)
        );
        let front = Front {
            app: "Mail".into(),
            writes: true,
        };
        assert_eq!((order.front, order.say.len(), order.lines.len()), (front, 5, 5));
        assert_eq!(order.keys[&2].to, ["ana"]);
        let quiet = |after, lasts| Break {
            sentence: 2,
            after,
            lasts: Duration::from_millis(lasts),
        };
        assert_eq!(order.breaks, [quiet(4, 300), quiet(8, 200)]);

        let order = short(r#"["Hm."]"#, r#"[["WAIT"]]"#);
        assert!(!order.front.writes && !order.mix && order.pauses.is_empty() && order.breaks.is_empty());
        assert_eq!(order.finished, ["DONE"]);
    }

    #[test]
    #[should_panic(expected = "line 2: ")]
    fn a_line_that_is_none_says_which_one_it_is() {
        parse("\n{\"id\":\"x\"}");
    }

    #[test]
    fn they_say_it_as_quickly_as_people_do() {
        let start = Instant::now();
        let all = order().sentences(11, start);
        let numbers: Vec<_> = all
            .iter()
            .map(|it| (it.number, it.replaces.clone(), it.goes_on.clone()))
            .collect();
        let on = Some(" ".to_owned());
        assert_eq!(
            numbers,
            [
                (11, vec![], None),
                (12, vec![], None),
                (13, vec![], on),
                (14, vec![13], None),
                (15, vec![], None)
            ]
        );
        let three_words = Duration::from_secs_f64(3.0 / 2.9);
        assert_eq!((all[0].began, all[0].ended), (start, start + three_words));
        assert_eq!(all[1].began - all[0].ended, Duration::from_millis(400));
        assert_eq!(all[1].ended - all[1].began, three_words + Duration::from_millis(500));

        let order = short(r#"["開いて。","次は？","OK."]"#, "[]");
        let all = order.sentences(1, start);
        assert_eq!(all[0].ended - all[0].began, Duration::from_secs_f64(0.8));
        assert_eq!(all[2].began - all[1].ended, PAUSE);
        let goes_on = Order {
            goes_on: vec![2, 3],
            ..order
        };
        let between: Vec<_> = goes_on.sentences(1, start).into_iter().map(|it| it.goes_on).collect();
        assert_eq!(between, [None, Some(String::new()), Some(" ".into())]);
    }

    #[test]
    fn a_key_fits_whoever_words_it() {
        let key = Key {
            to: vec!["ana|anna".into()],
            has: vec!["botón".into(), "nine|9".into(), "보내".into()],
            not: vec!["Lake".into()],
        };
        assert_eq!(key.lacks("Anna", "The BOTON,\nat 9, 보낸"), [""; 0]);
        assert_eq!(
            key.lacks("Tom", "at the lake"),
            [
                "lacks \"botón\"",
                "lacks \"nine|9\"",
                "lacks \"보내\"",
                "still has \"Lake\"",
                "is not to \"ana|anna\""
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn it_answers_to_all_that_is_new_with_the_numbers_of_the_session() {
        let order = order();
        let sentences = order.sentences(11, Instant::now());
        let mut played = Played::new(&order);
        let asked = played.asked();
        assert_eq!(answer(&mut played, nothing_yet(&order.front)).await, []);

        let entries = [Entry::new(7, What::Whole("Play a song".into()))];
        let now = Now {
            entries: &entries,
            sentences: &sentences[..2],
            ..nothing_yet(&order.front)
        };
        assert_eq!(
            answer(&mut played, now).await,
            [
                (800, Ok(Line::Now(8, a_step("open the timetable")))),
                (850, Ok(Line::Text(9, "Ana".into()))),
                (900, Ok(Line::Ready(10, Step::Send(9)))),
            ]
        );
        assert_eq!(answer(&mut played, now).await, [], "it has said that");
        let refused = ["9: there is no 9".to_owned()];
        let now = Now {
            refused: &refused,
            ..now
        };
        assert_eq!(answer(&mut played, now).await, [(800, Ok(Line::Done))]);
        assert_eq!(*asked.borrow(), [vec![11, 12], vec![]]);
    }

    #[tokio::test(start_paused = true)]
    async fn of_several_sentences_it_says_which_one_the_words_come_from() {
        let say = r#"["Tell Ana that I am late.","She can begin without me.","The key is at the"]"#;
        let lines = r#"[["TEXT 1 to Ana","ADD 1 \"I am late.\"","READY 2 send 1"],["ADD 1 \"You can begin without me.\""],["WAIT"]]"#;
        let order = Order {
            finished: vec!["ADD 1 \"The key is at the\"".into()],
            ..short(say, lines)
        };
        let sentences = order.sentences(5, Instant::now());
        let ana = |at| (at, Ok(Line::Text(1, "Ana".into())));
        let send = |at| (at, Ok(Line::Ready(2, Step::Send(1))));
        let alone = |at, words: &str| (at, Ok(Line::Add(1, Part::Words(words.into()))));
        // Both at the same moment, as from the real one.
        let from = |at, number, words: &str| {
            let as_said = (at, Ok(Line::Add(1, Part::Said(number))));
            [as_said, (at, Ok(Line::Mend(1, number, words.into())))]
        };
        let (late, begin, key) = ("I am late.", "You can begin without me.", "The key is at the");
        for (questions, answers) in [
            (
                vec![(1, false), (2, false)],
                vec![ana(800), alone(850, late), send(900), alone(800, begin)],
            ),
            (
                vec![(2, false)],
                [
                    vec![ana(800)],
                    from(850, 5, late).into(),
                    vec![send(900)],
                    from(950, 6, begin).into(),
                ]
                .concat(),
            ),
            (
                vec![(1, false), (3, true)],
                [
                    vec![ana(800), alone(850, late), send(900)],
                    from(800, 6, begin).into(),
                    from(850, 7, key).into(),
                ]
                .concat(),
            ),
        ] {
            let (mut played, mut all) = (Played::new(&order), vec![]);
            for (until, finished) in questions {
                let now = Now {
                    sentences: &sentences[..until],
                    finished,
                    ..nothing_yet(&order.front)
                };
                all.extend(answer(&mut played, now).await);
            }
            assert_eq!(all, answers);
        }
    }

    /// What a text has of a sentence stands under the number of the one that it heard.
    #[tokio::test(start_paused = true)]
    async fn a_sentence_that_it_never_heard_has_the_number_of_the_one_in_its_place() {
        let order = order();
        let all = order.sentences(11, Instant::now());
        // As the list has them once the third was heard wrong.
        let right = [&all[..2], &all[3..4]].concat();
        for (before, number, heard) in [
            (2, 14, vec![vec![11, 12], vec![14]]),
            (3, 13, vec![vec![11, 12, 13], vec![14]]),
        ] {
            let mut played = Played::new(&order);
            let asked = played.asked();
            let mut lines = vec![];
            for sentences in [&all[..before], &right[..]] {
                let now = Now {
                    sentences,
                    ..nothing_yet(&order.front)
                };
                lines.extend(answer(&mut played, now).await.into_iter().map(|(_, line)| line));
            }
            let text = [
                Ok(Line::Add(2, Part::Said(number))),
                Ok(Line::Mend(2, number, "I am late.".into())),
            ];
            assert_eq!(lines[3..], text);
            assert_eq!(*asked.borrow(), heard);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn done_stands_only_alone_and_a_wait_is_about_the_last_sentence() {
        let front = Front::default();
        let say = r#"["Hm.","Thank you.","Open the mail.","But read me the title first."]"#;
        let lines = r#"[["WAIT"],["DONE"],["NOW 1 open the mail"],["NOW 2 read me the title","WAIT"]]"#;
        let order = short(say, lines);
        let sentences = order.sentences(1, Instant::now());
        let ask = |until: usize, finished| Now {
            sentences: &sentences[..until],
            finished,
            ..nothing_yet(&front)
        };
        let mail = || Ok(Line::Now(1, a_step("open the mail")));
        let title = || Ok(Line::Now(2, a_step("read me the title")));
        for (questions, answers) in [
            // The last word counts.
            (vec![(2, false), (3, false)], vec![Ok(Line::Done), mail()]),
            (vec![(3, false), (4, false)], vec![mail(), title(), Ok(Line::Wait)]),
            // At the end nothing is said twice, and nobody waits who was not asked to.
            (
                vec![(4, false), (4, true)],
                vec![mail(), title(), Ok(Line::Wait), Ok(Line::Done)],
            ),
            (vec![(3, false), (4, true)], vec![mail(), title()]),
            // They had not finished: more of it came.
            (vec![(1, true), (3, false)], vec![Ok(Line::Wait), mail()]),
        ] {
            let mut played = Played::new(&order).takes(Duration::ZERO, Duration::ZERO);
            let mut all = vec![];
            for (until, finished) in questions {
                all.extend(
                    answer(&mut played, ask(until, finished))
                        .await
                        .into_iter()
                        .map(|(_, line)| line),
                );
            }
            assert_eq!(all, answers);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn who_asked_it_to_wait_has_not_said_go() {
        let order = order();
        let sentences = order.sentences(1, Instant::now());
        let mut played = Played::new(&order);
        let now = Now {
            sentences: &sentences,
            finished: true,
            ..nothing_yet(&order.front)
        };
        let all = answer(&mut played, now).await;
        assert_eq!((all.len(), all.last()), (6, Some(&(1050, Ok(Line::Wait)))));
        assert_eq!(answer(&mut played, now).await, [(800, Ok(Line::Wait))]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_sentence_that_it_loses_has_no_answer_yet() {
        let order = order();
        let sentences = order.sentences(1, Instant::now());
        let mut played = Played::new(&order).loses(1, Lost::Late);
        let now = Now {
            sentences: &sentences[..1],
            ..nothing_yet(&order.front)
        };
        assert_eq!(answer(&mut played, now).await, [(800, Err(Lost::Late))]);
        let line = Ok(Line::Now(1, a_step("open the timetable")));
        assert_eq!(answer(&mut played, now).await, [(800, line)]);
    }
}
