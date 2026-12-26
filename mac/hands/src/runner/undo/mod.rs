//! Puts back what lines did on this Mac. How a thing is, and how it comes to be as
//! before, is here, a file for each kind. What goes back, in which order, and what
//! is the user's by now, `dardo_undo` decides.

mod before;
mod ends;
mod front;
mod keeper;
mod opened;
mod page;
mod place;
mod shown;
mod text;

use dardo_protocol::{Mode, NotDone};
use dardo_system::{Handle, Process};
use dardo_undo::{Computer, Look, Stays, Thing};

pub use self::before::changes_nothing;
pub use self::keeper::Keeper;
use self::page::Address;
use self::place::At;
use self::shown::Showing;
use self::text::Words;
use super::Runner;
use crate::brake::Ticket;
use crate::order::{Action, Order, Refusal, Scope, Target};
use crate::question::asked_by;

/// An element, compared by which one it is.
#[derive(Clone)]
pub struct Same(pub Handle);

impl PartialEq for Same {
    fn eq(&self, other: &Same) -> bool {
        self.0.is(&*other.0)
    }
}

/// One thing of this Mac that a line may change. `window`: the one that it is in,
/// which goes with it when it closes.
#[derive(Clone)]
pub enum One {
    /// Which app is in front.
    Front,
    /// Which window of that app is before its others, and which tab is on in it.
    Shown(Process),
    /// Which element of that app the keys go to.
    Keys(Process),
    /// The page that a browser shows in a tab. `None`: its window names no tabs.
    Page {
        app: Process,
        window: Same,
        tab: Option<Same>,
    },
    /// What is written in a field.
    Text {
        app: Process,
        field: Same,
        window: Option<Same>,
    },
    /// How far down somebody is in what scrolls.
    Place {
        app: Process,
        what: Same,
        window: Option<Same>,
    },
    /// An app that was not running.
    App(Process),
    /// A window that was not there, by its number. With the tabs of macOS it can look
    /// like a tab.
    Window { app: Process, number: u32, window: Same },
    /// A tab in a window that was there.
    Tab { app: Process, window: Same, tab: Same },
}

impl One {
    fn app(&self) -> Option<Process> {
        match self {
            One::Front => None,
            One::Shown(app) | One::Keys(app) | One::App(app) => Some(*app),
            One::Page { app, .. } | One::Text { app, .. } | One::Place { app, .. } => Some(*app),
            One::Window { app, .. } | One::Tab { app, .. } => Some(*app),
        }
    }

    fn window(&self) -> Option<&Same> {
        match self {
            One::Front | One::Shown(_) | One::Keys(_) | One::App(_) => None,
            One::Page { window, .. } | One::Window { window, .. } | One::Tab { window, .. } => Some(window),
            One::Text { window, .. } | One::Place { window, .. } => window.as_ref(),
        }
    }
}

impl PartialEq for One {
    fn eq(&self, other: &One) -> bool {
        match (self, other) {
            (One::Front, One::Front) => true,
            (One::Shown(one), One::Shown(other)) => one == other,
            (One::Keys(one), One::Keys(other)) => one == other,
            (One::App(one), One::App(other)) => one == other,
            (
                One::Page { window, tab, .. },
                One::Page {
                    window: other,
                    tab: its,
                    ..
                },
            ) => window == other && tab == its,
            (One::Text { field, .. }, One::Text { field: other, .. }) => field == other,
            (One::Place { what, .. }, One::Place { what: other, .. }) => what == other,
            (One::Window { number, .. }, One::Window { number: other, .. }) => number == other,
            (One::Tab { tab, .. }, One::Tab { tab: other, .. }) => tab == other,
            _ => false,
        }
    }
}

/// How a thing is.
#[derive(Clone, PartialEq)]
pub enum State {
    App(Process),
    Shown(Showing),
    /// `None`: they go to no element.
    Keys(Option<Same>),
    Page(Address),
    Written(Words),
    At(At),
    /// It is there, and by then the user had pressed so many keys and buttons.
    There(u32),
}

/// This Mac, for as long as somebody looks at its things or puts them back.
pub struct OnMac<'a> {
    pub runner: &'a mut Runner,
    pub ticket: &'a Ticket,
    /// The one of the lines: only in `Drive` something may come to the front.
    pub mode: Mode,
    /// Nothing on the screens may change meanwhile: a line is about to run, or has.
    pub only_looks: bool,
}

impl Computer for OnMac<'_> {
    type One = One;
    type State = State;

    fn thing(&self, one: &One) -> Thing {
        match one {
            One::Front | One::Shown(_) | One::Keys(_) | One::Page { .. } => Thing::Front,
            One::Text { .. } => Thing::Field,
            One::Place { .. } => Thing::Scrolled,
            One::App(_) | One::Window { .. } | One::Tab { .. } => Thing::Opened,
        }
    }

    fn is_in(&self, one: &One, other: &One) -> bool {
        one != other
            && match other {
                One::App(app) => one.app() == Some(*app),
                One::Window { window, .. } => one.window() == Some(window),
                // Of all else in its window nobody knows which tab it is in.
                One::Tab { tab: ours, .. } => matches!(one, One::Page { tab: Some(tab), .. } if tab == ours),
                _ => false,
            }
    }

    fn comes_last(&self, one: &One) -> Option<u8> {
        match one {
            One::Shown(_) => Some(0),
            One::Keys(_) => Some(1),
            One::Front => Some(2),
            _ => None,
        }
    }

    fn look(&mut self, one: &One) -> Look<State> {
        match one {
            One::Front => self.app_in_front(),
            One::Shown(app) => self.shown_by(*app),
            One::Keys(app) => self.has_the_keys(*app),
            One::Page { app, window, tab } => self.page_in(*app, window, tab.as_ref()),
            One::Text { field, .. } => self.written_in(&field.0),
            One::Place { what, .. } => self.place_in(&what.0),
            One::App(app) => self.app_that_came(*app),
            One::Window { app, number, window } => self.window_that_came(*app, *number, window),
            One::Tab { app, window, tab } => self.tab_that_came(*app, window, tab),
        }
    }

    fn put(&mut self, one: &One, before: &Look<State>) -> Result<(), Stays> {
        match (one, before) {
            (One::Front, Look::Is(State::App(app))) => self.brings(*app),
            (One::Shown(app), Look::Is(State::Shown(showing))) => self.shows_again(*app, showing),
            (One::Keys(app), Look::Is(State::Keys(Some(element)))) => self.gives_the_keys(*app, &element.0),
            (One::Page { app, window, tab }, Look::Is(State::Page(address))) => {
                self.goes_back(*app, window, tab.as_ref(), address)
            }
            (One::Text { app, field, .. }, Look::Is(State::Written(words))) => self.writes_back(*app, &field.0, words),
            (One::Place { app, what, .. }, Look::Is(State::At(at))) => self.scrolls_back(*app, &what.0, at),
            (One::App(app), Look::Gone) => self.quits(*app),
            (One::Window { app, number, window }, Look::Gone) => self.closes_the_window(*app, *number, window),
            (One::Tab { app, window, tab }, Look::Gone) => self.closes_the_tab(*app, window, tab),
            // Nobody has seen how it was.
            _ => Err(Stays::Unseen),
        }
    }

    /// A line that is not kept counts as well: what it has changed is of no other line,
    /// and stays.
    fn touches(&self) -> u32 {
        self.runner.desk.touches().wrapping_add(self.runner.unkept)
    }

    fn goes_on(&self) -> bool {
        self.ticket.holds()
    }
}

/// What the kinds share.
impl OnMac<'_> {
    /// How often the user has pressed a key or a button of the mouse.
    fn presses(&self) -> u32 {
        self.runner.desk.touches()
    }

    /// Something that was tried did not come about, for this reason or because
    /// somebody has stopped it.
    fn stays(&self, why: Stays) -> Stays {
        match self.ticket.holds() {
            true => why,
            false => Stays::Stopped,
        }
    }

    /// Does it in that app and in no other, as a line would, and nothing comes to the
    /// front for it. What the app asks first, such as whether to save, hears a no.
    fn acts(&mut self, app: Process, action: Action) -> Result<(), Stays> {
        let scope = self.only_in(app).ok_or(Stays::IsGone)?;
        // The next line goes on from where it would have without this.
        let goes_on = self.runner.app;
        let done = self.runner.run(&Order::Act(action), &scope, self.ticket);
        let asks = |refused: &Refusal| refused.error == NotDone::AsksFirst.as_str();
        let done = match done {
            Err(refused) if asks(&refused) => Err(self.hears_no(app)),
            done => done.map(drop).map_err(|_| self.stays(Stays::DidNotWork)),
        };
        self.runner.app = goes_on;
        done
    }

    /// What the app asks before it does that hears a no, in front or behind. With a field
    /// in it, it stays: something can be written there.
    fn hears_no(&mut self, app: Process) -> Stays {
        if let Some(scope) = self.only_in(app).filter(|_| self.runner.is_front(app)) {
            let _ = self.runner.run(&Order::Cancel { any: false }, &scope, self.ticket);
        } else if let Ok(Some(question)) = asked_by(&self.runner.desk.glance(app.pid))
            && !question.may_hold_a_text()
            && let Some(no) = question.button
            && self.ticket.holds()
        {
            // That order is only for the app in front.
            no.perform("AXPress");
        }
        self.stays(Stays::AppAsks)
    }

    /// `None`: it has ended.
    fn only_in(&self, app: Process) -> Option<Scope> {
        let name = self.runner.desk.running(app.pid)?.name;
        let mode = match self.mode {
            Mode::Drive if self.runner.is_front(app) => Mode::Drive,
            _ => Mode::Background,
        };
        self.runner.is_running(app).then_some(Scope {
            mode,
            app: Some(Target {
                name,
                shared: Some(app),
            }),
            own: false,
        })
    }
}
