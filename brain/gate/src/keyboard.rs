//! What the lines that ran left behind for the ones after them.

use std::cell::RefCell;
use std::collections::BTreeSet;

use dardo_lines::{Command, Element, Hold, Verb};

use crate::dictated::Text;
use crate::draft::Draft;
use crate::early::Ran;
use crate::keys::Held;
use crate::rules::Rules;
use crate::typed_line::TypedLine;
use crate::verdict::Verdict;

/// The keys and buttons the lines of a session hold down, what they typed
/// since the last Return, and which of them ran before the user had finished.
/// One per session, shared by the gates of its tasks.
#[derive(Debug, Default)]
pub struct Keyboard {
    held: RefCell<BTreeSet<Hold>>,
    typed: RefCell<TypedLine>,
    draft: RefCell<Draft>,
    begun: RefCell<Begun>,
}

/// What ran before the end of one order.
#[derive(Debug, Default)]
struct Begun {
    order: u32,
    ran: Vec<Ran>,
}

impl Keyboard {
    pub(crate) fn held(&self) -> BTreeSet<Hold> {
        self.held.borrow().clone()
    }

    pub fn restore_held(&self, held: BTreeSet<Hold>) {
        *self.held.borrow_mut() = held;
    }

    /// The line runs: what it holds and lets go.
    pub(crate) fn press(&self, cmd: &Command) {
        let mut held = self.held.borrow_mut();
        match &cmd.verb {
            Verb::Hold(what) => drop(held.insert(*what)),
            Verb::Release(Some(what)) => drop(held.remove(what)),
            Verb::Release(None) => held.clear(),
            _ => {}
        }
    }

    /// What the rules say about the whole line typed so far, when `cmd` runs
    /// it.
    pub(crate) fn check_typed(&self, cmd: &Command, held: &Held, rules: &Rules) -> Option<Verdict> {
        self.typed.borrow().check(cmd, held, rules)
    }

    /// The whole line typed so far, when `cmd` runs it.
    pub(crate) fn run_by(&self, cmd: &Command, held: &Held) -> Option<String> {
        self.typed.borrow().run_by(cmd, held)
    }

    /// Whether `cmd` may send what is written. `on`: what it acts on.
    pub(crate) fn check_draft(&self, cmd: &Command, on: Option<&Element>) -> Option<Verdict> {
        self.draft.borrow().check(cmd, on)
    }

    /// Whether `cmd`, which sends, has to leave what is written. `text`: what
    /// becomes of that.
    pub(crate) fn keeps_draft(&self, cmd: &Command, on: Option<&Element>, held: &Held, text: &Text) -> bool {
        self.draft.borrow().stays(cmd, on, held, text)
    }

    /// Whether `cmd`, which sends, is there to send what is written.
    pub(crate) fn sends_draft(&self, cmd: &Command, held: &Held) -> bool {
        self.draft.borrow().goes(cmd, held)
    }

    /// Something is written, and it has not gone out.
    pub(crate) fn has_a_draft(&self) -> bool {
        self.draft.borrow().waits
    }

    /// The line that was to send what is written did not.
    pub(crate) fn keep_draft(&self) {
        self.draft.borrow_mut().waits = true;
    }

    /// The line runs: what it types, into what, whether it sent something as the
    /// user wants, and what becomes of a text. After `press`.
    pub(crate) fn follow_typed(&self, cmd: &Command, on: Option<&Element>, held: &Held, sent: bool, text: &Text) {
        self.typed.borrow_mut().follow(cmd, held);
        self.draft.borrow_mut().follow(cmd, on, held, sent, text);
    }

    /// The line runs, and the user still talks: two that do no harm can be one that does.
    /// What ran for another order counts no longer.
    pub(crate) fn ran_early(&self, order: u32, ran: Ran) {
        let mut begun = self.begun.borrow_mut();
        if begun.order != order {
            *begun = Begun { order, ran: vec![] };
        }
        begun.ran.push(ran);
    }

    /// What ran for this order before its end, one after the other. Whoever asks about another
    /// one takes nothing from it.
    pub fn early(&self, order: u32) -> Vec<Ran> {
        let begun = self.begun.borrow();
        match begun.order == order {
            true => begun.ran.clone(),
            false => vec![],
        }
    }
}

#[cfg(test)]
impl Keyboard {
    pub(crate) fn holding(held: BTreeSet<Hold>, typed: &str, overflow: bool) -> Keyboard {
        let typed = TypedLine {
            text: typed.to_owned(),
            overflow,
        };
        Keyboard {
            held: held.into(),
            typed: typed.into(),
            ..Keyboard::default()
        }
    }

    pub(crate) fn typed(&self) -> (String, bool) {
        let typed = self.typed.borrow();
        (typed.text.clone(), typed.overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::line;

    #[test]
    fn a_key_is_held_until_a_line_lets_it_go() {
        let keyboard = Keyboard::default();
        for (text, held) in [
            ("hold cmd", vec!["cmd"]),
            ("hold mouse", vec!["cmd", "mouse"]),
            ("press shift+a", vec!["cmd", "mouse"]),
            ("release cmd", vec!["mouse"]),
            ("hold rightshift", vec!["rightshift", "mouse"]),
            // Another button than the one that is down.
            ("release mouse right", vec!["rightshift", "mouse"]),
            ("release all", vec![]),
        ] {
            keyboard.press(&line(text));
            let names: Vec<&str> = keyboard.held().into_iter().map(Hold::name).collect();
            assert_eq!(names, held, "{text}");
        }
    }
}
