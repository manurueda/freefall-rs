//! From the open microphone to words, in the order they are said.
//!
//! The words are transcribed in the first moment of quiet, before it is long
//! enough to be a pause: when it is, they are ready or nearly so.
//!
//! After 20 s in one go, what was said until then decides. A text to write goes
//! on: that part of it is transcribed for good, and only the rest in every
//! pause. Anything else ends there, and what follows is something new: with
//! music in the room, or somebody on the telephone, they may never seem to
//! finish.
//!
//! Whoever wants each sentence as soon as it ends gets it from the same words:
//! nothing is transcribed for that, and nothing else comes sooner or later.

mod by_sentence;

use std::cell::Cell;
use std::collections::VecDeque;
use std::future::pending;
use std::mem::take;
use std::rc::Rc;
use std::time::Duration;

use dardo_kernel::job::unless;
use dardo_kernel::phrases::Phrases;
use dardo_kernel::speech::Samples;
use dardo_kernel::{Job, Recognizer, Sentence, SpeechError};
use dardo_protocol::media::RATE;
use dardo_speech::{OnePhrase, Pause, PauseWatch, Vad, Voice, clean_transcript, join, wake};
use dardo_text::tongue::Tongue;
use tokio::time::Instant;

use crate::sentences::Change;
use by_sentence::{BySentence, Talked};

/// So many samples at most are transcribed at once: the words are wanted in the
/// pause that follows them.
const PART: usize = 20 * RATE as usize;
/// The end of a part comes again at the start of the next one, to join them.
const AGAIN: usize = 4 * RATE as usize;
/// As the microphone sends them.
const CHUNK: usize = RATE as usize / 50;
/// The sound before a phrase goes with it to whoever records them. The start of
/// a word can be so soft that it was cut off.
const BEFORE: usize = RATE as usize;
/// When somebody is found to talk, a moment of that is over.
const LAST: usize = 2 * BEFORE;

/// Quiet for so long, they have paused. Between two words that belong together
/// there is hardly ever more (measured).
const PAUSES: Duration = Duration::from_millis(120);
/// So long a sentence waits that can be over. It is told with the words of the
/// pause: whoever has them can begin with it.
const WHOLE: Duration = PAUSES;
/// The same when it ends in a number or in a name. People stop for a moment before
/// the next digit or the surname, and nobody is to begin with half of it. Nothing
/// was measured for this one yet.
const MAY_GO_ON: Duration = Duration::from_millis(300);

/// So long people look for the next word, in the middle of a sentence.
const THINKS: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// The user began to talk, or went on after a pause.
    Talking,
    /// What they said so far; nothing when it was only a noise. They may have
    /// finished.
    Paused(Result<String, SpeechError>),
    /// They had.
    Done,
    /// One sentence of it, as soon as it is known: after `Talking`, before
    /// `Done`.
    Sentence(Sentence),
    /// They went on, and this one stays as it was told.
    Stands(u64),
}

pub struct Ears {
    /// A lone word is told when nothing comes after it: a cough can begin like
    /// one.
    pub is_patient: bool,
    /// When the last sound was of what they said until the last pause.
    pub quiet_since: Instant,
    speech: Rc<dyn Recognizer>,
    phrases: Phrases,
    /// `speech`, for what they say in one go.
    phrase: Rc<dyn Recognizer>,
    waking: Option<Job<()>>,
    vad: Vad,
    /// The end of all that was heard until now.
    last: Vec<i16>,
    /// While somebody talks, unless nobody has to hear it.
    watch: Option<PauseWatch>,
    /// Whether a text to write begins with these words.
    is_dictation: Box<dyn Fn(&str) -> bool>,
    /// What they say is long: all of it until the end of this part.
    part: Option<(Job<Words>, Talked)>,
    /// The words of the last part. Its end is in `vad`, too.
    before: Option<String>,
    /// They paused, and what they said until then is or was transcribed.
    paused: bool,
    coming: VecDeque<Coming>,
    /// Each sentence is told, too.
    by_sentence: Option<BySentence>,
}

type Words = Result<String, SpeechError>;

/// With the words comes when they talked until then. Empty: no sentence is told of
/// them.
enum Coming {
    Ready(Heard),
    /// A sentence of the words that follow, which is over.
    Change(Change),
    Words(Job<Words>, Talked),
    /// The words are there, and nobody has looked for sentences in them.
    Known(Words, Talked),
}

impl Ears {
    /// The user has finished after `silence`. `by_sentence`: each sentence is
    /// told, too, and this many of the session were told before.
    pub fn new(
        speech: Rc<dyn Recognizer>,
        phrases: Phrases,
        silence: Duration,
        is_dictation: impl Fn(&str) -> bool + 'static,
        tongue: Tongue,
        by_sentence: Option<Rc<Cell<u64>>>,
    ) -> Ears {
        Ears {
            is_patient: false,
            quiet_since: Instant::now(),
            phrase: speech.clone(),
            speech,
            phrases,
            waking: None,
            vad: Vad::new(RATE, silence),
            last: vec![],
            watch: None,
            is_dictation: Box::new(is_dictation),
            part: None,
            before: None,
            paused: false,
            coming: VecDeque::new(),
            by_sentence: by_sentence.map(|count| BySentence::new(count, tongue)),
        }
    }

    pub fn feed(&mut self, samples: &[i16]) {
        self.last.extend_from_slice(samples);
        self.last.drain(..self.last.len().saturating_sub(LAST));
        match self.vad.feed(samples) {
            Some(Voice::Started) => {
                // It is longer when a client sends seconds at once.
                let before = self.last.len().saturating_sub(self.vad.utterance().len());
                self.begins(self.last[before.saturating_sub(BEFORE)..before].into());
                self.waking = Some(wake(self.speech.clone()));
                self.coming.push_back(Coming::Ready(Heard::Talking));
                let mut watch = self.vad.pause_watch();
                watch.feed(self.vad.utterance());
                self.watch = Some(watch);
                self.before = None;
                self.paused = false;
                if let Some(by) = &mut self.by_sentence {
                    by.begins(self.vad.utterance().len());
                }
            }
            Some(Voice::Ended(rest)) => {
                self.part = None;
                if self.watch.take().is_none() {
                    return;
                }
                if !take(&mut self.paused) {
                    self.falls_silent(Instant::now());
                    self.transcribe(rest);
                }
                self.is_over();
                self.coming.push_back(Coming::Ready(Heard::Done));
            }
            None => {
                let pause = self.watch.as_mut().and_then(|watch| watch.feed(samples));
                match pause {
                    Some(Pause::Began) => {
                        let quiet = self.watch.as_ref().map(PauseWatch::quiet).unwrap_or_default();
                        self.falls_silent(Instant::now() - quiet);
                        self.went_on();
                        self.transcribe(self.vad.utterance().into());
                        self.paused = true;
                    }
                    Some(Pause::Broken) => {
                        self.went_on();
                        if let Some(by) = &mut self.by_sentence {
                            by.goes_on();
                        }
                    }
                    None => {}
                }
                if self.watch.is_some()
                    && self.part.is_none()
                    && let Some(part) = self.vad.utterance().get(..PART)
                {
                    let words = self.words(part.into());
                    if !self.paused {
                        // Only of this part: they talk on.
                        self.falls_silent(Instant::now());
                    }
                    self.quiet_since = Instant::now();
                    self.part = Some((words, self.talked()));
                }
            }
        }
    }

    /// Of what they said until now, their last sound was `at` that moment.
    fn falls_silent(&mut self, at: Instant) {
        self.quiet_since = at;
        if let Some(by) = &mut self.by_sentence {
            by.falls_silent(at);
        }
    }

    /// When they talked until now, if somebody wants each sentence.
    fn talked(&self) -> Talked {
        let talked = self.by_sentence.as_ref().map(|by| by.talked.clone());
        talked.unwrap_or_default()
    }

    /// The words of a part are known.
    fn goes_on(&mut self, words: Words) {
        let talked = self.part.take().map(|(_, talked)| talked).unwrap_or_default();
        if let Ok(said) = &words
            && (self.is_dictation)(said)
        {
            self.vad.forget(PART - AGAIN);
            self.before = Some(said.clone());
            // What came before the rest of it is in the part.
            self.begins([].into());
            // In a pause its own words say as much, and how it ends. What they said
            // before this comes first, too.
            if !self.paused
                && !self.have_finished()
                && let Some(by) = &mut self.by_sentence
            {
                let over = by.hears_a_part(&words, &talked);
                self.tells_first(over);
            }
            return;
        }
        // As if they had paused there.
        let (said, since) = self.vad.utterance().split_at(PART);
        self.last = said[PART - LAST..].to_vec();
        let since = since.to_vec();
        self.went_on();
        self.ends();
        self.coming.push_back(Coming::Known(words, talked));
        self.coming.push_back(Coming::Ready(Heard::Done));
        for chunk in since.chunks(CHUNK) {
            self.feed(chunk);
        }
    }

    /// What was heard is not all of it: they have more time to go on.
    pub fn wait(&mut self) {
        self.vad.wait(THINKS);
    }

    /// What was heard says it all, and nothing else is coming. What the user
    /// says from now on is something new. The answer is the end of what they said,
    /// if that was still to be told as a sentence.
    pub fn finish(&mut self) -> Option<Sentence> {
        self.ends();
        let by = self.by_sentence.as_mut()?;
        let end = match self.coming.front() {
            // Nobody was told what comes before it.
            Some(Coming::Change(_)) => None,
            _ => by.tells_the_end(true, Duration::ZERO),
        };
        by.begins_anew();
        self.coming.retain(|coming| !matches!(coming, Coming::Change(_)));
        // The words that are still to come are told, but no sentence of them.
        for coming in &mut self.coming {
            if let Coming::Words(_, talked) | Coming::Known(_, talked) = coming {
                talked.clear();
            }
        }
        match end? {
            Heard::Sentence(end) => Some(end),
            _ => None,
        }
    }

    /// They have finished, whether it is quiet now or not.
    fn ends(&mut self) {
        self.vad.end();
        self.watch = None;
        self.part = None;
        self.is_over();
    }

    /// What was said until now is for nobody, and neither is the rest of a
    /// sentence that goes on: "delete it" is not what "do not delete it" means.
    pub fn forget(&mut self) {
        self.coming.clear();
        self.watch = None;
        self.part = None;
        self.is_over();
        if let Some(by) = &mut self.by_sentence {
            by.begins_anew();
        }
    }

    /// A phrase, or the next part of one.
    fn begins(&mut self, before: Samples) {
        self.phrase = Rc::new(OnePhrase::new(self.speech.clone(), self.phrases.clone(), before));
    }

    /// The phrase is told once its last words are known.
    fn is_over(&mut self) {
        self.phrase = self.speech.clone();
    }

    /// What was transcribed is not all of it. Nobody has to know when it was
    /// not told yet.
    fn went_on(&mut self) {
        if !take(&mut self.paused) {
            return;
        }
        // Once they have finished, what waits is from before this, and is told.
        if !self.have_finished()
            && let Some(by) = &mut self.by_sentence
        {
            by.drops_the_end();
        }
        if let Some(Coming::Words(..) | Coming::Ready(Heard::Paused(_))) = self.coming.back() {
            self.coming.pop_back();
        } else {
            self.coming.push_back(Coming::Ready(Heard::Talking));
        }
    }

    fn transcribe(&mut self, samples: Samples) {
        self.waking = None;
        let words = self.words(samples);
        self.coming.push_back(Coming::Words(words, self.talked()));
    }

    /// All they said in one go until the end of `samples`.
    fn words(&self, samples: Samples) -> Job<Words> {
        let (speech, before) = (self.phrase.clone(), self.before.clone());
        Job::spawn(async move {
            let Some(before) = before else {
                return words_in(&*speech, samples).await;
            };
            let rest = words_in(&*speech, samples.clone()).await?;
            if let Some(all) = join(&before, &rest) {
                return Ok(all);
            }
            let rest = words_in(&*speech, samples[AGAIN..].into()).await?;
            Ok(format!("{before} {rest}").trim().to_owned())
        })
    }

    /// Nothing is lost when this is dropped before it is ready.
    pub async fn next(&mut self) -> Heard {
        loop {
            self.finds_sentences();
            if let Some(heard) = self.tells() {
                return heard;
            }
            let (coming, part) = (self.coming.front_mut(), &mut self.part);
            let words = async {
                match coming {
                    Some(Coming::Words(job, _)) => job.await,
                    _ => pending().await,
                }
            };
            let of_a_part = async {
                match part {
                    Some((job, _)) => job.await,
                    None => pending().await,
                }
            };
            match unless(words, of_a_part).await {
                Err(words) => {
                    if let Some(Coming::Words(_, talked)) = self.coming.pop_front() {
                        self.coming.push_front(Coming::Known(words, talked));
                    }
                }
                Ok(words) => self.goes_on(words),
            }
        }
    }

    /// The words that come next are known. What of them is over goes first.
    fn finds_sentences(&mut self) {
        let Some(Coming::Known(words, talked)) = self.coming.front() else {
            return;
        };
        let over = self.by_sentence.as_mut().map(|by| by.hears(words, talked));
        let said = Heard::Paused(words.clone());
        self.coming[0] = Coming::Ready(said);
        self.tells_first(over.unwrap_or_default());
    }

    fn tells_first(&mut self, over: Vec<Change>) {
        for change in over.into_iter().rev() {
            self.coming.push_front(Coming::Change(change));
        }
    }

    /// What is told now, if it is time for anything.
    fn tells(&mut self) -> Option<Heard> {
        let have_finished = self.have_finished();
        let quiet = self.watch.as_ref().map(PauseWatch::quiet);
        let is_last = self.coming.len() == 1;
        let may_go_on = self.is_patient && is_last;
        let is_early = is_last && quiet.is_some_and(|quiet| quiet < PAUSES);
        if let Some(by) = &mut self.by_sentence {
            if matches!(self.coming.front(), Some(Coming::Change(_)))
                && let Some(Coming::Change(change)) = self.coming.pop_front()
            {
                return Some(by.tells(change));
            }
            let end = by.tells_the_end(have_finished, quiet.unwrap_or_default());
            if end.is_some() {
                return end;
            }
        }
        let heard = match self.coming.front()? {
            Coming::Ready(Heard::Paused(_)) if is_early => return None,
            Coming::Ready(heard) if !(may_go_on && is_a_word(heard)) => heard.clone(),
            _ => return None,
        };
        self.coming.pop_front();
        if let (Heard::Done, Some(by)) = (&heard, &mut self.by_sentence) {
            by.begins_anew();
        }
        Some(heard)
    }

    /// Nobody was told yet that they have.
    fn have_finished(&self) -> bool {
        let is_done = |coming: &Coming| matches!(coming, Coming::Ready(Heard::Done));
        self.coming.iter().any(is_done)
    }
}

fn is_a_word(heard: &Heard) -> bool {
    matches!(heard, Heard::Paused(Ok(words)) if !words.is_empty() && !words.contains(' '))
}

async fn words_in(speech: &dyn Recognizer, samples: Samples) -> Words {
    Ok(clean_transcript(&speech.transcribe(samples, RATE).await?))
}

#[cfg(test)]
mod tests {
    mod by_sentence;

    use super::*;
    use crate::testing::{quiet, speech};
    use dardo_kernel::phrases::Phrase;
    use dardo_kernel::testing::ScriptedRecognizer;
    use futures_util::FutureExt;
    use tokio::sync::mpsc::UnboundedReceiver;
    use tokio::task::LocalSet;
    use tokio::time::sleep;

    /// What is heard of the sounds, as they come from a microphone, and after
    /// how many milliseconds.
    async fn heard(ears: &mut Ears, sounds: &[Vec<i16>]) -> Vec<(Heard, u32)> {
        let listen = async {
            let mut all = vec![];
            for (i, chunk) in sounds.concat().chunks(480).enumerate() {
                ears.feed(chunk);
                sleep(Duration::from_millis(20)).await;
                while let Some(heard) = ears.next().now_or_never() {
                    all.push((heard, (i as u32 + 1) * 20));
                }
            }
            all
        };
        LocalSet::new().run_until(listen).await
    }

    async fn in_order(ears: &mut Ears, sounds: &[Vec<i16>]) -> Vec<Heard> {
        heard(ears, sounds).await.into_iter().map(|(heard, _)| heard).collect()
    }

    fn ears(speech: &Rc<ScriptedRecognizer>) -> Ears {
        recorded(speech).0
    }

    /// And what whoever records them gets.
    fn recorded(speech: &Rc<ScriptedRecognizer>) -> (Ears, UnboundedReceiver<Phrase>) {
        hearing(speech.clone(), None)
    }

    fn hearing(speech: Rc<dyn Recognizer>, by_sentence: Option<Rc<Cell<u64>>>) -> (Ears, UnboundedReceiver<Phrase>) {
        let is_dictation = |words: &str| words.starts_with("type");
        let phrases = Phrases::default();
        let told = phrases.follow();
        let silence = Duration::from_millis(500);
        let ears = Ears::new(speech, phrases, silence, is_dictation, Tongue::UNKNOWN, by_sentence);
        (ears, told)
    }

    /// The words of each phrase, and how long its sound was.
    fn told(phrases: &mut UnboundedReceiver<Phrase>) -> Vec<(String, usize)> {
        let all = std::iter::from_fn(|| phrases.try_recv().ok());
        all.map(|phrase| (phrase.words.unwrap(), phrase.sound.len() / 24))
            .collect()
    }

    /// How long each recording was that it was given.
    fn seconds(speech: &ScriptedRecognizer) -> Vec<usize> {
        let heard = speech.heard.borrow();
        heard.iter().map(|samples| samples / RATE as usize).collect()
    }

    fn paused(words: &str) -> Heard {
        Heard::Paused(Ok(words.into()))
    }

    #[tokio::test(start_paused = true)]
    async fn knows_when_they_fell_silent() {
        let start = Instant::now();
        let mut ears = ears(&ScriptedRecognizer::saying(["open the mail"]));
        heard(&mut ears, &[speech(600), quiet(800)]).await;
        assert_eq!((ears.quiet_since - start).as_millis(), 580, "its last sound came then");
    }

    #[tokio::test(start_paused = true)]
    async fn the_words_are_there_before_the_silence_is_long_enough() {
        let model = ScriptedRecognizer::saying(["(cough) open the mail"]);
        model.delay.set(Duration::from_millis(90));
        assert_eq!(
            heard(&mut ears(&model), &[speech(600), quiet(800)]).await,
            [
                (Heard::Talking, 160),
                (paused("open the mail"), 740),
                (Heard::Done, 1100)
            ]
        );
        assert_eq!(model.heard.borrow().len(), 1, "it is transcribed once");
    }

    /// The microphone is gone, and whoever sends its sound says so with silence.
    #[tokio::test(start_paused = true)]
    async fn a_silence_can_come_all_at_once() {
        let model = ScriptedRecognizer::saying(["open the mail"]);
        let mut ears = ears(&model);
        assert_eq!(in_order(&mut ears, &[speech(600)]).await, [Heard::Talking]);
        let rest = async {
            quiet(3000).chunks(CHUNK).for_each(|chunk| ears.feed(chunk));
            [ears.next().await, ears.next().await]
        };
        assert_eq!(
            LocalSet::new().run_until(rest).await,
            [paused("open the mail"), Heard::Done]
        );
    }

    /// As in the middle of "that", before its last sound.
    #[tokio::test(start_paused = true)]
    async fn a_moment_of_quiet_between_two_sounds_is_no_pause() {
        let model = ScriptedRecognizer::saying(["open", "open the mail"]);
        let sounds = [speech(600), quiet(100), speech(400), quiet(800)];
        assert_eq!(
            heard(&mut ears(&model), &sounds).await,
            [
                (Heard::Talking, 160),
                (paused("open the mail"), 1240),
                (Heard::Done, 1600)
            ]
        );
        assert_eq!(model.heard.borrow().len(), 2);
    }

    /// A fan that begins where they stop is too loud for a pause, and no voice.
    #[tokio::test(start_paused = true)]
    async fn without_a_pause_the_words_come_once_they_have_finished() {
        let model = ScriptedRecognizer::saying(["open the mail"]);
        let fan = speech(800).iter().map(|sample| sample / 40).collect();
        assert_eq!(
            heard(&mut ears(&model), &[speech(600), fan]).await,
            [
                (Heard::Talking, 160),
                (paused("open the mail"), 1100),
                (Heard::Done, 1100)
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_model_wakes_when_they_begin_to_talk_and_the_words_go_first() {
        for (wakes_in, warmed) in [(300, 1), (900, 0)] {
            let model = ScriptedRecognizer::saying(["open the mail"]);
            model.delay.set(Duration::from_millis(wakes_in));
            let mut ears = ears(&model);
            assert_eq!(in_order(&mut ears, &[quiet(1000)]).await, []);
            assert_eq!(model.warmed.get(), 0, "nobody talks");
            in_order(&mut ears, &[speech(600), quiet(1500)]).await;
            assert_eq!((model.warmed.get(), model.heard.borrow().len()), (warmed, 1));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn what_comes_after_words_that_say_it_all_is_something_new() {
        let model = ScriptedRecognizer::saying(["louder", "a bit"]);
        let mut ears = ears(&model);
        assert_eq!(
            in_order(&mut ears, &[speech(600), quiet(200)]).await,
            [Heard::Talking, paused("louder")]
        );
        ears.finish();
        assert_eq!(
            in_order(&mut ears, &[quiet(100), speech(400), quiet(700)]).await,
            [Heard::Talking, paused("a bit"), Heard::Done]
        );
        let new = model.heard.borrow()[1];
        assert!(new < 24 * 800, "{new} samples");
    }

    #[tokio::test(start_paused = true)]
    async fn who_looks_for_a_word_has_time_for_it() {
        let (start, all) = ("I cannot come to the", "I cannot come to the party");
        let model = ScriptedRecognizer::saying([start, all, start]);
        let mut ears = ears(&model);
        let first = [speech(600), quiet(300)];
        assert_eq!(in_order(&mut ears, &first).await, [Heard::Talking, paused(start)]);
        ears.wait();
        assert_eq!(
            in_order(&mut ears, &[quiet(1500), speech(400), quiet(600)]).await,
            [Heard::Talking, paused(all), Heard::Done]
        );
        assert_eq!(in_order(&mut ears, &first).await, [Heard::Talking, paused(start)]);
        ears.wait();
        assert_eq!(in_order(&mut ears, &[quiet(1600)]).await, []);
        assert_eq!(in_order(&mut ears, &[quiet(200)]).await, [Heard::Done]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_user_goes_on_after_a_pause() {
        let model = ScriptedRecognizer::saying(["open", "open the mail"]);
        let sounds = [speech(600), quiet(400), speech(400), quiet(800)];
        assert_eq!(
            in_order(&mut ears(&model), &sounds).await,
            [
                Heard::Talking,
                paused("open"),
                Heard::Talking,
                paused("open the mail"),
                Heard::Done
            ]
        );
    }

    /// They read a text aloud. Two parts of it are transcribed for good, and
    /// what follows them belongs to it.
    #[tokio::test(start_paused = true)]
    async fn a_dictation_goes_on_for_longer_than_a_part() {
        let model = ScriptedRecognizer::saying([
            "type one two three",
            "type one two three four five six",
            "four five six seven",
            "four five six seven eight nine ten",
            // This one and the part before it have nothing in common.
            "something else",
            "eleven",
            "close it",
        ]);
        let mut ears = ears(&model);
        let sounds = [
            speech(12_000),
            quiet(300),
            speech(12_000),
            quiet(300),
            speech(25_000),
            quiet(800),
        ];
        assert_eq!(
            heard(&mut ears, &sounds).await,
            [
                (Heard::Talking, 160),
                (paused("type one two three"), 12_120),
                (Heard::Talking, 12_340),
                (paused("type one two three four five six seven"), 24_420),
                (Heard::Talking, 24_640),
                (
                    paused("type one two three four five six seven eight nine ten eleven"),
                    49_740
                ),
                (Heard::Done, 50_100)
            ]
        );
        assert_eq!(seconds(&model), [12, 20, 8, 20, 17, 13]);
        // The next one has nothing to do with it.
        let heard = in_order(&mut ears, &[speech(1000), quiet(800)]).await;
        assert_eq!(heard, [Heard::Talking, paused("close it"), Heard::Done]);
    }

    /// Music in the room, or a film: they may have said something before.
    #[tokio::test(start_paused = true)]
    async fn anything_else_is_over_after_a_part() {
        let model = ScriptedRecognizer::saying(["open the mail", "la la la", "la la"]);
        assert_eq!(
            heard(&mut ears(&model), &[speech(50_000), quiet(800)]).await,
            [
                (Heard::Talking, 160),
                (paused("open the mail"), 20_000),
                (Heard::Done, 20_000),
                (Heard::Talking, 20_160),
                (paused("la la la"), 40_000),
                (Heard::Done, 40_000),
                (Heard::Talking, 40_160),
                (paused("la la"), 50_140),
                (Heard::Done, 50_500)
            ]
        );
        assert_eq!(seconds(&model), [20, 20, 10]);
    }

    /// It takes its time, and they go on meanwhile, with a pause.
    #[tokio::test(start_paused = true)]
    async fn nothing_is_lost_while_a_part_is_transcribed() {
        let sounds = [speech(20_300), quiet(300), speech(1000), quiet(1500)];
        for (texts, told, lengths) in [
            (
                ["type one two three", "one two three four"],
                &["type one two three four"][..],
                &[20, 20, 5][..],
            ),
            (
                ["open the mail", "and close it"],
                &["open the mail", "and close it"],
                &[20, 20, 0, 1],
            ),
        ] {
            let model = ScriptedRecognizer::saying(texts);
            model.delay.set(Duration::from_millis(500));
            let heard = in_order(&mut ears(&model), &sounds).await;
            let words = heard.iter().filter_map(|heard| match heard {
                Heard::Paused(words) => words.as_deref().ok(),
                _ => None,
            });
            assert_eq!(words.collect::<Vec<_>>(), told);
            assert_eq!(seconds(&model), lengths);
        }
    }

    /// They finished, or it is for nobody.
    #[tokio::test(start_paused = true)]
    async fn a_part_that_is_known_too_late_changes_nothing() {
        let model = ScriptedRecognizer::saying(["open the mail"]);
        model.delay.set(Duration::from_millis(700));
        let mut ears = ears(&model);
        assert_eq!(
            in_order(&mut ears, &[speech(20_100), quiet(1500)]).await,
            [Heard::Talking, paused("open the mail"), Heard::Done]
        );
        assert_eq!(in_order(&mut ears, &[speech(20_100)]).await, [Heard::Talking]);
        ears.forget();
        assert_eq!(in_order(&mut ears, &[speech(1000), quiet(1500)]).await, []);
        assert_eq!(in_order(&mut ears, &[speech(20_100)]).await, [Heard::Talking]);
        ears.finish();
        assert_eq!(in_order(&mut ears, &[quiet(1500)]).await, []);
    }

    #[tokio::test(start_paused = true)]
    async fn words_that_come_too_late_for_a_pause_are_never_told() {
        let model = ScriptedRecognizer::saying(["open the mail"]);
        model.delay.set(Duration::from_millis(360));
        let sounds = [speech(600), quiet(400), speech(400), quiet(800)];
        assert_eq!(
            in_order(&mut ears(&model), &sounds).await,
            [Heard::Talking, paused("open the mail"), Heard::Done]
        );
        assert_eq!(model.heard.borrow().len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_lone_word_can_wait_for_what_comes_after_it() {
        let two_bursts = [speech(300), quiet(300), speech(300), quiet(800)];
        for (words, told) in [
            (["What?", "(cough)"], vec![""]),
            (["Wait", "wait, go back"], vec!["wait, go back"]),
            (["go back", "go back, please"], vec!["go back", "go back, please"]),
        ] {
            let mut ears = ears(&ScriptedRecognizer::saying(words));
            ears.is_patient = true;
            let mut all = in_order(&mut ears, &two_bursts).await;
            assert_eq!(all.pop(), Some(Heard::Done));
            let wanted: Vec<_> = told
                .into_iter()
                .flat_map(|words| [Heard::Talking, paused(words)])
                .collect();
            assert_eq!(all, wanted);
        }
        let mut ears = ears(&ScriptedRecognizer::saying(["back"]));
        ears.is_patient = true;
        assert_eq!(
            heard(&mut ears, &[speech(600), quiet(800)]).await,
            [(Heard::Talking, 160), (paused("back"), 1100), (Heard::Done, 1100)]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_model_never_loses_what_is_said_meanwhile() {
        let model = ScriptedRecognizer::saying(["open the mail", "and answer it"]);
        model.delay.set(Duration::from_millis(1500));
        let sounds = [speech(600), quiet(600), speech(600), quiet(3000)];
        assert_eq!(
            in_order(&mut ears(&model), &sounds).await,
            [
                Heard::Talking,
                paused("open the mail"),
                Heard::Done,
                Heard::Talking,
                paused("and answer it"),
                Heard::Done,
            ]
        );
    }

    /// Its pitch rises, so that no two moments of it are alike.
    fn rising(ms: usize) -> Vec<i16> {
        let turns = |i: f64| 200.0 * i / 24_000.0 + (i / 24_000.0).powi(2);
        let tone = |i: usize| (6_000.0 * (std::f64::consts::TAU * turns(i as f64)).sin()) as i16;
        (0..24 * ms).map(tone).collect()
    }

    /// Where the next phrase begins in all that was heard, with the sound
    /// before it, and how long that is.
    fn place(all: &[i16], phrases: &mut UnboundedReceiver<Phrase>) -> (usize, usize) {
        let phrase = phrases.try_recv().expect("a phrase");
        let whole = [&*phrase.before, &*phrase.sound].concat();
        let place = all.windows(whole.len()).position(|part| part == whole);
        let place = place.expect("no sample is missing, and none is there twice");
        (place / 24, phrase.before.len() / 24)
    }

    #[tokio::test(start_paused = true)]
    async fn the_second_before_a_phrase_is_recorded_with_it() {
        let model = ScriptedRecognizer::saying(["tierra", "close it"]);
        let (mut ears, mut phrases) = recorded(&model);
        // The start of the first word is too soft to be heard.
        let soft: Vec<i16> = rising(700).iter().map(|sample| sample / 100).collect();
        let sounds = [quiet(1500), soft, rising(600), quiet(700), rising(500), quiet(800)];
        in_order(&mut ears, &sounds).await;
        // It takes 160 ms to find somebody who talks, and 400 go to the model.
        let all = sounds.concat();
        assert_eq!(place(&all, &mut phrases), (2200 + 160 - 400 - 1000, 1000));
        // The first one was over after half a second of silence.
        assert_eq!(place(&all, &mut phrases), (2800 + 500 - 1000, 1000));
    }

    /// There is no silence between two of them.
    #[tokio::test(start_paused = true)]
    async fn the_second_before_it_can_be_the_end_of_the_last_one() {
        let model = ScriptedRecognizer::saying(["la la", "la"]);
        model.delay.set(Duration::from_millis(500));
        let (mut ears, mut phrases) = recorded(&model);
        let sounds = [rising(30_000), quiet(800)];
        in_order(&mut ears, &sounds).await;
        let all = sounds.concat();
        assert_eq!(place(&all, &mut phrases), (0, 0), "nothing was before it");
        assert_eq!(place(&all, &mut phrases), (19_000, 1000));
    }

    /// As from a program of somebody else.
    #[tokio::test(start_paused = true)]
    async fn seconds_that_come_at_once_are_recorded_too() {
        let model = ScriptedRecognizer::saying(["open the mail"]);
        let (mut ears, mut phrases) = recorded(&model);
        let listen = async { ears.feed(&speech(5000)) };
        LocalSet::new().run_until(listen).await;
        in_order(&mut ears, &[quiet(800)]).await;
        assert_eq!(told(&mut phrases)[0].0, "open the mail");
    }

    #[tokio::test(start_paused = true)]
    async fn each_phrase_is_recorded_once_with_its_last_words() {
        let went_on = [speech(600), quiet(400), speech(400), quiet(800)];
        let two = [speech(600), quiet(600), speech(400), quiet(3000)];
        for (words, takes, sounds, kept) in [
            (["open", "open the mail"], 0, &went_on, vec![("open the mail", 1480)]),
            // It is known too late that they paused.
            (["open the mail", ""], 360, &went_on, vec![("open the mail", 1480)]),
            // Was it a noise, or did the model not understand them?
            (["(cough)", "close it"], 0, &two, vec![("", 660), ("close it", 580)]),
            (["open", "close it"], 1500, &two, vec![("open", 660), ("close it", 580)]),
        ] {
            let model = ScriptedRecognizer::saying(words);
            model.delay.set(Duration::from_millis(takes));
            let (mut ears, mut phrases) = recorded(&model);
            in_order(&mut ears, sounds).await;
            let kept: Vec<_> = kept.into_iter().map(|(words, ms)| (words.to_owned(), ms)).collect();
            assert_eq!(told(&mut phrases), kept);
        }
    }

    /// With the words of that part alone. It begins with the end of the one
    /// before, unless the model had to hear it once more without that.
    #[tokio::test(start_paused = true)]
    async fn a_long_dictation_is_recorded_in_its_parts() {
        let texts = ["type one two three", "one two three four", "something else", "five"];
        let model = ScriptedRecognizer::saying(texts);
        let (mut ears, mut phrases) = recorded(&model);
        in_order(&mut ears, &[speech(40_000), quiet(800)]).await;
        let parts = [
            ("type one two three", 20_000),
            ("one two three four", 20_000),
            ("five", 4080),
        ];
        assert_eq!(told(&mut phrases), parts.map(|(words, ms)| (words.to_owned(), ms)));
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_broken_off_is_recorded_as_far_as_it_was_understood() {
        let model = ScriptedRecognizer::saying(["louder", "open"]);
        let (mut ears, mut phrases) = recorded(&model);
        in_order(&mut ears, &[speech(600), quiet(200)]).await;
        assert_eq!(told(&mut phrases), [], "they may go on");
        ears.finish();
        assert_eq!(told(&mut phrases), [("louder".to_owned(), 660)]);
        in_order(&mut ears, &[quiet(500), speech(600), quiet(200)]).await;
        ears.forget();
        assert_eq!(told(&mut phrases), [("open".to_owned(), 900)]);
        // The rest of the sentence is for nobody.
        in_order(&mut ears, &[speech(600), quiet(800)]).await;
        assert_eq!(told(&mut phrases), []);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_is_told_and_the_next_words_are_heard() {
        let model = ScriptedRecognizer::new([Err(SpeechError::Status(500)), Ok("hello".into())]);
        let sounds = [speech(600), quiet(800), speech(600), quiet(800)];
        let heard = in_order(&mut ears(&model), &sounds).await;
        assert_eq!(heard[1], Heard::Paused(Err(SpeechError::Status(500))));
        assert_eq!(heard[4], paused("hello"));
    }
}
