//! What is written in a field.

use std::array;
use std::time::{Duration, Instant};

use dardo_lines::apps::is_terminal;
use dardo_protocol::Mode;
use dardo_system::{Answer, Attribute, Facts, Handle, Process, Unanswered};
use dardo_undo::{Edit, Look, Stays, edit};

use super::{OnMac, One, Same, State};
use crate::echo::letters;
use crate::field::{normal, open_field, select, selected, shows, wants_keys};
use crate::order::Action;
use crate::runner::send::{FORWARD, is_so_within};
use crate::web::page_around;

/// For an app to say all that a look asks. What comes later, or only in part, is no
/// answer.
pub(super) const ANSWERS_WITHIN: Duration = Duration::from_millis(150);

/// Nobody keeps a text of more letters.
const MOST: usize = 100_000;

/// By these a field can be one for a password, a card or a code.
const TELL_WHAT_IT_HIDES: [&str; 7] = [
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXPlaceholderValue",
    "AXHelp",
    "AXIdentifier",
    "AXDOMIdentifier",
];

/// What is selected in a field. What is set there takes its place.
const SELECTED: &str = "AXSelectedText";

/// All that a field holds, as it says it. Two are the same when only an editor could
/// tell them apart: another end of line, a space that does not break.
#[derive(Clone)]
pub struct Words(pub String);

impl Words {
    /// Without one line end after the last word: an empty editor of a page says that it
    /// holds one line.
    fn text(&self) -> &str {
        let text = &*self.0;
        let without = text.strip_suffix("\r\n").or_else(|| text.strip_suffix(['\n', '\r']));
        without.unwrap_or(text)
    }
}

impl PartialEq for Words {
    fn eq(&self, other: &Words) -> bool {
        normal(self.text()) == normal(other.text())
    }
}

impl OnMac<'_> {
    /// The field of that app that the keys go to. `None`: there is none, or what is in
    /// it is for nobody to know.
    pub fn field_of_the_keys(&self, app: Process) -> Option<One> {
        let bundle = self.runner.desk.running(app.pid)?.bundle;
        // What stands there is the screen of a program.
        if bundle.is_some_and(|bundle| is_terminal(&bundle)) {
            return None;
        }
        let field = open_field(&self.runner.desk.glance(app.pid))?;
        let hides = field.facts()?.hides();
        let window = field.element("AXWindow").map(Same);
        hides.is_none().then(|| One::Text {
            app,
            field: Same(field),
            window,
        })
    }

    pub(super) fn written_in(&self, field: &Handle) -> Look<State> {
        look_of(self.field_holds(field).map(|(_, words)| State::Written(words)))
    }

    /// The field holds these words again. Only the part that differs changes, so that an
    /// editor keeps how the rest looks.
    pub(super) fn writes_back(&mut self, app: Process, field: &Handle, words: &Words) -> Result<(), Stays> {
        let (facts, now) = self.field_holds(field).map_err(|why| self.stays_unanswered(why))?;
        let Some(part) = edit(now.text(), words.text()) else {
            return Ok(());
        };
        let is_rich = wants_keys(field, &facts, Some(&now.0));
        if is_rich || !self.sets_words(field, &facts, &now, &part, words) {
            self.types_words(app, field, &now, &part, is_rich)?;
        }
        // Not once more by another way: it may show later, and would be there twice.
        let is_back = |says: &str| held(says.into(), &facts) == *words;
        match shows(field, self.ticket, is_back) {
            Some(false) => Err(self.stays(Stays::DidNotWork)),
            // An app that is busy with the text says nothing for a while.
            Some(true) | None => Ok(()),
        }
    }

    /// What it is, and all that it holds. What is for nobody to see is kept silent.
    fn field_holds(&self, field: &Handle) -> Result<(Facts, Words), Unanswered> {
        let until = Instant::now() + ANSWERS_WITHIN;
        // This has to come first: a password that its app has not called one yet looks
        // like any other text.
        self.element_says(field, TELL_WHAT_IT_HIDES, until)?;
        let facts = field.facts().filter(|facts| facts.hides().is_none());
        let facts = facts.ok_or(Unanswered::NoReply)?;
        let [says] = self.element_says(field, ["AXValue"], until)?;
        let says = says.and_then(Attribute::text);
        let says = says.filter(|says| says.chars().nth(MOST).is_none());
        let words = held(says.ok_or(Unanswered::NoReply)?, &facts);
        Ok((facts, words))
    }

    /// Through accessibility. Whether the field took it: if not, it is as it was.
    fn sets_words(&self, field: &Handle, facts: &Facts, now: &Words, part: &Edit, words: &Words) -> bool {
        let sets = |name, text: &str| self.ticket.holds() && field.set(name, Attribute::Text(text.into()));
        // A browser says yes to a part, and nothing happens.
        let takes_a_part = page_around(field).is_none() && field.can_set(SELECTED);
        if takes_a_part && self.selects_part(field, now, part) && sets(SELECTED, part.words) {
            return true;
        }
        // Of several lines, all that is no plain text would be lost.
        facts.role != "AXTextArea" && field.can_set("AXValue") && sets("AXValue", &words.0)
    }

    /// By keys, as an editor of a page wants it. `is_rich`: it is one.
    fn types_words(
        &mut self,
        app: Process,
        field: &Handle,
        now: &Words,
        part: &Edit,
        is_rich: bool,
    ) -> Result<(), Stays> {
        // Behind the others, what is typed into any other field is set at its end.
        let goes_by_keys = || is_rich || self.only_in(app).is_some_and(|scope| scope.mode == Mode::Drive);
        let may_be_typed = part.words.is_empty() || is_harmless(part.words) && goes_by_keys();
        let root = self.runner.desk.glance(app.pid);
        let has_the_keys = || root.focused().is_some_and(|focused| focused.is(&**field));
        let is_ready = may_be_typed
            && self.runner.focus(field, self.ticket)
            && is_so_within(FORWARD, self.ticket, has_the_keys)
            && self.selects_part(field, now, part)
            // The user may have gone on meanwhile.
            && has_the_keys()
            && selected(field) == Some((part.start, part.length));
        if !is_ready {
            return Err(self.stays(Stays::DidNotWork));
        }
        // What a line before had selected is not any more, and no text is for that.
        self.runner.selection = None;
        let action = match part.words {
            "" => Action::Press(vec!["delete"]),
            words => Action::Type(words.into()),
        };
        self.acts(app, action)
    }

    /// Whether exactly the part that is to go is selected now. An editor can count in its
    /// own way, and then it is another one.
    fn selects_part(&self, field: &Handle, now: &Words, part: &Edit) -> bool {
        let goes: Vec<u16> = now.0.encode_utf16().skip(part.start).take(part.length).collect();
        let goes = String::from_utf16_lossy(&goes);
        // Not every app says which words these are.
        let is_it = |words: String| letters(&words).eq(letters(&goes));
        select(field, (part.start, part.length), self.ticket) && field.text(SELECTED).is_none_or(is_it)
    }
}

/// What a look at any element goes by, in `place` too.
impl OnMac<'_> {
    /// What an element says of these, all of it and in time. The error is `Failed` when
    /// it is gone, and else its app is silent.
    pub(super) fn element_says<const N: usize>(
        &self,
        element: &Handle,
        names: [&str; N],
        until: Instant,
    ) -> Result<[Option<Attribute>; N], Unanswered> {
        let answers = element.ask(&[&["AXRole"][..], &names].concat());
        let is_silent =
            |answer: &Answer<Attribute>| matches!(answer, Err(Unanswered::NoReply | Unanswered::NotAllowed));
        if answers.iter().any(is_silent) || Instant::now() >= until {
            // An app that has ended is silent, too, and has no elements any more.
            let is_running = self.runner.desk.process(element.pid()).is_some();
            return Err(if is_running {
                Unanswered::NoReply
            } else {
                Unanswered::Failed
            });
        }
        let mut says = answers.into_iter().map(|answer| answer.ok().flatten());
        if says.next().flatten().is_none() {
            return Err(Unanswered::Failed);
        }
        Ok(array::from_fn(|_| says.next().flatten()))
    }

    /// Why something was not put back when an element did not answer.
    pub(super) fn stays_unanswered(&self, why: Unanswered) -> Stays {
        match why {
            Unanswered::Failed => Stays::IsGone,
            Unanswered::NoReply | Unanswered::NotAllowed => self.stays(Stays::DidNotWork),
        }
    }
}

pub(super) fn look_of(told: Result<State, Unanswered>) -> Look<State> {
    match told {
        Ok(state) => Look::Is(state),
        Err(Unanswered::Failed) => Look::Gone,
        Err(Unanswered::NoReply | Unanswered::NotAllowed) => Look::Silent,
    }
}

/// What a field holds that says this. Some say what they are for while they are empty.
fn held(says: String, facts: &Facts) -> Words {
    let says = Words(says);
    match !facts.placeholder.is_empty() && says == Words(facts.placeholder.clone()) {
        true => Words(String::new()),
        false => says,
    }
}

/// Whether nothing but these words comes of it when they are typed. A Return can send
/// them, and a tab takes the keys elsewhere.
fn is_harmless(words: &str) -> bool {
    let ends_a_line = |letter| matches!(letter, '\u{2028}' | '\u{2029}');
    !words.contains(|letter: char| letter.is_control() || ends_a_line(letter))
}
