//! Somebody who talks for longer than 20 s. That part is heard beside the pauses,
//! and its words can come before theirs or after them.

use super::*;

/// A service: it hears all that it is given at the same time. What it says to a
/// recording of so many milliseconds, and how many it takes for that.
#[derive(Clone, Copy)]
struct Service(fn(usize) -> (&'static str, u64));

impl Recognizer for Service {
    fn name(&self) -> &str {
        "service"
    }

    fn transcribe(&self, samples: Samples, _rate: u32) -> LocalBoxFuture<'_, Result<String, SpeechError>> {
        let (says, takes) = (self.0)(samples.len() / 24);
        Box::pin(async move {
            sleep(Duration::from_millis(takes)).await;
            Ok(says.to_owned())
        })
    }
}

async fn service_tells(service: Service, sounds: &[Vec<i16>], events: &[(&str, u32)]) {
    let model = || Rc::new(service) as Rc<dyn Recognizer>;
    let told = told_in(model, async |ears: &mut Ears| heard(ears, sounds).await).await;
    is_told(&told, events);
}

/// Two parts of it are known while they talk, and the end of each was cut in the
/// middle.
#[tokio::test(start_paused = true)]
async fn a_long_dictation_is_told_as_it_goes_on() {
    let texts = [
        "type a note. The train is late.",
        "type a note. The train is late. We come at once. Keep our.",
        "We come at once. Keep our seats. Tell the others. Then.",
        "Tell the others. Then close it all.",
    ];
    let all = "paused: type a note. The train is late. We come at once. Keep our seats. Tell the others. Then \
               close it all.";
    let sounds = [speech(12_000), quiet(300), speech(32_700), quiet(800)];
    let events = [
        ("talking", 160),
        ("1: type a note.", 12_060),
        ("2?: The train is late.", 12_120),
        ("paused: type a note. The train is late.", 12_120),
        ("talking", 12_340),
        ("2 stands", 20_000),
        ("3: We come at once.", 20_000),
        ("4: Keep our seats.", 36_000),
        ("5: Tell the others.", 36_000),
        ("6?: Then close it all.", 45_120),
        (all, 45_120),
        ("done", 45_500),
    ];
    tells(&texts, 0, &sounds, &events).await;
}

/// The words of that pause are all there is, and the part has no others.
#[tokio::test(start_paused = true)]
async fn a_part_that_ends_in_a_pause_takes_nothing_from_it() {
    let texts = ["type a note to Ana.", "type a note to Anna."];
    let events = [
        ("talking", 160),
        ("paused: type a note to Ana.", 20_040),
        ("1?: type a note to Ana.", 20_220),
        ("done", 20_420),
    ];
    tells(&texts, 0, &[speech(19_920), quiet(800)], &events).await;
}

/// They paused after it and went on, and all of that is told by then.
#[tokio::test(start_paused = true)]
async fn a_part_that_is_known_too_late_takes_nothing_back() {
    let service = Service(|ms| match ms {
        20_000 => ("type a note. The train.", 890),
        20_460 => ("type a note. The train is late. Keep our seats.", 30),
        _ => ("A note. The train is late. Keep our seats. Close it all.", 30),
    });
    let sounds = [speech(20_400), quiet(300), speech(600), quiet(800)];
    let events = [
        ("talking", 160),
        ("1: type a note.", 20_480),
        ("2: The train is late.", 20_480),
        ("3?: Keep our seats.", 20_520),
        ("paused: type a note. The train is late. Keep our seats.", 20_520),
        ("talking", 20_740),
        ("3 stands", 21_380),
        ("4?: Close it all.", 21_420),
        (
            "paused: type a note. The train is late. Keep our seats. Close it all.",
            21_420,
        ),
        ("done", 21_800),
    ];
    service_tells(service, &sounds, &events).await;
}

#[tokio::test(start_paused = true)]
async fn all_of_what_ends_after_a_part_is_told() {
    let texts = ["Open the mail. Write to Ana.", "Close it all."];
    let events = [
        ("talking", 160),
        ("1: Open the mail.", 20_000),
        ("2: Write to Ana.", 20_000),
        ("paused: Open the mail. Write to Ana.", 20_000),
        ("done", 20_000),
        ("talking", 20_160),
        ("3?: Close it all.", 25_140),
        ("paused: Close it all.", 25_140),
        ("done", 25_500),
    ];
    tells(&texts, 0, &[speech(25_000), quiet(800)], &events).await;
}

/// What they said after the cut is something new, also when a sentence of it was
/// told by then.
#[tokio::test(start_paused = true)]
async fn no_sentence_belongs_to_what_ended_and_to_what_follows() {
    let service = Service(|ms| match ms {
        20_000 => ("Open the mail. Find the bill.", 890),
        20_460 => ("Open the mail. Find the bill. Keep our seats.", 30),
        _ => ("Keep our seats. Close it all.", 30),
    });
    let sounds = [speech(20_400), quiet(300), speech(600), quiet(800)];
    let events = [
        ("talking", 160),
        ("1: Open the mail.", 20_480),
        ("2: Find the bill.", 20_480),
        ("3?: Keep our seats.", 20_520),
        ("paused: Open the mail. Find the bill. Keep our seats.", 20_520),
        ("talking", 20_740),
        ("4 for [3]", 20_880),
        ("paused: Open the mail. Find the bill.", 20_880),
        ("done", 20_880),
        ("talking", 20_880),
        ("5: Keep our seats.", 21_400),
        ("6?: Close it all.", 21_440),
        ("paused: Keep our seats. Close it all.", 21_440),
        ("done", 21_800),
    ];
    service_tells(service, &sounds, &events).await;
}

/// It can take half a minute for an answer, and the next ones are there by then.
#[tokio::test(start_paused = true)]
async fn what_they_say_next_waits_for_what_they_said_before() {
    let service = Service(|ms| match ms {
        660 => ("Open the mail.", 24_990),
        20_000 => ("The train is late. Keep our seats.", 30),
        _ => ("Close it all.", 30),
    });
    let sounds = [speech(600), quiet(600), speech(20_400), quiet(5000)];
    let events = [
        ("talking", 160),
        ("1: Open the mail.", 25_640),
        ("paused: Open the mail.", 25_640),
        ("done", 25_640),
        ("talking", 25_640),
        ("2: The train is late.", 25_640),
        ("3: Keep our seats.", 25_640),
        ("paused: The train is late. Keep our seats.", 25_640),
        ("done", 25_640),
        ("talking", 25_640),
        ("4: Close it all.", 25_640),
        ("paused: Close it all.", 25_640),
        ("done", 25_640),
    ];
    service_tells(service, &sounds, &events).await;
}
