//! Who is told what: those who count, the scouts, and those who follow all of it.

use std::rc::Weak;

use dardo_gate::early::of_words;
use dardo_kernel::noted::Kept;
use dardo_undo::{Became, Stays, Taken, Thing};

use super::*;
use crate::quest::{Finding, Within};

/// Scouts that find nothing, once the test lets them come back.
#[derive(Default)]
struct Pool {
    wanted: RefCell<Vec<Vec<Quest>>>,
    is_back: Cell<bool>,
    news: Notify,
}

impl Pool {
    fn comes_back(&self) {
        self.is_back.set(true);
        self.news.notify_one();
    }
}

impl Scouts for Pool {
    fn wants(&self, all: &[Quest]) {
        self.wanted.borrow_mut().push(all.to_vec());
    }

    fn found(&self, _: &Quest) -> Option<Finding> {
        self.is_back.get().then(|| Finding::Nothing("no page has it".into()))
    }

    fn changed(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(self.news.notified())
    }
}

fn all_of(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

/// An order of one sentence, of which one line ran.
fn an_order(keeper: &Keeper, number: u64, line: u64) {
    keeper.hears(sentence(number, "Open the mail."));
    let id = keeper.goes_whole("Open the mail.".into()).id;
    keeper.did(id, Did { line, on: None });
    keeper.ends(id, done());
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn those_who_count_hear_of_a_whole_order_from_its_first_sentence_on() {
    let notes = Rc::new(Kept::default());
    let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), notes.clone(), allows);
    let told = || -> Vec<Noted> { notes.take().into_iter().map(|(_, what)| what).collect() };
    let now = Instant::now();
    let said = |number, letters| Noted::Sentence {
        number,
        letters,
        began: now,
        ended: now,
        goes_on: false,
        replaces: 0,
    };
    let is = |id, state| Noted::Entry {
        id,
        state,
        from: Some(2),
    };
    let held = |id, why| Noted::Held { id, why };

    keeper.talks();
    keeper.hears(sentence(1, "Open the mail."));
    keeper.stands(1);
    keeper.hears(sentence(2, "Write to Ana, and send it."));
    assert_eq!(told(), [said(1, 14), Noted::Stands(1), said(2, 26)]);

    let lines = [
        Line::Now(1, step("open the mail")),
        Line::Text(2, "Ana".into()),
        Line::Ready(3, Step::Send(2)),
        Line::Now(4, step("delete the last one")),
    ];
    answers(&keeper, lines);
    let written = [
        is(1, "now"),
        is(2, "now"),
        is(3, "ready"),
        held(3, "said_so"),
        is(4, "ready"),
        held(4, "deletes"),
    ];
    assert_eq!(told(), written);

    keeper.next(FIRST).await;
    keeper.did(1, Did { line: 7, on: None });
    keeper.ends(1, Ended::Waits(Hold::Front));
    assert_eq!(told(), [is(1, "taken"), is(1, "ready"), held(1, "front")]);

    // They have finished, and then make a sound.
    keeper.finishes();
    keeper.talks();
    keeper.finishes();
    assert_eq!(told(), [Noted::Finished, Noted::GoesOn, Noted::Finished]);

    assert_eq!(ids(&keeper.next(FIRST).await), [1, 2, 4]);
    let taken = [is(1, "taken"), is(2, "taken"), is(3, "taken"), is(4, "taken")];
    assert_eq!(told(), taken);
    [1, 2, 4].into_iter().for_each(|id| keeper.ends(id, done()));
    let ended = [
        is(1, "done"),
        is(2, "done"),
        is(3, "done"),
        Noted::Sent(2),
        is(4, "done"),
    ];
    assert_eq!(told(), ended, "and that was all of it");
    assert!(!keeper.is_open());

    // One of them they want back.
    keeper.takes_back(Which::This(1));
    keeper.next(FIRST).await;
    let became = |lines, what, became| Taken { lines, what, became };
    let taken = vec![
        became(vec![9, 7], Thing::Front, Became::Back),
        became(vec![8], Thing::Field, Became::Yours),
        // The last line had changed two things.
        became(vec![9], Thing::Switch, Became::Stuck(Stays::IsGone)),
    ];
    keeper.ends(1, Ended::Undone(taken));
    let back = Noted::Undone {
        id: 1,
        back: 2,
        stuck: 1,
    };
    assert_eq!(told(), [is(1, "undoing"), is(1, "undone"), back]);
}

/// All of it goes to one hand in the same moment, so nobody hears that it was free.
#[tokio::test(flavor = "local", start_paused = true)]
async fn an_entry_is_told_once_for_each_change() {
    let notes = Rc::new(Kept::default());
    let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), notes.clone(), allows);
    keeper.hears(Sentence {
        goes_on: Some(" ".into()),
        replaces: vec![1, 2],
        ..sentence(3, "Open the mail.")
    });
    keeper.goes_whole("Open the mail.".into());
    let told: Vec<Noted> = notes.take().into_iter().map(|(_, what)| what).collect();
    let is_whole = matches!(
        told[0],
        Noted::Sentence {
            goes_on: true,
            replaces: 2,
            ..
        }
    );
    let entry = Noted::Entry {
        id: 1,
        state: "taken",
        from: Some(3),
    };
    assert!(is_whole && told[1..] == [entry, Noted::Finished], "{told:?}");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn the_scouts_hear_once_what_is_wanted_and_what_they_find_reaches_its_entry() {
    let pool = Rc::new(Pool::default());
    let helpers = Helpers {
        scouts: true,
        ..Helpers::default()
    };
    let keeper = Keeper::new(helpers, pool.clone(), Rc::new(NoNotes), allows);
    let quest = Quest {
        asks: "when does the museum close".into(),
        within: Within::Web,
    };
    keeper.hears(sentence(1, "When does the museum close?"));
    keeper.hears(sentence(2, "And open the map."));
    let lines = [Line::Find(1, quest.clone()), Line::Now(2, step("open the map"))];
    answers(&keeper, lines);
    assert_eq!(ids(&keeper.next(FIRST).await), [2], "a scout looks it up");
    keeper.ends(2, done());
    assert_eq!(pool.wanted.take(), [vec![quest.clone()]]);

    let scouts = async {
        sleep(seconds(4.0)).await;
        pool.comes_back();
    };
    let (given, ()) = join(keeper.next(FIRST), scouts).await;
    let on_the_screen = What::Find(quest.clone());
    assert_eq!((given[0].id, &given[0].what), (1, &on_the_screen));
    assert_eq!(pool.wanted.take(), [Vec::<Quest>::new()]);

    // They know it by now, so nobody goes out, and nobody comes back with it.
    keeper.hears(sentence(3, "Look once more when it closes."));
    answers(&keeper, [Line::Find(3, quest)]);
    keeper.ends(1, done());
    assert_eq!(ids(&keeper.next(FIRST).await), [3]);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn an_order_can_go_back_for_ten_minutes_or_until_the_next_is_over() {
    let keeper = heard(&[]);
    let (mut events, start) = (keeper.follow(), Instant::now());
    let orders = async {
        an_order(&keeper, 1, 7);
        sleep(seconds(5.0 * 60.0)).await;
        an_order(&keeper, 2, 8);
    };
    let forgotten = async {
        let mut all = vec![];
        while all.len() < 2 {
            if let Some(Event::Forgotten(lines)) = events.recv().await {
                all.push((start.elapsed().as_secs() / 60, lines));
            }
        }
        all
    };
    let ((), forgotten) = join(orders, forgotten).await;
    assert_eq!(forgotten, [(5, vec![7]), (15, vec![8])]);
    keeper.takes_back(Which::All);
    assert!(!keeper.is_open() && keeper.shown().is_empty(), "nothing of it is there");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_follows_hears_all_from_then_on_in_its_order() {
    let keeper = heard(&["Open the mail."]);
    let (mut first, gone) = (keeper.follow(), keeper.follow());
    let id = keeper.goes_whole("Open the mail.".into()).id;
    drop(gone);
    keeper.did(id, Did { line: 7, on: None });
    let mut second = keeper.follow();
    keeper.ends(id, done());
    let all = [
        Event::Added(1),
        Event::Is(1),
        Event::Finished,
        Event::Ran(1, 7),
        Event::Is(1),
        Event::Over(1),
    ];
    assert_eq!(all_of(&mut first), all);
    assert_eq!(all_of(&mut second), all[4..]);
}

/// It looks at the list as soon as it hears something, and stops all of it.
#[derive(Default)]
struct Meddles(RefCell<Weak<Keeper>>);

impl Notes for Meddles {
    fn note(&self, _: Noted) {
        if let Some(keeper) = self.0.borrow().upgrade()
            && !keeper.shown().is_empty()
        {
            keeper.stops();
        }
    }
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn whoever_is_told_finds_the_list_free() {
    let meddles = Rc::new(Meddles::default());
    let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), meddles.clone(), allows);
    meddles.0.replace(Rc::downgrade(&keeper));
    keeper.hears(sentence(1, "Open the mail."));
    let id = keeper.goes_whole("Open the mail.".into()).id;
    assert!(!keeper.is_open(), "it was stopped at once");
    keeper.ends(id, Ended::GivesBack);
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn nothing_goes_on_once_nobody_has_the_keeper() {
    let pool = Rc::new(Pool::default());
    let keeper = Keeper::new(Helpers::default(), pool.clone(), Rc::new(NoNotes), of_words);
    let mut events = keeper.follow();
    an_order(&keeper, 1, 7);
    let hand: Rc<dyn Work> = keeper.clone();
    drop(keeper);
    sleep(seconds(1.0)).await;
    assert_eq!(all_of(&mut events).last(), Some(&Event::Over(1)));
    assert!(!events.is_closed(), "a hand still has it");
    drop(hand);
    sleep(seconds(1.0)).await;
    assert!(events.recv().await.is_none());
    assert_eq!(Rc::strong_count(&pool), 1, "nobody waits for the scouts any more");
}
