//! How far down somebody is in what scrolls.

use std::time::{Duration, Instant};

use dardo_system::{Attribute, Handle, Point, Process, Rect, Unanswered};
use dardo_undo::{Look, Stays};

use super::text::{ANSWERS_WITHIN, look_of};
use super::{OnMac, One, Same, State};
use crate::order::Action;
use crate::runner::send::{LOOK, is_so_within};
use crate::view::{DEEP, View, is_in_view};

/// Chrome tells only twice a second where things are now, as in `scroll.rs`.
const TELLS_WITHIN: Duration = Duration::from_millis(550);

/// What comes into view can glide there, and no wheel turns meanwhile.
const GLIDES_WITHIN: Duration = Duration::from_secs(2);

/// For a bar to be where it was set.
const MOVES_WITHIN: Duration = Duration::from_millis(500);

/// How often the wheel turns once more for what the first turn has left.
const CORRECTIONS: usize = 2;

/// Of a bar, whose app rounds where it is.
const A_HAIR: f64 = 0.0005;

/// In points, for the same of a page.
const A_LITTLE: f64 = 2.0;

#[derive(Clone)]
pub enum At {
    /// What its bar says, from 0 to 1.
    Bar(f64),
    /// In a page there is no bar. The element in the middle of what is seen of it, and
    /// how high on the screen that is.
    Middle { what: Same, y: f64 },
}

impl PartialEq for At {
    fn eq(&self, other: &At) -> bool {
        match (self, other) {
            (At::Bar(at), At::Bar(other)) => (at - other).abs() <= A_HAIR,
            (At::Middle { what, y }, At::Middle { what: other, y: its }) => {
                what == other && (y - its).abs() <= A_LITTLE
            }
            _ => false,
        }
    }
}

impl OnMac<'_> {
    /// What scrolls at that place of an app. `None`: nothing does, or nobody can say.
    pub fn scrolls_at(&self, app: Process, at: Point) -> Option<One> {
        let View { what, .. } = View::at(&self.runner.desk.glance(app.pid), at)?;
        let window = what.element("AXWindow").map(Same);
        Some(One::Place {
            app,
            what: Same(what),
            window,
        })
    }

    pub(super) fn place_in(&mut self, what: &Handle) -> Look<State> {
        look_of(self.finds_place(what).map(State::At))
    }

    /// The same can be seen of it again.
    pub(super) fn scrolls_back(&mut self, app: Process, what: &Handle, at: &At) -> Result<(), Stays> {
        match at {
            At::Bar(at) => self.sets_scroll_bar(what, *at),
            At::Middle { what: element, y } => self.turns_wheel_back(app, what, &element.0, *y),
        }
    }

    fn finds_place(&self, what: &Handle) -> Result<At, Unanswered> {
        let until = Instant::now() + ANSWERS_WITHIN;
        match self.scroll_bar_of(what, until)? {
            Some(bar) => self.scroll_bar_says(&bar, until).map(At::Bar),
            None if self.scroll_is_told() => self.middle_of_page(what, Instant::now() + ANSWERS_WITHIN),
            None => Err(Unanswered::NoReply),
        }
    }

    /// A look too soon after a scroll says where things were. Nobody waits for that while
    /// a line is about to run, or has.
    fn scroll_is_told(&self) -> bool {
        let since = self.runner.scrolled.map(|scrolled| scrolled.elapsed());
        let left = since.map_or(Duration::ZERO, |since| TELLS_WITHIN.saturating_sub(since));
        left.is_zero() || !self.only_looks && self.ticket.rest(left)
    }

    /// `None`: it has none, as a page.
    fn scroll_bar_of(&self, what: &Handle, until: Instant) -> Result<Option<Handle>, Unanswered> {
        let [bar] = self.element_says(what, ["AXVerticalScrollBar"], until)?;
        Ok(bar.and_then(Attribute::element))
    }

    fn scroll_bar_says(&self, bar: &Handle, until: Instant) -> Result<f64, Unanswered> {
        match self.element_says(bar, ["AXValue"], until) {
            Ok([Some(Attribute::Number(at))]) => Ok(at),
            // What it is the bar of is there all the same.
            _ => Err(Unanswered::NoReply),
        }
    }

    /// The smallest element at the middle of what is seen of it, and how high its top is.
    fn middle_of_page(&self, what: &Handle, until: Instant) -> Result<At, Unanswered> {
        let silent = Unanswered::NoReply;
        let seen = seen_of(what, until).ok_or(silent)?;
        let there = self.runner.desk.glance(what.pid()).at(seen.center()).ok_or(silent)?;
        // Of what begins further up, Chrome says that it begins at the edge.
        let is_told = |area: &Rect| is_in_view(*area) && (area.y - seen.y).abs() > A_LITTLE;
        let mut smallest = None;
        for (element, facts) in there.outwards().take(DEEP) {
            // Without it on the way out, that lies over the page and is not in it.
            if element.is(&**what) {
                return smallest.ok_or(silent);
            }
            if Instant::now() >= until {
                break;
            }
            if smallest.is_none() {
                let area = facts.area.filter(is_told);
                smallest = area.map(|area| At::Middle {
                    what: Same(element),
                    y: area.y,
                });
            }
        }
        Err(silent)
    }

    fn sets_scroll_bar(&self, what: &Handle, at: f64) -> Result<(), Stays> {
        let bar = self.scroll_bar_of(what, Instant::now() + ANSWERS_WITHIN);
        let bar = bar.map_err(|why| self.stays_unanswered(why))?;
        let is_set =
            |bar: &Handle| bar.can_set("AXValue") && self.ticket.holds() && bar.set("AXValue", Attribute::Number(at));
        let is_there = |bar: &Handle| {
            let says = self.scroll_bar_says(bar, Instant::now() + ANSWERS_WITHIN);
            says.is_ok_and(|now| At::Bar(now) == At::Bar(at))
        };
        match bar {
            Some(bar) if is_set(&bar) && is_so_within(MOVES_WITHIN, self.ticket, || is_there(&bar)) => Ok(()),
            _ => Err(self.stays(Stays::DidNotWork)),
        }
    }

    /// The page moves until that element is as high as it was.
    fn turns_wheel_back(&mut self, app: Process, what: &Handle, element: &Handle, y: f64) -> Result<(), Stays> {
        if !self.scroll_is_told() {
            return Err(self.stays(Stays::DidNotWork));
        }
        let scrolled = self.runner.scrolled;
        let mut before = None;
        for _ in 0..=CORRECTIONS {
            let area = self.comes_into_view(element)?;
            let far = area.y - y;
            if far.abs() <= A_LITTLE {
                return Ok(());
            }
            // It did not move, so the wheel has turned something else.
            if before == Some(area) {
                break;
            }
            before = Some(area);
            let at = self.wheel_turns_at(app, what);
            let turn = Action::Scroll {
                at: at.ok_or_else(|| self.stays(Stays::DidNotWork))?,
                by: (0.0, far),
                reach: None,
            };
            self.acts(app, turn)?;
            let is_back = || self.stands_at(element).is_ok_and(|now| (now.y - y).abs() <= A_LITTLE);
            if is_so_within(TELLS_WITHIN, self.ticket, is_back) {
                // The browser has told of it by now. Nobody has to wait for that again.
                self.runner.scrolled = scrolled;
                return Ok(());
            }
        }
        Err(self.stays(Stays::DidNotWork))
    }

    /// Where it is. Of what is out of view Chrome says only on which side it is, so that
    /// comes into view first, and rests there.
    fn comes_into_view(&self, element: &Handle) -> Result<Rect, Stays> {
        let area = self.stands_at(element)?;
        if is_in_view(area) {
            return Ok(area);
        }
        if !self.ticket.holds() || !element.perform("AXScrollToVisible") {
            return Err(self.stays(Stays::DidNotWork));
        }
        let asked = Instant::now();
        let mut last = (None, asked);
        while asked.elapsed() < GLIDES_WITHIN && self.ticket.rest(LOOK) {
            let now = self.stands_at(element).ok().filter(|area| is_in_view(*area));
            if last.0 != now {
                last = (now, Instant::now());
            } else if now.is_some() && last.1.elapsed() > TELLS_WITHIN {
                break;
            }
        }
        let area = self.stands_at(element)?;
        match is_in_view(area) {
            true => Ok(area),
            false => Err(self.stays(Stays::DidNotWork)),
        }
    }

    fn stands_at(&self, element: &Handle) -> Result<Rect, Stays> {
        let until = Instant::now() + ANSWERS_WITHIN;
        let says = self.element_says(element, ["AXPosition", "AXSize"], until);
        match says.map_err(|why| self.stays_unanswered(why))? {
            [Some(Attribute::Point(at)), Some(Attribute::Size(w, h))] => Ok(Rect::new(at.x, at.y, w, h)),
            _ => Err(self.stays(Stays::DidNotWork)),
        }
    }

    /// The middle of what is seen of it. `None`: a wheel would turn something else there.
    fn wheel_turns_at(&self, app: Process, what: &Handle) -> Option<Point> {
        let middle = seen_of(what, Instant::now() + ANSWERS_WITHIN)?.center();
        let there = View::at(&self.runner.desk.glance(app.pid), middle)?;
        there.what.is(&**what).then_some(middle)
    }
}

/// Without what the ones around it hide. `None`: no window shows it, or its app has not
/// said so until then.
fn seen_of(what: &Handle, until: Instant) -> Option<Rect> {
    let mut around = what.clone().outwards().take(DEEP);
    let mut seen = around.next()?.1.area?;
    for (_, facts) in around.take_while(|_| Instant::now() < until) {
        seen = facts.area.and_then(|area| seen.common(area)).unwrap_or(seen);
        if facts.role == "AXWindow" {
            return Some(seen);
        }
    }
    None
}
