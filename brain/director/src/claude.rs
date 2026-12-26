//! The Director that asks Claude. Its lines are given on while it still writes, and
//! an answer that ends without an error was read to its last line: what sends and
//! deletes waits for that.

use std::rc::Rc;
use std::time::Duration;

use async_stream::try_stream;
use dardo_kernel::config::Remembered;
use dardo_kernel::noted::{Answer, Noted, Notes, Who};
use dardo_kernel::{Conversation, ModelError, StreamTiming};
use dardo_lines::Cutter;
use dardo_list::Line;
use dardo_text::text::prefix;
use futures_util::StreamExt;
use futures_util::future::LocalBoxFuture;
use futures_util::stream::LocalBoxStream;
use tokio::time::{Instant, timeout_at};

use crate::read::{bare, has_quoted_words, read};
use crate::told::{LONGEST, Told, not_taken};
use crate::{Director, Lost, Now};

/// So long it may take to its first line, and from each line to the next. Nobody
/// waits for it while the user talks, and an answer after three seconds is still
/// worth having. Whoever has to know sooner, because they have finished, drops the
/// answer.
const PATIENCE: Duration = Duration::from_secs(6);
/// It is asked once more for what nobody could read.
const TRIES: usize = 2;

pub(crate) struct Claude {
    conversation: Box<dyn Conversation>,
    notes: Rc<dyn Notes>,
    remembered: Remembered,
    told: Told,
}

impl Claude {
    pub fn new(conversation: Box<dyn Conversation>, notes: Rc<dyn Notes>, remembered: Remembered) -> Claude {
        Claude {
            conversation,
            notes,
            remembered,
            told: Told::default(),
        }
    }
}

impl Director for Claude {
    fn warm(&mut self) -> LocalBoxFuture<'_, ()> {
        Box::pin(async move {
            // Whoever asks it next gets the problem.
            let _ = self.conversation.ready().await;
        })
    }

    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>> {
        let Claude {
            conversation,
            notes,
            remembered,
            told,
        } = self;
        Box::pin(try_stream! {
            // What it is told of the lines that nobody could read.
            let mut wrong: Vec<String> = vec![];
            for _ in 0..TRIES {
                // The process may have to start first, and that counts.
                let mut until = Instant::now() + PATIENCE;
                let ready = timeout_at(until, conversation.ready()).await.map_err(|_| Lost::Late)?;
                let forgot = ready.map_err(Lost::Gone)?;
                let (words, sentences) = if wrong.is_empty() || forgot {
                    let Some(words) = told.next(&now, remembered.told().as_deref(), forgot) else {
                        return;
                    };
                    (words, told.sentences())
                } else {
                    (wrong.join("\n"), 0)
                };
                wrong.clear();

                let ended = {
                    let timing = StreamTiming::start();
                    let mut question = Question::goes_out(notes, &timing, sentences);
                    let mut pieces = conversation.ask(&words, &[], &timing);
                    let mut cutter = Cutter::default();
                    loop {
                        let Ok(piece) = timeout_at(until, pieces.next()).await else {
                            break Err(Lost::Late);
                        };
                        let is_over = piece.is_none();
                        let whole: Vec<String> = match piece {
                            Some(Ok(piece)) => cutter.feed(&piece, has_quoted_words),
                            Some(Err(error)) => {
                                question.fails();
                                break Err(Lost::Gone(error));
                            }
                            None => cutter.end(has_quoted_words).into_iter().collect(),
                        };
                        // At the token limit it stops anywhere, so this may be half a line.
                        let is_cut_off = is_over && timing.truncated.get();
                        for line in whole.iter().map(|line| bare(line)).filter(|line| !line.is_empty()) {
                            until = Instant::now() + PATIENCE;
                            let meant = if is_cut_off { vec![] } else { read(line) };
                            if meant.is_empty() {
                                wrong.push(not_taken(&format!("{}: it is none of the lines", prefix(line, LONGEST))));
                            }
                            for line in meant {
                                told.wrote(&line);
                                question.gives_a_line();
                                yield line;
                            }
                        }
                        if is_over {
                            // Cut off between two lines, it had more to say.
                            if wrong.is_empty() && (is_cut_off || !question.is_used()) {
                                wrong.push(not_taken("nothing came"));
                            }
                            if !wrong.is_empty() {
                                question.fails();
                            }
                            break Ok(());
                        }
                    }
                };
                ended?;
                if wrong.is_empty() {
                    told.answered();
                    return;
                }
            }
            Err(Lost::Gone(ModelError::other("the answer was none of the lines")))?;
        })
    }
}

/// One that is out. When it goes, it is noted once what came of it, also when nobody
/// waited for all of the answer.
struct Question<'a> {
    notes: &'a Rc<dyn Notes>,
    timing: &'a StreamTiming,
    came: Answer,
}

impl<'a> Question<'a> {
    /// So many `sentences` in it are new.
    fn goes_out(notes: &'a Rc<dyn Notes>, timing: &'a StreamTiming, sentences: u32) -> Question<'a> {
        notes.note(Noted::Asked {
            who: Who::Director,
            sentences,
        });
        Question {
            notes,
            timing,
            came: Answer::ThrownAway,
        }
    }

    fn is_used(&self) -> bool {
        self.came == Answer::Used
    }

    fn gives_a_line(&mut self) {
        if !self.is_used() {
            self.notes.note(Noted::FirstLine(Who::Director));
            self.came = Answer::Used;
        }
    }

    /// Lines that were given on before that were of use all the same.
    fn fails(&mut self) {
        if !self.is_used() {
            self.came = Answer::Failed;
        }
    }
}

impl Drop for Question<'_> {
    fn drop(&mut self) {
        self.notes.note(Noted::Answered {
            who: Who::Director,
            how: self.came,
            tokens: Some(self.timing.tokens()),
        });
    }
}

#[cfg(test)]
mod tests {
    use dardo_kernel::noted::{Kept, NoNotes};
    use dardo_kernel::testing::{Reply, ScriptedModel};
    use dardo_kernel::{Frame, Sentence, Tokens};
    use dardo_list::{Entry, Part, Step, What};
    use futures_util::future::ready;
    use futures_util::stream::iter;
    use tokio::time::{sleep, timeout};

    use super::*;
    use crate::{Front, director};

    const FIRST: Duration = Duration::from_millis(800);
    const BETWEEN: Duration = Duration::from_millis(100);
    const LATE: Duration = Duration::from_secs(7);
    const FIRST_LINE: Noted = Noted::FirstLine(Who::Director);

    /// What came, and how many milliseconds after the question.
    type Came = (u128, Result<Line, Lost>);

    /// A Claude that answers with these, and all that is handed over to it.
    struct World {
        model: Rc<ScriptedModel>,
        notes: Rc<Kept>,
        remembered: Remembered,
        claude: Box<dyn Director>,
        front: Front,
        entries: Vec<Entry>,
        sentences: Vec<Sentence>,
    }

    impl World {
        fn new(replies: impl IntoIterator<Item = Reply>) -> World {
            let (model, notes) = (ScriptedModel::new(replies), Rc::new(Kept::default()));
            let remembered = Remembered::default();
            let claude = director(Box::new(model.clone()), notes.clone(), remembered.clone());
            World {
                model,
                notes,
                remembered,
                claude,
                front: front(),
                entries: vec![],
                sentences: vec![],
            }
        }

        fn hears(&mut self) -> LocalBoxStream<'_, Result<Line, Lost>> {
            self.claude.hears(Now {
                front: &self.front,
                entries: &self.entries,
                sentences: &self.sentences,
                refused: &[],
                finished: false,
            })
        }

        /// They say one more sentence, and it answers.
        async fn says(&mut self, words: &str) -> Vec<Came> {
            self.sentences.push(sentence(self.sentences.len() as u64 + 1, words));
            let (asked, mut answer, mut all) = (Instant::now(), self.hears(), vec![]);
            while let Some(line) = answer.next().await {
                all.push((asked.elapsed().as_millis(), line));
            }
            all
        }

        fn noted(&self) -> Vec<Noted> {
            self.notes.take().into_iter().map(|(_, what)| what).collect()
        }
    }

    fn front() -> Front {
        Front {
            app: "Mail".into(),
            writes: false,
        }
    }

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

    /// In these pieces.
    fn written(pieces: &[&str]) -> Reply {
        Reply {
            deltas: pieces.iter().map(|&piece| piece.into()).collect(),
            before_first: FIRST,
            between: BETWEEN,
            ..Reply::default()
        }
    }

    fn now(id: u32, words: &str) -> Line {
        Line::Now(id, Step::Do(words.into()))
    }

    fn asked(sentences: u32) -> Noted {
        Noted::Asked {
            who: Who::Director,
            sentences,
        }
    }

    fn answered(how: Answer) -> Noted {
        Noted::Answered {
            who: Who::Director,
            how,
            tokens: Some(Tokens::default()),
        }
    }

    fn unreadable() -> Result<Line, Lost> {
        Err(Lost::Gone(ModelError::other("the answer was none of the lines")))
    }

    #[tokio::test(start_paused = true)]
    async fn each_line_is_given_on_while_the_rest_is_still_being_written() {
        let tokens = Tokens {
            input: 900,
            cached: 800,
            output: 30,
            microdollars: 0,
            unpriced: 930,
        };
        let pieces = [
            "NOW 1 open",
            " the mail\nTEXT 2 to",
            " Ana\n```\nADD 2 \"Milk\n",
            "Two towels\"\n\nREADY 3 send 2",
        ];
        let mut here = World::new([Reply {
            tokens,
            ..written(&pieces)
        }]);
        let start = Instant::now();
        let came = here.says("Open the mail, and write the list to Ana.").await;
        assert_eq!(
            came,
            [
                (900, Ok(now(1, "open the mail"))),
                (1000, Ok(Line::Text(2, "Ana".into()))),
                (1100, Ok(Line::Add(2, Part::Words("Milk\nTwo towels".into())))),
                (1100, Ok(Line::Ready(3, Step::Send(2)))),
            ]
        );
        assert_eq!(
            here.model.prompt(0),
            "[in front] Mail\ns1: Open the mail, and write the list to Ana."
        );
        let noted = here.notes.take().into_iter();
        let noted: Vec<_> = noted.map(|(at, what)| ((at - start).as_millis(), what)).collect();
        let used = Noted::Answered {
            who: Who::Director,
            how: Answer::Used,
            tokens: Some(tokens),
        };
        assert_eq!(noted, [(0, asked(1)), (900, FIRST_LINE), (1100, used)]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_sentence_put_in_other_words_is_given_on_as_two_lines_at_once() {
        let mut here = World::new([written(&[
            "TEXT 1 to Ana\nADD 1 s2 \"Milk\n",
            "Two towels\"\n",
            "READY 2 send 1",
        ])]);
        here.sentences = vec![sentence(1, "I have a list for Ana.")];
        assert_eq!(
            here.says("There are milk and two towels on it.").await,
            [
                (800, Ok(Line::Text(1, "Ana".into()))),
                (900, Ok(Line::Add(1, Part::Said(2)))),
                (900, Ok(Line::Mend(1, 2, "Milk\nTwo towels".into()))),
                (1000, Ok(Line::Ready(2, Step::Send(1)))),
            ]
        );
        assert_eq!(here.noted(), [asked(2), FIRST_LINE, answered(Answer::Used)]);
    }

    /// Whoever has it switched off, or says one sentence, starts no second process.
    #[tokio::test(start_paused = true)]
    async fn who_is_never_asked_does_not_touch_its_conversation() {
        let here = World::new([written(&["DONE"])]);
        here.remembered.set(Some(vec!["I take the train".into()]));
        sleep(Duration::from_secs(60)).await;
        assert!(here.noted().is_empty());
        let World { model, claude, .. } = here;
        drop(claude);
        assert_eq!((model.readied.get(), model.turns()), (0, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_claude_that_remembers_hears_only_what_is_new() {
        let mut here = World::new([written(&["NOW 1 open the mail"]), written(&["DONE"])]);
        here.remembered.set(Some(vec!["I take the train".into()]));
        here.says("Open the mail.").await;
        let kept = here.remembered.told().unwrap();
        assert_eq!(
            here.model.prompt(0),
            format!("[remembered] {kept}\n[in front] Mail\ns1: Open the mail.")
        );

        here.entries = vec![Entry::new(1, What::Do("open the mail".into()))];
        here.remembered.set(None);
        assert_eq!(here.says("Thank you.").await, [(800, Ok(Line::Done))]);
        assert_eq!(here.model.prompt(1), "[remembered] nothing any more\ns2: Thank you.");
    }

    #[tokio::test(start_paused = true)]
    async fn it_is_asked_only_when_something_is_new() {
        let mut here = World::new([written(&["DONE"])]);
        here.claude.warm().await;
        assert_eq!((here.model.readied.get(), here.model.turns()), (1, 0));
        assert_eq!(here.hears().next().await, None, "nobody has said anything");

        here.says("Good morning.").await;
        here.noted();
        here.front.app = "Notes".into();
        assert_eq!(here.hears().next().await, None);
        assert_eq!((here.model.turns(), here.noted()), (1, vec![]));
    }

    #[tokio::test(start_paused = true)]
    async fn who_takes_too_long_for_a_line_is_late() {
        let mail = "NOW 1 open the mail\n";
        let slow = |pieces: &[&str], before_first, between| Reply {
            before_first,
            between,
            ..written(pieces)
        };
        let two = Duration::from_secs(2);
        for (reply, starts, came, noted) in [
            (
                slow(&[mail], LATE, BETWEEN),
                0,
                vec![(6000, Err(Lost::Late))],
                vec![asked(1), answered(Answer::ThrownAway)],
            ),
            // The second line does not come in time.
            (
                slow(&[mail, "DONE"], FIRST, LATE),
                0,
                vec![(800, Ok(now(1, "open the mail"))), (6800, Err(Lost::Late))],
                vec![asked(1), FIRST_LINE, answered(Answer::Used)],
            ),
            // It writes and writes, and no line comes of it.
            (
                slow(&["NOW ", "1 ", "open ", "the ", "mail\n"], two, two),
                0,
                vec![(6000, Err(Lost::Late))],
                vec![asked(1), answered(Answer::ThrownAway)],
            ),
            // The process has to start first.
            (
                slow(&[mail], Duration::from_secs(3), BETWEEN),
                4,
                vec![(6000, Err(Lost::Late))],
                vec![asked(1), answered(Answer::ThrownAway)],
            ),
            (slow(&[mail], FIRST, BETWEEN), 9, vec![(6000, Err(Lost::Late))], vec![]),
        ] {
            let mut here = World::new([reply]);
            here.model
                .starts
                .set(Some(Instant::now() + Duration::from_secs(starts)));
            assert_eq!(here.says("Open the mail.").await, came);
            assert_eq!(here.noted(), noted);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn after_an_error_the_next_question_tells_all_of_it_again() {
        let gone = || ModelError::network("the connection was lost");
        let mail = || (900, Ok(now(1, "open the mail")));
        for (pieces, came, how) in [
            (
                vec![],
                vec![(800, Err(Lost::Gone(gone())))],
                vec![answered(Answer::Failed)],
            ),
            (
                vec!["NOW 1 open", " the mail\nNOW 2 op"],
                vec![mail(), (1000, Err(Lost::Gone(gone())))],
                vec![FIRST_LINE, answered(Answer::Used)],
            ),
        ] {
            let broken = Reply {
                error: Some(gone()),
                ..written(&pieces)
            };
            let mut here = World::new([broken, written(&["DONE"])]);
            assert_eq!(here.says("Open the mail.").await, came);
            let noted = here.noted();
            assert_eq!((noted[0], &noted[1..]), (asked(1), &how[..]));

            // Another process has taken its place.
            here.model.forgot.set(true);
            here.entries = vec![Entry::new(1, What::Do("open the mail".into()))];
            here.says("And the notes.").await;
            assert_eq!(
                here.model.prompt(1),
                "[in front] Mail\n[list] 1 open the mail\ns1: Open the mail.\ns2: And the notes."
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn what_nobody_can_read_is_asked_for_once_more() {
        let (long, cut) = ("x".repeat(500), "x".repeat(LONGEST));
        for (first, told) in [
            (
                "Sure, I open it.\n```\nGO 4\n```",
                "[not taken] Sure, I open it.: it is none of the lines\n[not taken] GO 4: it is none of the lines",
            ),
            ("", "[not taken] nothing came"),
            ("```\n\n```", "[not taken] nothing came"),
            (&long, &format!("[not taken] {cut}: it is none of the lines")),
        ] {
            let mut here = World::new([
                written(&[first]),
                written(&["NOW 1 open the mail\nDONE"]),
                written(&["DONE"]),
            ]);
            let came = here.says("Open the mail.").await;
            assert_eq!(came, [(1600, Ok(now(1, "open the mail"))), (1600, Ok(Line::Done))]);
            assert_eq!(here.model.prompt(1), told);
            let noted = [
                asked(1),
                answered(Answer::Failed),
                asked(0),
                FIRST_LINE,
                answered(Answer::Used),
            ];
            assert_eq!(here.noted(), noted);
            here.says("Thank you.").await;
            assert_eq!(here.model.prompt(2), "s2: Thank you.");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_that_nobody_can_read_twice_is_none() {
        for (second, how) in [
            ("I did.", Answer::Failed),
            ("", Answer::Failed),
            ("DONE\nI did.", Answer::Used),
        ] {
            let mut here = World::new([written(&["NOW 1 open the mail\nSure."]), written(&[second])]);
            let came = here.says("Open the mail.").await;
            assert_eq!(came.first(), Some(&(800, Ok(now(1, "open the mail")))));
            assert_eq!(came.last(), Some(&(1600, unreadable())));
            assert_eq!(here.model.turns(), 2);
            let noted = here.noted();
            assert_eq!(noted[..3], [asked(1), FIRST_LINE, answered(Answer::Used)]);
            assert_eq!((noted[3], noted.last()), (asked(0), Some(&answered(how))));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn when_it_forgot_before_the_second_try_it_hears_all_of_it() {
        let mut here = World::new([written(&["Sure."]), written(&["DONE"])]);
        here.sentences = vec![sentence(1, "Good morning.")];
        let model = here.model.clone();
        let mut answer = here.hears();
        // While it writes its first answer.
        assert!(timeout(BETWEEN, answer.next()).await.is_err());
        model.forgot.set(true);
        assert_eq!(answer.next().await, Some(Ok(Line::Done)));
        assert_eq!(model.prompt(1), "[in front] Mail\ns1: Good morning.");
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_that_is_dropped_is_noted_once_and_its_question_is_known() {
        for (waits, came, noted) in [
            (
                LATE,
                Some(now(1, "open the mail")),
                vec![asked(1), FIRST_LINE, answered(Answer::Used)],
            ),
            (BETWEEN, None, vec![asked(1), answered(Answer::ThrownAway)]),
        ] {
            let mut here = World::new([
                written(&["NOW 1 open the mail\n", "NOW 2 open the notes"]),
                written(&["DONE"]),
            ]);
            here.sentences = vec![sentence(1, "Open the mail and the notes.")];
            let first = timeout(waits, here.hears().next()).await;
            assert_eq!(first.ok().flatten(), came.map(Ok));
            assert_eq!(here.noted(), noted);
            here.says("That is all.").await;
            assert_eq!(here.model.prompt(1), "s2: That is all.");
        }
    }

    /// What the scripted one cannot be: it does not start, or all that it writes ends
    /// at the token limit.
    struct Broken {
        starts: Result<bool, ModelError>,
        writes: &'static str,
    }

    impl Conversation for Broken {
        fn name(&self) -> &str {
            "fake:broken"
        }

        fn ready(&mut self) -> LocalBoxFuture<'_, Result<bool, ModelError>> {
            Box::pin(ready(self.starts.clone()))
        }

        fn ask<'a>(
            &'a mut self,
            _: &'a str,
            _: &'a [Rc<Frame>],
            timing: &'a StreamTiming,
        ) -> LocalBoxStream<'a, Result<String, ModelError>> {
            timing.truncated.set(true);
            Box::pin(iter([Ok(self.writes.to_owned())]))
        }
    }

    async fn answer_of(broken: Broken) -> Vec<Result<Line, Lost>> {
        let mut claude = director(Box::new(broken), Rc::new(NoNotes), Remembered::default());
        let (front, sentences) = (front(), [sentence(1, "Open the mail.")]);
        let now = Now {
            front: &front,
            entries: &[],
            sentences: &sentences,
            refused: &[],
            finished: false,
        };
        claude.warm().await;
        claude.hears(now).collect().await
    }

    #[tokio::test(start_paused = true)]
    async fn the_line_at_which_it_was_cut_off_counts_for_nothing() {
        for writes in [
            "NOW 1 open the mail\nREADY 2 delete the",
            // Not even the first of the two that it stands for.
            "NOW 1 open the mail\nADD 3 s1 \"Milk\"",
            "NOW 1 open the mail\n",
        ] {
            let cut_off = Broken {
                starts: Ok(false),
                writes,
            };
            let mail = || Ok(now(1, "open the mail"));
            assert_eq!(answer_of(cut_off).await, [mail(), mail(), unreadable()]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn when_it_cannot_start_it_is_gone() {
        let why = ModelError::other("no such program");
        let broken = Broken {
            starts: Err(why.clone()),
            writes: "DONE",
        };
        assert_eq!(answer_of(broken).await, [Err(Lost::Gone(why))]);
    }
}
