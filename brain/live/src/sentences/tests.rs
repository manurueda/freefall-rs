use super::testing::{Dice, Listener, WORDS, bare, shown, written};
use super::*;

/// Somebody who is heard each time that they pause. Moments are in milliseconds.
struct Talk {
    start: Instant,
    talked: Vec<Range<Instant>>,
    sentences: Sentences,
    count: Cell<u64>,
}

impl Talk {
    fn new() -> Talk {
        Talk {
            start: Instant::now(),
            talked: vec![],
            sentences: Sentences::new(Tongue::UNKNOWN),
            count: Cell::new(0),
        }
    }

    fn at(&self, ms: u64) -> Instant {
        self.start + Duration::from_millis(ms)
    }

    /// They talked again, and `all` is what is heard of them since they began.
    fn changes(&mut self, all: &str, talked: Range<u64>) -> Option<Changes> {
        self.talked.push(self.at(talked.start)..self.at(talked.end));
        self.sentences.hears(all, &self.talked)
    }

    /// What is told of it. `pauses`: for so long that its end is told, too.
    fn hears(&mut self, all: &str, talked: Range<u64>, pauses: bool) -> Vec<Heard> {
        let Some(Changes { over, last }) = self.changes(all, talked) else {
            return vec![];
        };
        let mut told = vec![];
        for change in over {
            told.push(self.sentences.tells(change, false, &self.count));
        }
        if let Some((new, _)) = last.filter(|_| pauses) {
            told.push(self.sentences.tells(Change::New(new), true, &self.count));
        }
        told
    }
}

/// What is told of these hearings, one after the other.
fn told(hearings: &[&str]) -> Vec<String> {
    let (mut talk, mut told) = (Talk::new(), vec![]);
    for (n, all) in hearings.iter().enumerate() {
        let from = 1000 * n as u64;
        told.extend(talk.hears(all, from..from + 700, true).iter().map(shown));
    }
    told
}

#[test]
fn a_cut_that_was_told_stays_whatever_marks_come_later() {
    for (hearings, events) in [
        (
            &["Open the mail.", "Open the mail. Find the bill."][..],
            &["1?: Open the mail.", "1 stands", "2?: Find the bill."][..],
        ),
        (
            &["Open the mail.", "open, the MAIL", "Open! The mail?"],
            &["1?: Open the mail."],
        ),
        // The model makes one of two.
        (
            &[
                "Open the mail. Find the bill.",
                "Open the mail, find the bill. Close it all.",
            ],
            &[
                "1: Open the mail.",
                "2?: Find the bill.",
                "2 stands",
                "3?: Close it all.",
            ],
        ),
        // And two of one.
        (
            &[
                "Read the mail and the note.",
                "Read the mail. And the note. Close it all.",
            ],
            &["1?: Read the mail and the note.", "1 stands", "2?: Close it all."],
        ),
    ] {
        assert_eq!(told(hearings), events, "{hearings:?}");
    }
}

#[test]
fn the_rest_of_a_sentence_comes_as_a_piece_of_its_own() {
    for (first, all, rest) in [
        (
            "Open the mail.",
            "Open the mail and find the bill.",
            "2? +\" \": and find the bill.",
        ),
        (
            "The train is late.",
            "The train is late, but it comes.",
            "2? +\", \": but it comes.",
        ),
        (
            "The train is late.",
            "The train is late — but it comes.",
            "2? +\" — \": but it comes.",
        ),
        ("Abre el correo.", "Abre el correo, ¿vale?", "2? +\", \": ¿vale?"),
        ("打开邮件。", "打开邮件，找五月的账单。", "2? +\"，\": 找五月的账单。"),
        ("打开邮件。", "打开邮件和日历。", "2? +\"\": 和日历。"),
        (
            "メールを開いて。",
            "メールを開いて、請求書を探して。",
            "2? +\"、\": 請求書を探して。",
        ),
    ] {
        assert_eq!(told(&[first, all])[1..], ["1 stands", rest]);
    }
    let hearings = ["Open the mail.", "Open the mail and find the bill. Close it all."];
    let events = [
        "1?: Open the mail.",
        "1 stands",
        "2 +\" \": and find the bill.",
        "3?: Close it all.",
    ];
    assert_eq!(told(&hearings), events);
}

#[test]
fn only_words_that_were_heard_wrong_are_replaced() {
    for (hearings, events) in [
        (
            &["Call 5.", "Call 555."][..],
            &["1?: Call 5.", "2? for [1]: Call 555."][..],
        ),
        // Another word in one that stands: the one after it stays.
        (
            &[
                "Open the mill. Find the bill.",
                "Open the mail. Find the bill. Close it all.",
            ],
            &[
                "1: Open the mill.",
                "2?: Find the bill.",
                "3 for [1]: Open the mail.",
                "2 stands",
                "4?: Close it all.",
            ],
        ),
        // Two become one, and one becomes two.
        (
            &["Call the station. Master him.", "Call the stationmaster and ask."],
            &[
                "1: Call the station.",
                "2?: Master him.",
                "3? for [1, 2]: Call the stationmaster and ask.",
            ],
        ),
        (
            &["Read the mail and the note.", "Read the mail. Send the note."],
            &[
                "1?: Read the mail and the note.",
                "2 for [1]: Read the mail.",
                "3?: Send the note.",
            ],
        ),
        // The rest of a sentence, and what it goes on with.
        (
            &[
                "Open the mail.",
                "Open the mail and fine the bill.",
                "Open the mail and find the bill.",
            ],
            &[
                "1?: Open the mail.",
                "1 stands",
                "2? +\" \": and fine the bill.",
                "3? for [2] +\" \": and find the bill.",
            ],
        ),
        (
            &[
                "Open the mill.",
                "Open the mill, and find the bill.",
                "Open the mail, and find the bill.",
            ],
            &[
                "1?: Open the mill.",
                "1 stands",
                "2? +\", \": and find the bill.",
                "3 for [1]: Open the mail",
            ],
        ),
    ] {
        assert_eq!(told(hearings), events, "{hearings:?}");
    }
}

#[test]
fn what_nobody_said_goes_and_what_was_not_heard_comes_in_its_place() {
    for (hearings, events) in [
        // It can still come back, until something follows.
        (
            &[
                "Open the mail. Stop it.",
                "Open the mail.",
                "Open the mail. Close it all.",
            ][..],
            &[
                "1: Open the mail.",
                "2?: Stop it.",
                "3? for [2]",
                "3 stands",
                "4?: Close it all.",
            ][..],
        ),
        (
            &["Open the mail. Stop it.", "Open the mail.", "Open the mail. Stop it."],
            &[
                "1: Open the mail.",
                "2?: Stop it.",
                "3? for [2]",
                "3 stands",
                "4?: Stop it.",
            ],
        ),
        (
            &[
                "Open the mail. Stop it. Find the bill.",
                "Open the mail. Find the bill. Close it all.",
            ],
            &[
                "1: Open the mail.",
                "2: Stop it.",
                "3?: Find the bill.",
                "4 for [2]",
                "3 stands",
                "5?: Close it all.",
            ],
        ),
        (
            &[
                "Open the mail. Find the bill.",
                "Open the mail. Stop it. Find the bill.",
            ],
            &["1: Open the mail.", "2?: Find the bill.", "3: Stop it."],
        ),
        (
            &["Open the mail.", "Please open the mail."],
            &["1?: Open the mail.", "2: Please"],
        ),
        // One word alone is there by chance, but not in the place where it was.
        (
            &[
                "Open the mill. Stop. Go there. Find the bill.",
                "Open the mail. Stop. Find the bill.",
            ],
            &[
                "1: Open the mill.",
                "2: Stop.",
                "3: Go there.",
                "4?: Find the bill.",
                "5 for [1]: Open the mail.",
                "6 for [3]",
            ],
        ),
    ] {
        assert_eq!(told(hearings), events, "{hearings:?}");
    }
}

#[test]
fn a_hearing_without_words_says_nothing() {
    let hearings = ["", "Open the mail.", "", " - ", "Open the mail."];
    assert_eq!(told(&hearings), ["1?: Open the mail."]);
}

#[test]
fn what_is_not_over_is_told_when_it_is() {
    let mut talk = Talk::new();
    let mut told = talk.hears("Open the mail. Find the.", 0..900, false);
    told.extend(talk.hears("Open the mail. Find the bill.", 1000..1500, false));
    told.extend(talk.hears("Open the mail. Find the bill. Close it all.", 1600..2000, true));
    let told: Vec<String> = told.iter().map(shown).collect();
    let events = ["1: Open the mail.", "2: Find the bill.", "3?: Close it all."];
    assert_eq!(told, events);
}

#[test]
fn the_whole_sentence_tells_whether_it_can_be_over_and_not_its_last_piece() {
    let mut talk = Talk::new();
    talk.hears("Open the mail.", 0..900, true);
    let all = "Open the mail, please.";
    let (_, how) = talk.changes(all, 1000..1500).unwrap().last.unwrap();
    assert_eq!(how, ending(all, Tongue::UNKNOWN));
    assert_ne!(how, Ending::OneWord);
    let (_, how) = talk
        .changes("Open the mail. Please.", 1600..1900)
        .unwrap()
        .last
        .unwrap();
    assert_eq!(how, Ending::OneWord);
}

#[test]
fn what_they_say_next_begins_anew_and_the_numbers_go_on() {
    let mut talk = Talk::new();
    talk.hears("Open the mail. Find the bill.", 0..900, true);
    talk.sentences.begins_anew();
    let told = talk.hears("Open the mail.", 2000..2900, true);
    assert_eq!(shown(&told[0]), "3?: Open the mail.");
}

#[test]
fn each_has_the_moments_of_its_first_and_of_its_last_sound() {
    for (hearings, moments) in [
        // They went on after the first one, and not where it ended.
        (
            &[("Open the mail.", 0..600), ("Open the mail. Find the bill.", 900..1500)][..],
            &[(1, 0, 600), (2, 900, 1500)][..],
        ),
        // Without a pause between the two, each has its share.
        (
            &[("Open the mail. Find the bill.", 100..1100)],
            &[(1, 100, 600), (2, 600, 1100)],
        ),
        // The first ended within a hearing: nobody knows more than its share.
        (
            &[
                ("Open the mail. Find the mail.", 0..1100),
                ("Open the mail. Find the mail. Read it to me.", 1500..2000),
            ],
            &[(1, 0, 550), (2, 550, 1100), (3, 1500, 2000)],
        ),
        // What was heard wrong was said when it was, and what follows came later.
        (
            &[
                ("Call 5.", 0..600),
                ("Call 555.", 950..1400),
                ("Call 555. Open the mail.", 1700..2300),
            ],
            &[(1, 0, 600), (2, 0, 600), (3, 1700, 2300)],
        ),
        // They only coughed after it.
        (
            &[
                ("Open the mail.", 0..600),
                ("Open the mail.", 900..950),
                ("Open the mail and close it.", 1300..2000),
            ],
            &[(1, 0, 600), (2, 1300, 2000)],
        ),
    ] {
        let (mut talk, mut told) = (Talk::new(), vec![]);
        for (all, talked) in hearings {
            told.extend(talk.hears(all, talked.clone(), true));
        }
        let ms = |moment: Instant| (moment - talk.start).as_millis();
        let sentences = told.iter().filter_map(|heard| match heard {
            Heard::Sentence(one) => Some((one.number, ms(one.began), ms(one.ended))),
            _ => None,
        });
        assert_eq!(sentences.collect::<Vec<_>>(), moments, "{hearings:?}");
    }
}

/// However it is heard, and however often. Whoever puts the sentences in the order
/// in which they began reads what was heard last.
#[test]
fn what_was_told_and_not_replaced_is_what_was_heard() {
    for seed in 0..3000 {
        let (dice, mut talk, mut listener) = (Dice::new(seed), Talk::new(), Listener::default());
        let (mut said, mut now) = (vec![], 0);
        for _ in 0..8 {
            said.extend((0..dice.roll(7)).map(|_| dice.one_of(&WORDS)));
            let all = written(&said, &dice);
            let from = now + 100 + dice.roll(800);
            now = from + 100 + dice.roll(3000);
            let pauses = dice.roll(4) > 0;
            for heard in talk.hears(&all, from..now, pauses) {
                listener.hears(&heard);
            }
            if pauses {
                assert_eq!(bare(&listener.text()), bare(&all), "talk {seed}: {all}");
            }
        }
    }
}
