//! What the gate says about one line.

use std::sync::Arc;

use dardo_lines::{Element, quote};
use dardo_protocol::NotDone;

use crate::early::Why;
use crate::effect::{Effect, Effects};
use crate::fields::{is_search, is_terminal};
use crate::question::short;
use crate::words::button_does;

const NAME_CHARS: usize = 60;

/// From the loosest to the strictest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Allow,
    /// Ask the user first.
    Confirm,
    Deny,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Allow => "allow",
            Action::Confirm => "confirm",
            Action::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub action: Action,
    /// Why, in words for the user and the model. Empty for a plain allow.
    pub reason: String,
    /// 0 to 1, when something usable judged it.
    pub risk: Option<f64>,
    /// What judged it, for logs. Empty when only a rule did.
    pub backend: String,
    /// Allowed without asking the decider: the client must refuse the line
    /// when the field does not take keyboard focus (`ax_focus_failed`).
    pub fast: bool,
    /// The element the line acts on, if anybody knows, and of two the one
    /// that made it ask.
    pub target: Option<Arc<Element>>,
    /// It acts in a window of Dardo itself, and that was checked.
    pub own: bool,
    /// Of one that asks: what the user has to have asked for, so that it runs
    /// without a question. `None`: nothing they said is enough.
    pub does: Option<Effects>,
    /// Of one that asks: it does not go by itself, because it hides what it does.
    pub needs_yes: bool,
    /// They were asked or told what it does, and it may run.
    pub let_go: bool,
    /// They were asked or told that money goes out by it.
    pub pays: bool,
    /// The sum that they let go, when it was known. Of one that is checked again because it costs
    /// something else by now, it is the one before.
    pub sum: Option<String>,
    /// So often it cost something else than they were told, by the time it was to run.
    pub moved: u32,
    /// Of one that is denied: what it would have pressed went away while it waited for
    /// them.
    pub gone: bool,
    /// It is there to send what is written, and that has to leave its field.
    pub sends: bool,
    /// What they said to the question, when it was neither a yes nor a no.
    pub instead: Option<String>,
    /// Of one that is denied: they asked for less than that. Only the model hears
    /// of it, and goes on without it.
    pub unasked: bool,
    /// While they still talk: all that it lands on now, as somebody has just looked. Empty:
    /// nobody knows.
    pub lands_on: Vec<Arc<Element>>,
    /// It lets go of what an earlier line holds down. That waits for nobody.
    pub lets_go: bool,
    /// Of one that is denied: they still talk, and it cannot be taken back in this way. It is
    /// no refusal: whoever wrote it tries it again when they have finished.
    pub waits: Option<Why>,
}

impl Verdict {
    /// Money may go out by it, as far as anybody can tell.
    pub fn may_pay(&self) -> bool {
        let pays = |does: &Effects| does.contains(&Effect::Pays);
        self.action == Action::Confirm && self.does.as_ref().is_none_or(pays)
    }

    /// It sends something, as far as anybody can tell.
    pub(crate) fn does_send(&self) -> bool {
        self.does.as_ref().is_some_and(|does| does.contains(&Effect::Sends))
    }

    /// The same, and somebody gets it: nobody does in a search or a terminal.
    pub fn sends_to_somebody(&self) -> bool {
        let is_theirs_alone = |on: &Element| is_search(on) || is_terminal(on);
        self.does_send() && !self.target.as_deref().is_some_and(is_theirs_alone)
    }

    /// One message goes out by it: what is written, or something without words, as a photo.
    /// Then the button is called just "Send". A row that says "send me that" opens a chat.
    pub fn is_a_message(&self) -> bool {
        let is_send = |name: &str| button_does(name) == Some(Effect::Sends);
        let on = self.target.as_deref().filter(|_| self.does_send());
        self.sends || on.is_some_and(|on| on.names().into_iter().any(is_send))
    }

    /// The gravest of what it does, for a line that waits because of that.
    pub(crate) fn gravest(&self) -> Why {
        let Some(does) = self.does.as_ref().filter(|does| !does.is_empty()) else {
            return Why::Unknown;
        };
        let from_the_gravest = [
            (Effect::Pays, Why::Pays),
            (Effect::Sends, Why::Sends),
            (Effect::Deletes, Why::Deletes),
            (Effect::SignsIn, Why::SignsIn),
            (Effect::Closes, Why::Closes),
        ];
        let first = from_the_gravest.into_iter().find(|(effect, _)| does.contains(effect));
        first.map_or(Why::Changes, |(_, why)| why)
    }

    fn new(action: Action, reason: impl Into<String>) -> Verdict {
        Verdict {
            action,
            reason: reason.into(),
            risk: None,
            backend: String::new(),
            fast: false,
            target: None,
            own: false,
            does: None,
            needs_yes: false,
            let_go: false,
            pays: false,
            sum: None,
            moved: 0,
            gone: false,
            sends: false,
            instead: None,
            unasked: false,
            lands_on: vec![],
            lets_go: false,
            waits: None,
        }
    }

    pub fn allow(reason: impl Into<String>) -> Verdict {
        Verdict::new(Action::Allow, reason)
    }

    pub fn confirm(reason: impl Into<String>) -> Verdict {
        Verdict::new(Action::Confirm, reason)
    }

    pub fn deny(reason: impl Into<String>) -> Verdict {
        Verdict::new(Action::Deny, reason)
    }

    /// It asks because of this.
    pub(crate) fn doing(self, does: impl IntoIterator<Item = Effect>) -> Verdict {
        Verdict {
            does: Some(does.into_iter().collect()),
            ..self
        }
    }

    pub(crate) fn needing_yes(self) -> Verdict {
        Verdict {
            needs_yes: true,
            ..self
        }
    }

    /// It does not run, and nobody is asked. `why`: for the model.
    pub(crate) fn unasked(self, why: &str) -> Verdict {
        Verdict {
            action: Action::Deny,
            reason: why.into(),
            unasked: true,
            ..self
        }
    }

    /// They still talk, and it does not run before they have finished. Whatever it was until
    /// now, it is no refusal.
    pub(crate) fn waiting(self, why: Why) -> Verdict {
        Verdict {
            action: Action::Deny,
            reason: NotDone::OnlyAfterTheEnd.saying(why.as_str()),
            unasked: false,
            waits: Some(why),
            ..self
        }
    }

    /// It asks no more. `why`: after the reason that it had to.
    pub(crate) fn let_through(self, why: &str) -> Verdict {
        Verdict {
            action: Action::Allow,
            reason: self.reason + why,
            ..self
        }
    }

    /// The app's name for what the line acts on, in quotes: `"Send"`.
    pub fn on(&self) -> Option<String> {
        self.target.as_deref().map(name)
    }

    /// `other` when it is stricter, with what judged this one. When both ask,
    /// it is about what each of them is about.
    pub(crate) fn or_stricter(self, other: Option<Verdict>) -> Verdict {
        match other {
            Some(other) if other.action > self.action => Verdict {
                action: other.action,
                reason: other.reason,
                does: other.does,
                needs_yes: other.needs_yes,
                fast: false,
                ..self
            },
            Some(other) if other.action == self.action => Verdict {
                does: self.does.zip(other.does).map(|(one, more)| &one | &more),
                needs_yes: self.needs_yes || other.needs_yes,
                ..self
            },
            _ => self,
        }
    }
}

/// `"OK" in "Delete Report 12?"`. One without a name by its kind.
fn name(element: &Element) -> String {
    let short = |text: &str| quote(&short(text, NAME_CHARS));
    let name = match element.name() {
        "" => format!("the {}", element.describe()),
        name => short(name),
    };
    match element.dialog.as_str() {
        "" => name,
        dialog => format!("{name} in {}", short(dialog)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_only_makes_a_verdict_stricter() {
        let scored = Verdict {
            risk: Some(0.2),
            backend: "vendor:model".into(),
            fast: true,
            ..Verdict::allow("low")
        };
        let asks = scored.clone().or_stricter(Some(Verdict::confirm("sends")));
        assert_eq!(
            (asks.action, asks.reason.as_str(), asks.fast),
            (Action::Confirm, "sends", false)
        );
        assert_eq!((asks.risk, asks.backend.as_str()), (Some(0.2), "vendor:model"));
        for other in [None, Some(Verdict::allow("rule"))] {
            assert_eq!(scored.clone().or_stricter(other), scored);
        }
        let denied = Verdict::deny("never").or_stricter(Some(Verdict::confirm("sends")));
        assert_eq!(denied, Verdict::deny("never"));
    }

    #[test]
    fn a_message_goes_out_with_or_without_words() {
        use crate::testing::element;
        let of = |name: &str, does: &[Effect]| Verdict {
            target: Some(element("AXButton", name).into()),
            ..Verdict::allow("").doing(does.iter().copied())
        };
        for (verdict, is_one) in [
            (of("Send", &[Effect::Sends]), true),
            (of("Enviar (⌘↩)", &[Effect::Sends]), true),
            (of("Nora: can you send me that?", &[Effect::Sends]), false),
            (of("Delete", &[Effect::Deletes]), false),
            (Verdict::allow(""), false),
        ] {
            assert_eq!(verdict.is_a_message(), is_one, "{verdict:?}");
            let writes = Verdict { sends: true, ..verdict };
            assert!(writes.is_a_message());
        }
    }

    /// The planner says where it lands before the rules have had their say.
    #[test]
    fn where_it_lands_and_that_it_lets_go_stay_with_a_verdict() {
        let there = vec![Arc::new(crate::testing::element("AXTextArea", "Note"))];
        let verdict = || Verdict {
            lands_on: there.clone(),
            lets_go: true,
            ..Verdict::allow("")
        };
        for made in [
            verdict().or_stricter(Some(Verdict::deny("never"))),
            verdict().or_stricter(Some(Verdict::allow("rule"))),
            verdict().or_stricter(None),
            verdict().doing([Effect::Sends]).needing_yes().let_through(""),
            verdict().unasked("they did not ask for it"),
            verdict().waiting(Why::Unknown),
        ] {
            assert!(made.lands_on == there && made.lets_go, "{made:?}");
        }
        let waits = Verdict::allow("").unasked("not that").waiting(Why::Sends);
        let stricter = waits.clone().or_stricter(Some(Verdict::confirm("closes")));
        assert_eq!(stricter, waits);
        assert_eq!(
            (waits.action, &*waits.reason, waits.waits, waits.unasked),
            (Action::Deny, "only_after_the_end: sends", Some(Why::Sends), false)
        );
    }

    #[test]
    fn a_line_waits_because_of_the_gravest_that_it_does() {
        use Effect::{Closes, Deletes, Itself, Leaves, Pays, Sends, SignsIn};
        for (does, why) in [
            (&[Closes, SignsIn, Deletes, Sends, Pays][..], Why::Pays),
            (&[Closes, SignsIn, Deletes, Sends], Why::Sends),
            (&[Closes, SignsIn, Deletes], Why::Deletes),
            (&[Closes, SignsIn], Why::SignsIn),
            (&[Leaves, Closes], Why::Closes),
            (&[Leaves, Itself], Why::Changes),
            (&[], Why::Unknown),
        ] {
            let asks = Verdict::confirm("").doing(does.iter().copied());
            assert_eq!(asks.gravest(), why, "{does:?}");
        }
        assert_eq!(Verdict::confirm("no usable risk score").gravest(), Why::Unknown);
    }

    #[test]
    fn two_that_ask_are_about_both() {
        use Effect::{Closes, Sends};
        let sends = || Verdict::confirm("sends").doing([Sends]);
        let both = sends().or_stricter(Some(Verdict::confirm("closes").doing([Closes])));
        assert_eq!(both, Verdict::confirm("sends").doing([Sends, Closes]));
        let one = Verdict::allow("").or_stricter(Some(sends()));
        assert_eq!(one, sends());
        // Nothing that anybody says is enough for the other.
        let never = sends().or_stricter(Some(Verdict::confirm("starts another agent")));
        assert_eq!(never, Verdict::confirm("sends"));
    }
}
