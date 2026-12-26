//! What an order may change. This is a table, and nothing in it does anything: what it
//! has no row for, nobody knows.

use std::time::{Duration, Instant};

use dardo_lines::apps::is_terminal;
use dardo_lines::keys::{Key, has_line_break, unside};
use dardo_lines::{Button, Deed};
use dardo_system::{Facts, Handle, Point, Process};
use dardo_undo::Way;

use super::{OnMac, One, Same};
use crate::echo::app_of;
use crate::order::{Action, Order, Scope};
use crate::plan::To;
use crate::tabs::{shown_by, tabs_in};

/// For a browser to say which of its tabs is on.
const TELLS_WITHIN: Duration = Duration::from_millis(150);

/// What has to be kept before an order runs.
pub struct Before {
    pub things: Vec<One>,
    /// Something may come up in this app.
    pub comes_up_in: Option<Process>,
    /// It may change more than these, and nobody knows what.
    pub is_more: bool,
    /// It has a Return in it, or is there to send what is written: in the field among
    /// these, if there is one.
    pub can_send: bool,
}

/// These, and nothing else.
fn only(things: impl Into<Vec<One>>) -> Before {
    Before {
        things: things.into(),
        comes_up_in: None,
        is_more: false,
        can_send: false,
    }
}

/// The pages that only the agent reads close by themselves.
pub fn changes_nothing(order: &Order) -> bool {
    matches!(order, Order::Act(Action::Move(_)) | Order::Read(_) | Order::HasRead)
}

impl OnMac<'_> {
    /// `None`: nothing. `sends`: the order is there to send what is written.
    pub(in crate::runner) fn before(&self, order: &Order, scope: &Scope, sends: bool) -> Option<Before> {
        let held = &self.runner.held;
        // With a button down, the pointer drags something.
        if changes_nothing(order) && held.pressed().is_none() {
            return None;
        }
        let can_send = sends || presses_return(order);
        let (app, at) = self.aims_at(order, scope);
        let known = match order {
            _ if can_send => None,
            // Whoever opens something, or goes to a tab, says the rest.
            Order::Open(_) | Order::Tab(_) => Some(only([One::Front])),
            // With a key down it is a line of another kind.
            _ if !held.is_empty() => None,
            _ => app.and_then(|app| self.changed_in(app, at, order)),
        };
        Some(known.unwrap_or_else(|| self.whatever(app, order, scope, can_send)))
    }

    /// The app that the order is for, and where in it. For a place it is the one there.
    fn aims_at(&self, order: &Order, scope: &Scope) -> (Option<Process>, Option<Point>) {
        let (runner, desk) = (&*self.runner, &*self.runner.desk);
        let at = match order {
            Order::Act(action) => action.place(),
            _ => None,
        };
        let (app, at) = match (runner.keys_of(order, scope), at) {
            (Some(To::System), Some(at)) if matches!(order, Order::Act(Action::Scroll { .. })) => {
                let (at, app) = runner.meant(at);
                (app, Some(at))
            }
            (Some(To::System), Some(there)) => (desk.app_at(there), at),
            (keys, _) => (keys.and_then(|keys| app_of(desk, keys)), at),
        };
        (app.and_then(|app| desk.process(app)), at)
    }

    /// Of an order without a Return in it, and with nothing held. `None`: nobody knows.
    fn changed_in(&self, app: Process, at: Option<Point>, order: &Order) -> Option<Before> {
        let desk = &*self.runner.desk;
        // A tab in a text goes on to the next field.
        if typed(order).is_some_and(|text| text.contains(char::is_control)) {
            return None;
        }
        let goes_there = [One::Front, One::Shown(app), One::Keys(app)];
        match order {
            Order::Act(Action::Click {
                button: Button::Left,
                count: 1,
                ..
            }) => {
                let at = at?;
                // An answer of Dardo that lies there takes the click.
                let is_covered = desk.clicked(at).is_some_and(|window| window.is_overlay());
                let there = desk.elements(app.pid).under(at).filter(|_| !is_covered)?;
                self.changed_by_a_press(app, there)
            }
            Order::Act(Action::Press(keys)) => self.changed_by_keys(app, keys),
            Order::Act(Action::Scroll { .. }) => Some(only([self.scrolls_at(app, at?)?])),
            Order::Act(Action::Type(_)) => Some(only([self.field_for(app, order)?])),
            Order::Use(it) => match it.deed {
                Deed::Focus if it.element.can_set("AXFocused") => Some(only(goes_there)),
                // What does not take the keys by itself is clicked for them.
                Deed::Press | Deed::Focus => self.changed_by_a_press(app, it.element.clone()),
                Deed::Type(_) => {
                    let field = self.field_for(app, order)?;
                    Some(only(goes_there.into_iter().chain([field]).collect::<Vec<_>>()))
                }
            },
            _ => None,
        }
    }

    /// The same for one click.
    fn changed_by_a_press(&self, app: Process, on: Handle) -> Option<Before> {
        let (element, facts) = on.clicked()?;
        let (front, shown) = (One::Front, One::Shown(app));
        match &*facts.role {
            _ if is_open(&facts) && !self.is_terminal(app) => Some(only([front, shown, One::Keys(app)])),
            "AXRadioButton" if is_of_a_bar(&element, &facts) => Some(only([front, shown])),
            "AXLink" if self.is_browser(app) => Some(Before {
                comes_up_in: Some(app),
                ..only([front, shown, self.page_with(app, &element)?])
            }),
            _ => None,
        }
    }

    fn changed_by_keys(&self, app: Process, keys: &[Key]) -> Option<Before> {
        let desk = &*self.runner.desk;
        match what_keys_do(keys)? {
            Way::GoesTo if keys.contains(&"l") => self.is_browser(app).then(|| only([One::Keys(app)])),
            // In any other app they are for something else.
            Way::GoesTo => (self.is_browser(app) || self.is_terminal(app)).then(|| only([One::Shown(app)])),
            Way::Opens => Some(Before {
                comes_up_in: Some(app),
                ..only([One::Shown(app), One::Keys(app)])
            }),
            Way::Scrolls => {
                let has_the_keys = desk.elements(app.pid).focused().and_then(|focused| focused.facts());
                // There they move the caret.
                if has_the_keys.is_some_and(|facts| facts.takes_text()) {
                    return None;
                }
                let mut windows = desk.windows().into_iter();
                let front = windows.find(|window| window.pid == app.pid && window.is_ordinary())?;
                Some(only([self.scrolls_at(app, front.area.center())?]))
            }
            _ => None,
        }
    }

    /// Of an order that nobody knows.
    fn whatever(&self, app: Option<Process>, order: &Order, scope: &Scope, can_send: bool) -> Before {
        // Who may use a single app asks no other what it shows.
        let in_front = self.runner.front().filter(|_| scope.app.is_none());
        let shown = app.into_iter().chain(in_front).map(One::Shown);
        let field = app.filter(|_| can_send || typed(order).is_some());
        let field = field.and_then(|app| self.field_for(app, order));
        Before {
            things: [One::Front].into_iter().chain(shown).chain(field).collect(),
            // What has gone out does not go back, and a new line in a text opens nothing.
            comes_up_in: app.filter(|_| !can_send),
            is_more: true,
            can_send,
        }
    }

    /// The field that the order writes in, or may send from. `None`: there is none, or
    /// what is in it is for nobody to know.
    fn field_for(&self, app: Process, order: &Order) -> Option<One> {
        match order {
            // There it is all that the window shows.
            _ if self.is_terminal(app) => None,
            Order::Use(it) if matches!(it.deed, Deed::Type(_)) => {
                let facts = it.element.facts()?;
                is_open(&facts).then(|| One::Text {
                    app,
                    field: Same(it.element.clone()),
                    window: it.element.element("AXWindow").map(Same),
                })
            }
            _ => self.field_of_the_keys(app),
        }
    }

    /// The page that the window of this link shows, in the tab that is on.
    fn page_with(&self, app: Process, link: &Handle) -> Option<One> {
        let front = || shown_by(&self.runner.desk.elements(app.pid));
        let window = link.element("AXWindow").or_else(front)?;
        let mut tabs = tabs_in(&window, Instant::now() + TELLS_WITHIN).into_iter();
        let on = tabs.find(|tab| tab.is_on == Some(true));
        Some(One::Page {
            app,
            window: Same(window),
            tab: on.map(|tab| Same(tab.button)),
        })
    }

    fn is_browser(&self, app: Process) -> bool {
        let path = self.runner.desk.running(app.pid).and_then(|app| app.path);
        path.is_some_and(|path| self.runner.workspace.is_browser(&path))
    }

    fn is_terminal(&self, app: Process) -> bool {
        let bundle = self.runner.desk.running(app.pid).and_then(|app| app.bundle);
        bundle.is_some_and(|bundle| is_terminal(&bundle))
    }
}

/// It takes text and hides nothing.
fn is_open(field: &Facts) -> bool {
    field.takes_text() && field.hides().is_none()
}

/// It is a tab, and no other choice.
fn is_of_a_bar(button: &Handle, facts: &Facts) -> bool {
    let around = || button.parent().and_then(|bar| bar.text("AXRole"));
    facts.subrole == "AXTabButton" || around().as_deref() == Some("AXTabGroup")
}

/// The text that the order writes.
fn typed(order: &Order) -> Option<&str> {
    match order {
        Order::Act(Action::Type(text)) => Some(text),
        Order::Use(it) => match &it.deed {
            Deed::Type(text) => Some(text),
            Deed::Press | Deed::Focus => None,
        },
        _ => None,
    }
}

/// With other keys or without, or as the end of a line in a text.
fn presses_return(order: &Order) -> bool {
    match order {
        Order::Act(Action::Press(keys)) => keys.iter().any(|key| matches!(*key, "return" | "enter")),
        _ => typed(order).is_some_and(has_line_break),
    }
}

/// Where these keys lead in an app that has them. `None`: nobody knows.
fn what_keys_do(keys: &[Key]) -> Option<Way> {
    let mut keys: Vec<&str> = keys.iter().map(|key| unside(key)).collect();
    keys.sort_unstable();
    match keys[..] {
        ["1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9", "cmd"] => Some(Way::GoesTo),
        ["control", "tab"] | ["control", "shift", "tab"] | ["[" | "]", "cmd", "shift"] => Some(Way::GoesTo),
        ["cmd", "l"] => Some(Way::GoesTo),
        ["cmd", "n" | "t"] => Some(Way::Opens),
        ["pageup" | "pagedown" | "home" | "end"] => Some(Way::Scrolls),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use dardo_lines::keys::combo;

    use super::*;

    #[test]
    fn some_keys_lead_somewhere_and_all_others_nobody_knows() {
        let way = |keys: &str| what_keys_do(&combo(keys, false).expect(keys));
        for keys in [
            "cmd+1",
            "9+rightcmd",
            "control+tab",
            "shift+control+tab",
            "cmd+shift+[",
            "cmd+shift+]",
            "cmd+l",
        ] {
            assert_eq!(way(keys), Some(Way::GoesTo), "{keys}");
        }
        for keys in ["cmd+n", "rightcmd+t"] {
            assert_eq!(way(keys), Some(Way::Opens), "{keys}");
        }
        for keys in ["pageup", "pagedown", "home", "end"] {
            assert_eq!(way(keys), Some(Way::Scrolls), "{keys}");
        }
        for keys in [
            "cmd+0",
            "cmd+w",
            "cmd+s",
            "cmd+z",
            "tab",
            "cmd+tab",
            "cmd+[",
            "shift+cmd+n",
            "shift+cmd+t",
            "l",
            "1",
            "return",
            "space",
            "escape",
            "cmd+end",
            "volumeup",
        ] {
            assert_eq!(way(keys), None, "{keys}");
        }
    }

    #[test]
    fn a_return_is_a_key_or_the_end_of_a_line() {
        let types = |text: &str| Order::Act(Action::Type(text.into()));
        let presses = |keys: &[Key]| Order::Act(Action::Press(keys.to_vec()));
        for order in [
            presses(&["return"]),
            presses(&["shift", "return"]),
            types("See you at six\n"),
            types("Milk\nBread"),
            types("Milk\u{2028}Bread"),
        ] {
            assert!(presses_return(&order));
        }
        for order in [
            presses(&["space"]),
            types("Milk and bread"),
            types("Milk\tBread"),
            Order::HasRead,
        ] {
            assert!(!presses_return(&order));
        }
    }
}
