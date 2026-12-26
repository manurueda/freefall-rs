//! Each sentence as soon as it ends, and nothing else changes by that.

mod parts;

use std::cell::RefCell;
use std::iter::from_fn;

use futures_util::future::LocalBoxFuture;

use super::*;
use crate::sentences::testing::{Listener, bare, shown};

/// Notes what the model is given.
struct Given {
    model: Rc<dyn Recognizer>,
    all: RefCell<Vec<Samples>>,
}

impl Recognizer for Given {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn transcribe(&self, samples: Samples, rate: u32) -> LocalBoxFuture<'_, Result<String, SpeechError>> {
        self.all.borrow_mut().push(samples.clone());
        self.model.transcribe(samples, rate)
    }
}

/// What is told in `talk` to whoever wants each sentence, in short, and after how
/// many milliseconds. To anybody else all the rest is told at the same moments, the
/// model is given the same, and the same is recorded.
async fn told_in(
    model: impl Fn() -> Rc<dyn Recognizer>,
    talk: impl AsyncFn(&mut Ears) -> Vec<(Heard, u32)>,
) -> Vec<(String, u32)> {
    let hear = async |by_sentence: Option<Rc<Cell<u64>>>| {
        let given = Rc::new(Given {
            model: model(),
            all: RefCell::default(),
        });
        let (mut ears, mut phrases) = hearing(given.clone(), by_sentence);
        let all = talk(&mut ears).await;
        drop(ears);
        let recorded = from_fn(|| phrases.try_recv().ok()).map(|phrase| (phrase.words, phrase.sound));
        (all, given.all.take(), recorded.collect::<Vec<_>>())
    };
    let (today, given_today, recorded_today) = hear(None).await;
    let (all, given, recorded) = hear(Some(Rc::default())).await;
    let is_new = |heard: &Heard| matches!(heard, Heard::Sentence(_) | Heard::Stands(_));
    let rest: Vec<_> = all.iter().filter(|(heard, _)| !is_new(heard)).cloned().collect();
    assert_eq!(rest, today);
    assert!(!today.iter().any(|(heard, _)| is_new(heard)), "nobody asked for them");
    assert!(given == given_today, "the model was given something else");
    assert!(recorded == recorded_today, "something else is recorded");
    says_what_was_said(&all);
    all.iter().map(|(heard, ms)| (shown(heard), *ms)).collect()
}

/// When they have finished, the sentences have the words that were heard last.
fn says_what_was_said(all: &[(Heard, u32)]) {
    let (mut listener, mut words) = (Listener::default(), "");
    for (heard, _) in all {
        listener.hears(heard);
        match heard {
            Heard::Paused(Ok(said)) if !said.is_empty() => words = said,
            Heard::Done => {
                assert_eq!(bare(&listener.text()), bare(words));
                listener.begins_anew();
                words = "";
            }
            _ => {}
        }
    }
}

/// The events of these sounds, with a model that says these texts one after the
/// other and takes so many milliseconds for each.
async fn tells(texts: &[&str], takes: u64, sounds: &[Vec<i16>], events: &[(&str, u32)]) {
    let model = || {
        let model = ScriptedRecognizer::saying(texts.iter().copied());
        model.delay.set(Duration::from_millis(takes));
        model as Rc<dyn Recognizer>
    };
    let told = told_in(model, async |ears: &mut Ears| heard(ears, sounds).await).await;
    is_told(&told, events);
}

fn is_told(told: &[(String, u32)], events: &[(&str, u32)]) {
    let told: Vec<(&str, u32)> = told.iter().map(|(heard, ms)| (heard.as_str(), *ms)).collect();
    assert_eq!(told, events);
}

fn once() -> [Vec<i16>; 2] {
    [speech(600), quiet(800)]
}

/// They pause for so long, and go on.
fn twice(pause: usize) -> [Vec<i16>; 4] {
    [speech(600), quiet(pause), speech(600), quiet(800)]
}

#[tokio::test(start_paused = true)]
async fn each_waits_for_as_much_quiet_as_its_end_needs() {
    for (words, [first, second]) in [
        (
            "Open the mail.",
            [("1?: Open the mail.", 720), ("paused: Open the mail.", 720)],
        ),
        // Whoever waits for the words does not wait for a surname.
        (
            "Write to Ana.",
            [("paused: Write to Ana.", 720), ("1?: Write to Ana.", 900)],
        ),
        ("Yes.", [("paused: Yes.", 720), ("1: Yes.", 1100)]),
        ("Open the.", [("paused: Open the.", 720), ("1: Open the.", 1100)]),
    ] {
        let events = [("talking", 160), first, second, ("done", 1100)];
        tells(&[words], 0, &once(), &events).await;
    }
}

#[tokio::test(start_paused = true)]
async fn it_goes_before_the_words_when_they_have_finished_by_then() {
    let events = [
        ("talking", 160),
        ("1: Open the mail.", 1240),
        ("2: Write to Ana.", 1240),
        ("paused: Open the mail. Write to Ana.", 1240),
        ("done", 1240),
    ];
    tells(&["Open the mail. Write to Ana."], 590, &once(), &events).await;
}

#[tokio::test(start_paused = true)]
async fn what_was_told_stands_once_something_follows_it() {
    let texts = ["Open the mail.", "Open the mail. Find the bill."];
    let events = [
        ("talking", 160),
        ("1?: Open the mail.", 720),
        ("paused: Open the mail.", 720),
        ("talking", 940),
        ("1 stands", 1560),
        ("2?: Find the bill.", 1620),
        ("paused: Open the mail. Find the bill.", 1620),
        ("done", 2000),
    ];
    tells(&texts, 0, &twice(300), &events).await;
}

#[tokio::test(start_paused = true)]
async fn what_is_over_waits_for_nothing() {
    let texts = [
        "Open the mail. Find the bill.",
        "Open the mail. Find the bill. Close it all.",
    ];
    let sounds = [speech(1200), quiet(300), speech(600), quiet(800)];
    let events = [
        ("talking", 160),
        ("1: Open the mail.", 1260),
        ("2?: Find the bill.", 1320),
        ("paused: Open the mail. Find the bill.", 1320),
        ("talking", 1540),
        ("2 stands", 2160),
        ("3?: Close it all.", 2220),
        ("paused: Open the mail. Find the bill. Close it all.", 2220),
        ("done", 2600),
    ];
    tells(&texts, 0, &sounds, &events).await;
}

#[tokio::test(start_paused = true)]
async fn what_they_add_to_a_sentence_comes_as_a_piece_of_its_own() {
    let texts = ["Open the mail.", "Open the mail and find the bill."];
    let events = [
        ("talking", 160),
        ("1?: Open the mail.", 720),
        ("paused: Open the mail.", 720),
        ("talking", 940),
        ("1 stands", 1560),
        ("2? +\" \": and find the bill.", 1620),
        ("paused: Open the mail and find the bill.", 1620),
        ("done", 2000),
    ];
    tells(&texts, 0, &twice(300), &events).await;
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_over_yet_is_told_once_it_is() {
    let events = [
        ("talking", 160),
        ("paused: Write to Ana.", 720),
        ("talking", 820),
        ("paused: Write to Ana García.", 1540),
        ("1?: Write to Ana García.", 1720),
        ("done", 1900),
    ];
    tells(&["Write to Ana.", "Write to Ana García."], 0, &twice(200), &events).await;
    let events = [
        ("talking", 160),
        ("paused: Open the.", 720),
        ("talking", 1020),
        ("1?: Open the mail.", 1740),
        ("paused: Open the mail.", 1740),
        ("done", 2100),
    ];
    tells(&["Open the.", "Open the mail."], 0, &twice(400), &events).await;
}

#[tokio::test(start_paused = true)]
async fn a_number_that_was_not_all_of_it_is_replaced() {
    let events = [
        ("talking", 160),
        ("paused: Call 5.", 720),
        ("1?: Call 5.", 900),
        ("talking", 960),
        ("paused: Call 555.", 1680),
        ("2? for [1]: Call 555.", 1860),
        ("done", 2060),
    ];
    tells(&["Call 5.", "Call 555."], 0, &twice(350), &events).await;
}

/// It can still be how something else begins, and nobody is told of it.
#[tokio::test(start_paused = true)]
async fn a_lone_word_that_waits_for_more_is_no_sentence() {
    let model = || ScriptedRecognizer::saying(["Wait.", "Wait, go back."]) as Rc<dyn Recognizer>;
    let talk = async |ears: &mut Ears| {
        ears.is_patient = true;
        heard(ears, &[speech(300), quiet(300), speech(300), quiet(800)]).await
    };
    let events = [
        ("talking", 160),
        ("1?: Wait, go back.", 1020),
        ("paused: Wait, go back.", 1020),
        ("done", 1400),
    ];
    is_told(&told_in(model, talk).await, &events);
}

#[tokio::test(start_paused = true)]
async fn a_failure_says_nothing_about_sentences() {
    let failure = Err(SpeechError::Status(500));
    for (texts, events) in [
        (
            [failure.clone(), Ok("Open the mail. Find the bill.")],
            &[
                ("talking", 160),
                ("paused: HTTP 500", 720),
                ("talking", 940),
                ("1: Open the mail.", 1560),
                ("2?: Find the bill.", 1620),
                ("paused: Open the mail. Find the bill.", 1620),
                ("done", 2000),
            ][..],
        ),
        (
            [Ok("Open the mail."), failure],
            &[
                ("talking", 160),
                ("1?: Open the mail.", 720),
                ("paused: Open the mail.", 720),
                ("talking", 940),
                ("paused: HTTP 500", 1620),
                ("done", 2000),
            ],
        ),
    ] {
        let texts = texts.map(|text| text.map(str::to_owned));
        let model = || ScriptedRecognizer::new(texts.clone()) as Rc<dyn Recognizer>;
        let talk = async |ears: &mut Ears| heard(ears, &twice(300)).await;
        is_told(&told_in(model, talk).await, events);
    }
}

/// An order without a model runs before its number could have gone on.
#[tokio::test(start_paused = true)]
async fn who_knows_that_it_was_all_gets_the_end_of_it() {
    for (words, told) in [
        ("Open tab 5.", [("paused: Open tab 5.", 720), ("1: Open tab 5.", 800)]),
        // That one was told already.
        (
            "Open the mail.",
            [("1?: Open the mail.", 720), ("paused: Open the mail.", 720)],
        ),
    ] {
        let model = || ScriptedRecognizer::saying([words, "Open the mail."]) as Rc<dyn Recognizer>;
        let talk = async |ears: &mut Ears| {
            let mut all = heard(ears, &[speech(600), quiet(200)]).await;
            all.extend(ears.finish().map(|end| (Heard::Sentence(end), 800)));
            // As whoever says so takes it.
            all.push((Heard::Done, 800));
            all.extend(heard(ears, &[quiet(300), speech(600), quiet(800)]).await);
            all
        };
        let [first, second] = told;
        let events = [
            ("talking", 160),
            first,
            second,
            ("done", 800),
            ("talking", 460),
            ("2?: Open the mail.", 1020),
            ("paused: Open the mail.", 1020),
            ("done", 1400),
        ];
        is_told(&told_in(model, talk).await, &events);
    }
}

#[tokio::test(start_paused = true)]
async fn what_is_for_nobody_is_no_sentence() {
    let model = || ScriptedRecognizer::saying(["Write to Ana.", "Write to Ana."]) as Rc<dyn Recognizer>;
    let talk = async |ears: &mut Ears| {
        let mut all = heard(ears, &[speech(600), quiet(200)]).await;
        ears.forget();
        all.extend(heard(ears, &[quiet(600), speech(600), quiet(800)]).await);
        all
    };
    let events = [
        ("talking", 160),
        ("paused: Write to Ana.", 720),
        ("talking", 760),
        ("paused: Write to Ana.", 1320),
        ("1?: Write to Ana.", 1500),
        ("done", 1700),
    ];
    is_told(&told_in(model, talk).await, &events);
}

#[tokio::test(start_paused = true)]
async fn each_has_its_number_in_the_session_and_its_first_and_last_sound() {
    let (start, count) = (Instant::now(), Rc::new(Cell::new(7)));
    let model = ScriptedRecognizer::saying(["Open the mail.", "Open the mail. Find the bill."]);
    let (mut ears, _) = hearing(model, Some(count.clone()));
    let heard = heard(&mut ears, &twice(300)).await;
    // A piece of sound comes when all of it was heard.
    let ms = |moment: Instant| (moment + Duration::from_millis(20) - start).as_millis();
    let sentences = heard.iter().filter_map(|(heard, _)| match heard {
        Heard::Sentence(one) => Some((one.number, ms(one.began), ms(one.ended))),
        _ => None,
    });
    assert_eq!(sentences.collect::<Vec<_>>(), [(8, 0, 600), (9, 940, 1500)]);
    assert_eq!(count.get(), 9);
}
