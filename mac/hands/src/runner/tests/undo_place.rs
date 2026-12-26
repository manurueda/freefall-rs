//! How far down somebody was in what scrolls is how far down they are again.

use std::slice;
use std::sync::Mutex;

use dardo_undo::{Computer, Look, Stays};

use super::undo_text::{look, on_mac, process, put};
use super::*;
use crate::runner::undo::{One, Same, State};

/// What can be seen of the page or the list, in the window of Notes.
const SEEN: Rect = Rect::new(110.0, 140.0, 380.0, 200.0);
const MIDDLE: Point = Point::new(300.0, 240.0);

/// Of a line of the page. Each begins 50 points below the one before.
const HIGH: f64 = 40.0;
/// The one at the middle, as long as nobody scrolls: from 230 on.
const THIRD: usize = 2;

/// It moves as far as the wheel turns.
struct Page {
    world: World,
    what: Arc<FakeElement>,
    lines: Vec<Arc<FakeElement>>,
    moves: Arc<Moves>,
}

struct Moves {
    sent: FakePoster,
    /// How far down it is.
    down: Mutex<f64>,
    /// How far each turn of the wheel went.
    turns: Mutex<Vec<i32>>,
}

impl Moves {
    /// Where a line is by now that begins at `top`.
    fn place(&self, line: &Arc<FakeElement>, top: f64) {
        let down = |(input, _): (Input, To)| match input {
            Input::Scroll { down, .. } => -down,
            _ => 0,
        };
        let turned: i32 = self.sent.sent().into_iter().map(down).sum();
        if turned != 0 {
            self.turns.lock().unwrap().push(turned);
        }
        let mut gone = self.down.lock().unwrap();
        *gone += f64::from(turned);
        let _ = line.clone().placed(as_chrome_says(top - *gone));
    }
}

/// What is out of view lies as one pixel at the edge, and what begins above it begins
/// there.
fn as_chrome_says(y: f64) -> Rect {
    let line = Rect::new(200.0, y, 250.0, HIGH);
    let edge = if y < SEEN.y { SEEN.y } else { SEEN.bottom() - 1.0 };
    line.common(SEEN).unwrap_or(Rect {
        y: edge,
        h: 1.0,
        ..line
    })
}

fn window(inside: &Arc<FakeElement>) -> Arc<FakeElement> {
    let window = FakeElement::new("AXWindow").placed(Rect::new(100.0, 100.0, 400.0, 300.0));
    window.around(slice::from_ref(inside))
}

fn page() -> Page {
    let world = world();
    let moves = Arc::new(Moves {
        sent: world.sent.clone(),
        down: Mutex::default(),
        turns: Mutex::default(),
    });
    let line = |nth: usize| {
        let (line, top) = (FakeElement::new("AXStaticText").of(NOTES), 130.0 + 50.0 * nth as f64);
        let (moves, me) = (moves.clone(), Arc::downgrade(&line));
        line.doing(&["AXScrollToVisible"]).meanwhile(move || {
            let line = me.upgrade().unwrap();
            moves.place(&line, top);
        })
    };
    let lines: Vec<_> = (0..20).map(line).collect();
    let what = FakeElement::new("AXWebArea").of(NOTES).placed(SEEN).around(&lines);
    world.show(&[window(&what)]);
    Page {
        world,
        what,
        lines,
        moves,
    }
}

fn place_in(world: &World, what: &Arc<FakeElement>) -> One {
    One::Place {
        app: process(world, NOTES),
        what: Same(what.clone()),
        window: None,
    }
}

impl Page {
    fn one(&self) -> One {
        place_in(&self.world, &self.what)
    }

    fn look(&mut self) -> Look<State> {
        let one = self.one();
        look(&mut self.world, &one)
    }

    fn put(&mut self, before: &Look<State>) -> Result<(), Stays> {
        let one = self.one();
        put(&mut self.world, &one, before)
    }

    /// Somebody scrolls so far down.
    fn goes(&self, down: f64) {
        *self.moves.down.lock().unwrap() += down;
    }

    /// Since the last time somebody asked.
    fn turns(&self) -> Vec<i32> {
        std::mem::take(&mut *self.moves.turns.lock().unwrap())
    }
}

#[test]
fn a_page_goes_back_to_where_it_was() {
    let mut page = page();
    let before = page.look();
    assert!(matches!(before, Look::Is(_)));
    page.goes(50.0);
    assert!(page.look() != before, "another line is at the middle");
    assert_eq!(page.put(&before), Ok(()));
    assert!(page.look() == before);
    assert_eq!(page.turns(), [-50]);
    // Up, too, and by less than a line.
    page.goes(-3.0);
    assert!(page.look() != before);
    assert_eq!(page.put(&before), Ok(()));
    assert_eq!(page.turns(), [3]);
    page.goes(2.0);
    assert!(page.look() == before, "browsers round");
    assert_eq!(page.put(&before), Ok(()));
    assert!(page.turns().is_empty(), "it is there");
}

/// Of a line that begins above what can be seen nobody hears how far above.
#[test]
fn the_wheel_turns_once_more_for_what_is_left() {
    let mut page = page();
    let before = page.look();
    page.goes(110.0);
    assert_eq!(page.put(&before), Ok(()));
    assert!(page.look() == before);
    assert_eq!(page.turns(), [-90, -20]);
}

/// Its browser says of it only on which side it is.
#[test]
fn what_is_far_out_of_view_comes_into_it_first() {
    let mut page = page();
    let before = page.look();
    page.goes(500.0);
    let (moves, line) = (page.moves.clone(), page.lines[THIRD].clone());
    // It stands ten points above the middle then.
    let comes = {
        let line = Arc::downgrade(&line);
        move || {
            let line = line.upgrade().unwrap();
            if !line.done().is_empty() && *moves.down.lock().unwrap() == 500.0 {
                *moves.down.lock().unwrap() = 10.0;
            }
            moves.place(&line, 230.0);
        }
    };
    let _ = line.clone().meanwhile(comes);
    assert_eq!(page.put(&before), Ok(()));
    assert!(page.look() == before);
    assert_eq!(
        (line.done(), page.turns()),
        (vec!["AXScrollToVisible".into()], vec![-10])
    );
}

#[test]
fn an_element_that_its_app_has_forgotten_leads_nowhere() {
    let mut page = page();
    let before = page.look();
    page.goes(500.0);
    page.lines[THIRD].forget();
    assert_eq!(page.put(&before), Err(Stays::IsGone));
    assert!(page.turns().is_empty());
}

/// A wheel that turned there would move the other one.
#[test]
fn nothing_turns_while_another_page_lies_over_it() {
    let mut page = page();
    let before = page.look();
    page.goes(50.0);
    let other = FakeElement::new("AXWebArea").of(NOTES).placed(SEEN);
    page.world.show(&[window(&page.what), window(&other)]);
    assert!(page.look() == Look::Silent, "what is at the middle is none of it");
    assert_eq!(page.put(&before), Err(Stays::DidNotWork));
    assert!(page.turns().is_empty());
}

#[test]
fn a_wheel_that_moves_nothing_turns_only_once() {
    let mut page = page();
    let before = page.look();
    // This line stays there, whatever the wheel does.
    let line = page.lines[THIRD].clone();
    let _ = line.meanwhile(|| {}).placed(as_chrome_says(180.0));
    assert_eq!(page.put(&before), Err(Stays::DidNotWork));
    assert_eq!(page.world.turned(), Some((MIDDLE, -50)));
}

#[test]
fn a_stop_ends_it_in_the_middle_of_a_turn() {
    let mut page = page();
    let before = page.look();
    page.goes(50.0);
    let brake = page.world.brake.clone();
    page.world.sent.after(3, move || brake.pull());
    assert_eq!(page.put(&before), Err(Stays::Stopped));
    assert_eq!(page.world.sent.sent().len(), 3);
}

/// Chrome tells only twice a second where things are.
#[test]
fn a_look_right_after_a_scroll_says_nothing_or_waits() {
    let mut page = page();
    let before = page.look();
    let scroll = Action::Scroll {
        at: MIDDLE,
        by: (0.0, 50.0),
        reach: None,
    };
    page.world.act(scroll, &everywhere(Mode::Drive)).unwrap();
    let (one, ticket) = (page.one(), page.world.brake.ticket());
    let mut looks = on_mac(&mut page.world.runner, &ticket);
    looks.only_looks = true;
    assert!(looks.look(&one) == Look::Silent, "a line has run, and nobody waits");
    let now = page.look();
    assert!(matches!(now, Look::Is(_)) && now != before);
    // It was seen to be there again: nobody waits for that once more.
    assert_eq!(page.put(&before), Ok(()));
    let ticket = page.world.brake.ticket();
    let mut looks = on_mac(&mut page.world.runner, &ticket);
    looks.only_looks = true;
    assert!(looks.look(&one) == before);
}

#[test]
fn where_nobody_can_say_how_far_down_it_is_there_is_silence() {
    // Nothing is at the middle but the page itself.
    let mut page = page();
    page.what = FakeElement::new("AXWebArea").of(NOTES).placed(SEEN);
    page.world.show(&[window(&page.what)]);
    assert!(page.look() == Look::Silent);
    // What is there begins above what can be seen, or at its edge.
    let long = FakeElement::new("AXGroup").of(NOTES).placed(SEEN);
    page.what = page.what.clone().around(&[long]);
    assert!(page.look() == Look::Silent);
    // No window shows it: another tab is on.
    page.what.leave();
    assert!(page.look() == Look::Silent);
    // Its app is busy, or it has closed.
    page.what = FakeElement::new("AXWebArea").of(NOTES);
    page.what = page.what.silent_on("AXVerticalScrollBar", Unanswered::NoReply);
    assert!(page.look() == Look::Silent);
    page.what = FakeElement::new("AXWebArea").of(NOTES);
    page.what.forget();
    assert!(page.look() == Look::Gone);
}

/// A list with a bar in the window of Notes, and that bar.
pub(super) fn list(world: &World, bar: Arc<FakeElement>) -> (One, Arc<FakeElement>) {
    let bar = bar.of(NOTES).with("AXValue", Attribute::Number(0.25));
    let list = FakeElement::new("AXScrollArea").of(NOTES).placed(SEEN);
    let list = list.with("AXVerticalScrollBar", Attribute::Element(bar.clone()));
    world.show(&[window(&list)]);
    (place_in(world, &list), bar)
}

pub(super) fn bar() -> Arc<FakeElement> {
    FakeElement::new("AXScrollBar")
}

fn stands(bar: &Arc<FakeElement>, at: f64) {
    let _ = bar.clone().with("AXValue", Attribute::Number(at));
}

#[test]
fn a_bar_goes_back_to_where_it_was() {
    let mut world = world();
    let (one, bar) = list(&world, bar().taking(&["AXValue"]));
    let before = look(&mut world, &one);
    stands(&bar, 0.2504);
    assert!(look(&mut world, &one) == before, "its app rounds");
    stands(&bar, 0.6);
    let after = look(&mut world, &one);
    assert!(after != before);
    // The user goes on from there.
    stands(&bar, 0.7);
    let now = look(&mut world, &one);
    assert!(now != after && now != before, "that is another place");
    assert_eq!(put(&mut world, &one, &before), Ok(()));
    assert!(look(&mut world, &one) == before);
    assert_eq!(bar.done(), ["AXValue = 0.25"]);
    assert!(world.sent.sent().is_empty());
}

#[test]
fn a_bar_that_does_not_move_is_found_out() {
    for (bar, tries) in [(bar(), 0), (bar().deaf_to(&["AXValue"]), 1)] {
        let mut world = world();
        let (one, bar) = list(&world, bar);
        let before = look(&mut world, &one);
        stands(&bar, 0.6);
        assert_eq!(put(&mut world, &one, &before), Err(Stays::DidNotWork));
        assert_eq!(bar.done().len(), tries);
        assert!(world.sent.sent().is_empty());
    }
}

#[test]
fn a_bar_can_be_silent_or_stopped() {
    let mut world = world();
    let (one, bar) = list(&world, bar().taking(&["AXValue"]));
    let before = look(&mut world, &one);
    stands(&bar, 0.6);
    let brake = world.brake.clone();
    let _ = bar.clone().meanwhile(move || brake.pull());
    assert_eq!(put(&mut world, &one, &before), Err(Stays::Stopped));
    assert!(bar.done().is_empty());
    let _ = bar.silent_on("AXValue", Unanswered::NoReply);
    assert!(look(&mut world, &one) == Look::Silent);
}

#[test]
fn what_scrolls_at_a_place_is_known_with_its_window() {
    let mut page = page();
    let around = FakeElement::new("AXWindow");
    let _ = page.what.clone().with("AXWindow", Attribute::Element(around.clone()));
    let (app, ticket) = (process(&page.world, NOTES), page.world.brake.ticket());
    let found = on_mac(&mut page.world.runner, &ticket).scrolls_at(app, MIDDLE);
    let Some(One::Place { what, window, .. }) = found else {
        panic!("a page scrolls there");
    };
    assert!(what.0.is(&*page.what) && window.is_some_and(|window| window.0.is(&*around)));
}
