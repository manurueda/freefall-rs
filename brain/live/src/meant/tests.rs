use std::cell::Cell;
use std::sync::LazyLock;

use dardo_list::List;

use super::*;

/// Everything here happens at one moment.
static NOW: LazyLock<Instant> = LazyLock::new(Instant::now);
const AT: [At; 3] = [At::Rest, At::Work, At::Trial];
const NOTHING: (Goes, Asks) = (Goes::On, Asks::Not);
const ASKS: (Goes, Asks) = (Goes::On, Asks::Now);

/// They went on after it in the same breath.
fn goes(number: u64, words: &str) -> Sentence {
    Sentence {
        number,
        words: words.into(),
        goes_on: None,
        replaces: vec![],
        began: *NOW,
        ended: *NOW,
        may_change: false,
    }
}

/// It ends with a pause.
fn ends(number: u64, words: &str) -> Sentence {
    let mut sentence = goes(number, words);
    sentence.may_change = true;
    sentence
}

fn instead(number: u64, words: &str, of: &[u64]) -> Sentence {
    let mut sentence = goes(number, words);
    sentence.replaces = of.to_vec();
    sentence
}

/// The first one of an order.
fn pause(are: Are, at: At) -> Pause {
    Pause {
        are,
        at,
        is_for_the_hand: false,
        may_go_whole: true,
        has_heard: false,
        quiet_since: *NOW,
    }
}

fn stops(at: At) -> (Goes, Asks) {
    let hand = if at == At::Rest { Goes::On } else { Goes::Stops };
    (hand, Asks::Not)
}

/// They talk, and a list hears what is for it.
#[derive(Default)]
struct Talk {
    meant: Meant,
    list: List,
}

impl Talk {
    /// What follows for the others. The list hears nothing twice, and nothing about what it does not have.
    fn after(&mut self, what: impl FnOnce(&mut Meant) -> Then) -> (Goes, Asks) {
        let then = what(&mut self.meant);
        for tell in then.list {
            let has = |number: &u64| self.list.heard().iter().any(|it| it.number == *number);
            match tell {
                Tell::Hears(it) if !has(&it.number) && it.replaces.iter().all(has) => drop(self.list.hears(it)),
                Tell::Stands(number) if has(&number) => self.list.stands(number),
                Tell::LeavesOut(number) if has(&number) => drop(self.list.leaves_out(number)),
                tell => panic!("{tell:?}"),
            }
        }
        (then.hand, then.asks)
    }

    /// All that in one breath, and a pause. The last sentence comes right in front of it, or late: when they have
    /// finished. What follows from the pause and from that sentence.
    fn says(&mut self, said: &[&str], waits: bool, pause: Pause, is_late: bool) -> [(Goes, Asks); 2] {
        self.after(Meant::talks);
        let last = said.len() - 1;
        for (number, words) in (1..).zip(&said[..last]) {
            assert_eq!(self.after(|it| it.hears(goes(number, words), waits)), NOTHING);
        }
        let (number, words) = (said.len() as u64, said[last]);
        if is_late {
            let first = self.after(|it| it.pauses(pause));
            return [first, self.after(|it| it.hears(goes(number, words), waits))];
        }
        let sentence = self.after(|it| it.hears(ends(number, words), waits));
        [self.after(|it| it.pauses(pause)), sentence]
    }
}

#[test]
fn what_follows_from_words_is_the_first_row_that_fits() {
    let in_a_moment = Asks::At(*NOW + Duration::from_millis(300));
    for (is_for_the_hand, may_go_whole, has_heard, may_change, hand, asks) in [
        (true, false, true, false, Goes::Listens, Asks::Now),
        (true, true, true, false, Goes::Listens, Asks::Now),
        (false, false, false, true, Goes::On, Asks::Not),
        (false, false, true, true, Goes::On, Asks::Not),
        (false, true, false, false, Goes::On, Asks::Now),
        (false, true, true, true, Goes::On, Asks::Now),
        (false, true, true, false, Goes::On, in_a_moment),
    ] {
        for at in AT {
            let (mut meant, mut sentence) = (Meant::default(), goes(1, "Open the mail."));
            sentence.may_change = may_change;
            assert_eq!(meant.talks(), Then::default());
            assert_eq!(meant.hears(sentence.clone(), false).list, [Tell::Hears(sentence)]);
            let mut pause = pause(Are::Words, at);
            (pause.is_for_the_hand, pause.may_go_whole, pause.has_heard) = (is_for_the_hand, may_go_whole, has_heard);
            let list = vec![];
            assert_eq!(meant.pauses(pause), Then { list, hand, asks }, "{at:?}");
        }
    }
}

/// The list has one of two sentences, and nobody knows yet what the other one is.
#[test]
fn each_kind_of_words_goes_its_way_whatever_is_at_work() {
    let murmur = ends(2, "Mm-hmm.");
    let hears = || vec![Tell::Hears(murmur.clone())];
    for at in AT {
        for (are, list, (hand, asks), end) in [
            (Are::Nothing, vec![Tell::LeavesOut(1)], NOTHING, End::Counts),
            (Are::Mute, vec![Tell::LeavesOut(1)], NOTHING, End::Counts),
            (Are::Stop, vec![], stops(at), End::Stops),
            (Are::Words, hears(), ASKS, End::Counts),
        ] {
            let mut meant = Meant::default();
            meant.talks();
            meant.hears(goes(1, "Open the mail."), false);
            assert_eq!(meant.hears(murmur.clone(), false), Then::default());
            let then = meant.pauses(pause(are, at));
            assert_eq!(then, Then { list, hand, asks }, "{are:?}, {at:?}");
            assert_eq!(meant.finishes(), end, "{are:?}, {at:?}");
            assert_eq!(meant.talks(), Then::default(), "nothing of it is left");
        }
    }
}

#[test]
fn the_list_hears_at_once_what_is_clear_and_all_of_it_in_its_order() {
    let mut talk = Talk::default();
    talk.after(Meant::talks);
    for (number, words, all) in [
        (1, "Abre el correo.", "Abre el correo."),
        (2, "Mm-hmm.", "Abre el correo."),
        (3, "Und antworte Ana.", "Abre el correo. Mm-hmm. Und antworte Ana."),
        (4, "Stop.", "Abre el correo. Mm-hmm. Und antworte Ana."),
    ] {
        assert_eq!(talk.after(|it| it.hears(goes(number, words), false)), NOTHING);
        assert_eq!(talk.list.said(), all);
    }
}

#[test]
fn a_stop_is_one_when_they_say_nothing_more() {
    for (stop, rest, all) in [
        ("Stop.", "the music.", "Stop the music."),
        ("Para.", "la música.", "Para la música."),
        ("Stopp!", "die Musik.", "Stopp die Musik."),
    ] {
        for at in AT {
            let mut talk = Talk::default();
            let follows = talk.says(&[stop], false, pause(Are::Stop, at), false);
            assert_eq!((follows, talk.list.said()), ([stops(at), NOTHING], String::new()));
            assert_eq!(talk.meant.finishes(), End::Stops);

            talk.says(&[stop], false, pause(Are::Stop, at), false);
            assert_eq!(talk.after(Meant::talks), NOTHING);
            assert_eq!(talk.list.said(), stop);
            let mut rest = ends(2, rest);
            rest.goes_on = Some(" ".into());
            assert_eq!(talk.after(|it| it.hears(rest, false)), NOTHING);
            assert_eq!(talk.after(|it| it.pauses(pause(Are::Words, at))), ASKS);
            assert_eq!((talk.list.said().as_str(), talk.meant.finishes()), (all, End::Counts));
        }
    }
}

/// The ears may keep one word alone until they have finished. That is late, too.
#[test]
fn a_stop_as_the_last_sentence_counts_while_something_is_at_work() {
    for said in [
        ["And then open the mail.", "No.", "Stop."],
        ["Abre el correo.", "Contesta a Ana.", "¡Para ya!"],
        ["Öffne die Mail.", "Antworte Ana.", "Hör auf!"],
    ] {
        for (at, is_late) in AT.into_iter().flat_map(|at| [(at, false), (at, true)]) {
            let mut talk = Talk::default();
            let follows = talk.says(&said, false, pause(Are::Words, at), is_late);
            let (then, listed, end) = match at {
                At::Rest => (ASKS, 3, End::Counts),
                At::Work | At::Trial => (stops(at), 2, End::Stops),
            };
            assert!(follows.contains(&then), "{at:?}, {is_late}: {follows:?}");
            assert_eq!(talk.list.said(), said[..listed].join(" "));
            assert_eq!(talk.meant.finishes(), end);
        }
    }
}

#[test]
fn a_stop_that_they_end_with_counts_however_it_came() {
    let work = || pause(Are::Words, At::Work);
    // The words were known only after they had finished, so nothing in them may change.
    let mut talk = Talk::default();
    talk.after(Meant::talks);
    for (number, words) in [(1, "Open the mail."), (2, "Stop.")] {
        talk.after(|it| it.hears(goes(number, words), false));
    }
    assert_eq!(talk.after(|it| it.pauses(work())), ASKS);
    assert_eq!(talk.meant.finishes(), End::Stops);

    // They coughed after it.
    let mut talk = Talk::default();
    talk.says(&["Abre el correo.", "Para ya."], false, work(), false);
    talk.after(Meant::talks);
    assert_eq!(talk.after(|it| it.pauses(work())), ASKS);
    assert_eq!(talk.meant.finishes(), End::Stops);
}

/// In Spanish it is "stop, Dardo", too, and that would lose the question.
#[test]
fn para_dardo_belongs_to_a_question_of_which_nothing_came_yet() {
    for (words, at, end) in [
        ("Para Dardo.", At::Rest, End::Counts),
        ("Para Dardo.", At::Trial, End::Counts),
        ("Para, Dardo.", At::Trial, End::Stops),
        ("Para Dardo.", At::Work, End::Stops),
    ] {
        for is_late in [false, true] {
            let mut talk = Talk::default();
            talk.says(&["Busca un tren.", words], false, pause(Are::Words, at), is_late);
            assert_eq!(talk.meant.finishes(), end, "{words}, {at:?}");
        }
    }
}

#[test]
fn while_a_line_waits_the_pause_says_for_whom_it_was() {
    let listens = (Goes::Listens, Asks::Now);
    for (said, are, then, all) in [
        (&["Yes."][..], Are::Nothing, NOTHING, ""),
        (&["Sí, envíalo."], Are::Nothing, NOTHING, ""),
        (&["No, to Ana."], Are::Words, listens, "No, to Ana."),
        (&["Nein.", "An Ana."], Are::Words, listens, "Nein. An Ana."),
    ] {
        for is_late in [false, true] {
            let mut pause = pause(are, At::Work);
            pause.is_for_the_hand = are == Are::Words;
            let mut talk = Talk::default();
            assert_eq!(talk.says(said, true, pause, is_late), [then, NOTHING], "{said:?}");
            assert_eq!((talk.list.said().as_str(), talk.meant.finishes()), (all, End::Counts));
        }
    }
}

#[test]
fn a_noise_and_a_mute_in_an_order_are_for_nobody() {
    for (said, are) in [
        (&["Mm-hmm."][..], Are::Nothing),
        (&["¡Ajá!"], Are::Nothing),
        (&["Mute."], Are::Mute),
        (&["Deja de escuchar."], Are::Mute),
        // The list has the first one already.
        (&["Und", "mhm."], Are::Nothing),
        (&["Und", "Mikrofon aus!"], Are::Mute),
    ] {
        for is_late in [false, true] {
            let mut talk = Talk::default();
            talk.list.hears(goes(9, "Open the mail."));
            let follows = talk.says(said, false, pause(are, At::Work), is_late);
            assert_eq!(follows, [NOTHING, NOTHING], "{said:?}");
            assert_eq!(talk.list.said(), "Open the mail.");
            assert_eq!(talk.meant.finishes(), End::Counts);
        }
    }
    // A cough has no words at all.
    let mut meant = Meant::default();
    meant.talks();
    assert_eq!(meant.pauses(pause(Are::Nothing, At::Work)), Then::default());
}

/// What the list has right after it, and what comes once a pause has said that all of it is words.
#[test]
fn a_correction_stands_where_the_others_stood() {
    for (said, words, of, at_once, later) in [
        // The list has them.
        (&["Rufe.", "Pen it."][..], "Open it.", &[2][..], "Rufe. Open it.", ""),
        (&["Ruhe.", "Open it."], "Rufe.", &[1], "Rufe. Open it.", ""),
        (&["Abre", "eso."], "Ábrelo.", &[1, 2], "Ábrelo.", ""),
        // They are held, or one of them is.
        (&["Stop."], "Shop.", &[1], "Shop.", ""),
        (&["Mm-hmm.", "Stop."], "Ábrelo.", &[1], "Ábrelo.", " Stop."),
        (&["Open it.", "Stop."], "Open a shop.", &[1, 2], "Open a shop.", ""),
        // Into a stop.
        (&["Open it.", "Shop."], "Stop.", &[2], "Open it.", " Stop."),
        (&["Open it.", "Shop."], "Stop.", &[1, 2], "", "Stop."),
        // That is none alone: they have said more after it.
        (&["Shop.", "Open it."], "Stop.", &[1], "Stop. Open it.", ""),
        // They were never said.
        (&["Open it.", "Hello."], "", &[2], "Open it.", ""),
        (&["Open it.", "Stop."], "", &[2], "Open it.", ""),
    ] {
        let mut talk = Talk::default();
        talk.after(Meant::talks);
        for (number, words) in (1..).zip(said) {
            talk.after(|it| it.hears(goes(number, words), false));
        }
        assert_eq!(talk.after(|it| it.hears(instead(3, words, of), false)), NOTHING);
        assert_eq!(talk.list.said(), at_once, "{said:?}, {words}");
        talk.after(|it| it.pauses(pause(Are::Words, At::Rest)));
        assert_eq!(talk.list.said(), format!("{at_once}{later}"), "{said:?}, {words}");
    }
}

#[test]
fn a_correction_names_only_what_the_list_has() {
    let mut meant = Meant::default();
    meant.talks();
    meant.hears(goes(1, "Open it."), false);
    meant.hears(goes(2, "Stop."), false);
    let hears = |number, words, of: &[u64]| vec![Tell::Hears(instead(number, words, of))];
    for (sentence, waits, told) in [
        // It has the first of these two, so it hears that also while a line waits.
        (instead(3, "Open shop.", &[1, 2]), true, hears(3, "Open shop.", &[1])),
        (instead(4, "Stop.", &[3]), false, vec![Tell::LeavesOut(3)]),
        (instead(5, "Shop.", &[4]), false, hears(5, "Shop.", &[])),
        (instead(6, "", &[4]), false, vec![]),
        (instead(7, "", &[5]), false, hears(7, "", &[5])),
        (instead(8, "Ábrelo.", &[5]), false, hears(8, "Ábrelo.", &[])),
    ] {
        assert_eq!(meant.hears(sentence, waits).list, told);
    }
}

#[test]
fn in_the_middle_of_a_sentence_the_model_waits_a_moment() {
    let middle = || {
        let mut talk = Talk::default();
        talk.says(&["Busca un tren."], false, pause(Are::Words, At::Rest), false);
        talk.after(Meant::talks);
        let mut pause = pause(Are::Words, At::Rest);
        pause.has_heard = true;
        let in_a_moment = (Goes::On, Asks::At(*NOW + FOR_THE_REST));
        assert_eq!(talk.after(|it| it.pauses(pause)), in_a_moment, "none ended since");
        talk
    };
    let late: fn(&mut Meant) -> Then = |it| it.hears(ends(2, "To platform 9."), false);
    for (what, then) in [
        (late, ASKS),
        (|it| it.is_quiet(true), ASKS),
        (|it| it.is_quiet(false), NOTHING),
        // They talk on.
        (Meant::talks, NOTHING),
    ] {
        let mut talk = middle();
        assert_eq!(talk.after(what), then);
        assert_eq!(talk.after(|it| it.is_quiet(true)), NOTHING, "once is enough");
        assert_eq!(talk.after(|it| it.hears(ends(3, "Um neun."), false)), NOTHING);
        assert_eq!(talk.meant.finishes(), End::Counts);
    }
    let mut talk = middle();
    assert_eq!((talk.meant.finishes(), talk.meant.finishes()), (End::Asks, End::Counts));
}

#[test]
fn one_that_stands_before_the_list_hears_it_comes_as_one_that_stays() {
    let mut meant = Meant::default();
    meant.talks();
    meant.hears(ends(1, "Open the mail."), false);
    assert_eq!(meant.hears(ends(2, "No, to Ana."), true), Then::default());
    for (number, told) in [(1, vec![Tell::Stands(1)]), (2, vec![]), (3, vec![])] {
        assert_eq!(meant.stands(number).list, told);
    }
    let then = meant.pauses(pause(Are::Words, At::Work));
    assert_eq!(then.list, [Tell::Hears(goes(2, "No, to Ana."))]);
}

#[test]
fn nothing_comes_of_what_is_forgotten() {
    let mut meant = Meant::default();
    meant.talks();
    meant.hears(goes(1, "Open the mail."), false);
    meant.hears(ends(2, "Stop."), false);
    meant.pauses(pause(Are::Stop, At::Work));
    meant.forgets();
    assert_eq!((meant.stands(1), meant.finishes()), (Then::default(), End::Counts));
    assert_eq!(meant.talks(), Then::default());
}

/// Whatever the ears may tell, in the order that they promise.
#[derive(Default)]
struct Chance {
    dice: Cell<u64>,
    talk: Talk,
    /// What the list has to have in the end, and how much of it is from the goes before.
    said: Vec<Sentence>,
    before: usize,
    /// Of the last sentence.
    number: u64,
}

impl Chance {
    /// It falls the same way each time.
    fn roll(&self, below: usize) -> usize {
        let last = self.dice.get();
        let next = last.wrapping_mul(6_364_136_223_846_793_005);
        self.dice.set(next.wrapping_add(1_442_695_040_888_963_407));
        (self.dice.get() >> 33) as usize % below
    }

    /// A new sentence, or one in the place of up to two neighbours. `is_last`: they said nothing after it.
    fn hears(&mut self, is_last: bool, may_change: bool) -> (Goes, Asks) {
        let words = ["Open it.", "Ábrelo.", "Rufe.", "Stop.", "¡Para!", "Mute.", "Mhm.", ""][self.roll(8)];
        let all = self.said.len() - self.before;
        let n = [0, 0, 0, 1, 2][self.roll(5)].min(all);
        let behind = if is_last || n == 0 { 0 } else { self.roll(all - n + 1) };
        let place = self.said.len() - n - behind;
        let of: Vec<u64> = self.said.drain(place..place + n).map(|it| it.number).collect();
        self.number += 1;
        let mut sentence = instead(self.number, words, &of);
        sentence.may_change = may_change;
        if !words.is_empty() {
            self.said.insert(place, sentence.clone());
        }
        let waits = self.roll(4) == 0;
        self.talk.after(|it| it.hears(sentence, waits))
    }

    /// One go. What they had said until a noise, an answer or a mute counts as never said.
    fn go(&mut self) {
        self.before = self.said.len();
        let (asked, is_for_the_model, is_a_stop) = loop {
            assert_eq!(self.talk.after(Meant::talks), NOTHING);
            let stands = self.roll(2) == 0;
            if let Some(last) = self.said[self.before..].last_mut().filter(|_| stands) {
                last.may_change = false;
                let number = last.number;
                assert_eq!(self.talk.after(|it| it.stands(number)), NOTHING);
            }
            for _ in 0..self.roll(4) {
                assert_eq!(self.hears(false, false), NOTHING);
            }

            // The last sentence comes in front of the pause or late, or they are in the middle of it.
            let (is_over, is_late) = [(true, false), (false, true), (false, false)][self.roll(3)];
            if is_over {
                assert_eq!(self.hears(true, true), NOTHING);
            }
            let are = [Are::Nothing, Are::Mute, Are::Stop, Are::Words, Are::Words][self.roll(5)];
            let (at, may_go_whole) = (AT[self.roll(3)], self.roll(4) > 0);
            let mut pause = pause(are, at);
            (pause.is_for_the_hand, pause.may_go_whole) = (self.roll(4) == 0, may_go_whole);
            pause.has_heard = self.roll(4) > 0;
            let is_for_the_model = are == Are::Words && (pause.is_for_the_hand || may_go_whole);
            let mut follows = vec![self.talk.after(|it| it.pauses(pause))];
            // It may be quiet for long enough before that sentence, only after it, or not at all.
            for is_late in [false, is_late, false] {
                if are == Are::Nothing || are == Are::Mute {
                    self.said.truncate(self.before);
                }
                if is_late {
                    let may_change = self.roll(2) == 0;
                    follows.push(self.hears(true, may_change));
                } else if self.roll(2) == 0 {
                    follows.push(self.talk.after(|it| it.is_quiet(may_go_whole)));
                }
            }

            let last = self.said[self.before..].last();
            let last = last.filter(|it| at != At::Rest && (it.words == "Stop." || it.words == "¡Para!"));
            let ends_here = (is_over || is_late) && last.is_some_and(|it| it.number == self.number);
            let is_a_stop = are == Are::Stop || are == Are::Words && ends_here;
            let lets_go = follows.iter().any(|it| it.0 == Goes::Stops);
            assert_eq!(lets_go, is_a_stop && at != At::Rest);
            let asked = follows.iter().filter(|it| it.1 == Asks::Now).count();
            assert!(asked <= 1, "{follows:?}");
            if !is_a_stop {
                let shown = |it: &Sentence| (it.number, it.words.clone(), it.may_change);
                let has: Vec<_> = self.talk.list.heard().iter().map(shown).collect();
                assert_eq!(has, self.said.iter().map(shown).collect::<Vec<_>>());
            }
            if self.roll(3) == 0 {
                // Nothing comes after that one any more, so it is what they end with.
                let is_a_stop = is_a_stop || are == Are::Words && last.is_some();
                break (asked, is_for_the_model, is_a_stop);
            }
        };
        let end = self.talk.meant.finishes();
        if is_a_stop {
            // Nothing of all that is wanted any more, and what they say next is another order.
            assert_eq!(end, End::Stops);
            (self.talk.list, self.said) = Default::default();
        } else {
            let asked = asked + usize::from(end == End::Asks);
            assert_eq!(asked, usize::from(is_for_the_model));
        }
    }
}

#[test]
fn by_chance_the_list_has_what_was_said_and_stands_and_the_model_hears_it_once() {
    let mut chance = Chance::default();
    for _ in 0..1000 {
        chance.go();
    }
}
