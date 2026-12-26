//! What is written while they still talk: one plain line, into a field of which it is known what a text does there, and in
//! which nothing of theirs stands. It is a list of such fields, and any other waits: in a chat the other side sees that
//! somebody is typing, a form may keep each letter, and in a terminal each one can be a command.

use std::sync::Arc;

use dardo_kernel::redact::holds_a_secret;
use dardo_lines::{Element, clean};
use dardo_text::Language;
use dardo_text::text::{lower, strip};
use dardo_text::unicode::lower_without_marks;

use super::presses::takes_the_caret;
use super::{Grows, Ran, Seen, Way};
use crate::fields::{
    DOCUMENT_APPS, hides, is_address_bar, is_mail, is_mail_body, is_plain_line, is_search, is_terminal, keeps_return,
    reads_like_a_chat, takes_answers, takes_recipients,
};

/// What a field is, as far as that says what becomes of a text in it.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// What is in it is for nobody to see.
    Hides,
    Terminal,
    /// Of a browser. The page stays as it is until a Return.
    Address,
    Search,
    Document,
    /// The text of a mail that is being written.
    Body,
    /// Who that mail is for, or what it is about.
    Head,
    /// A chat, a form, or a page that others have open.
    Shared,
    /// It is no field, or one of which nobody knows more.
    Unknown,
}

fn kind(field: &Element) -> Kind {
    match () {
        () if hides(field) => Kind::Hides,
        () if is_terminal(field) => Kind::Terminal,
        () if !takes_the_caret(field) => Kind::Unknown,
        () if is_mail_body(field) => Kind::Body,
        () if is_document(field) => Kind::Document,
        () if is_address_bar(field) => Kind::Address,
        () if is_search(field) => Kind::Search,
        () if takes_recipients(field) || is_subject(field) => Kind::Head,
        () if takes_answers(field) => Kind::Shared,
        () => Kind::Unknown,
    }
}

/// `None`: it waits.
pub(super) fn way(text: &str, seen: &Seen) -> Option<Way> {
    let is_a_line = is_plain_line(text) && !strip(text).is_empty();
    let may_have_it = |field: &Arc<Element>| takes(field, text, seen.before);
    // To look for a secret takes the longest, so that comes last.
    let begins = is_a_line && !seen.on.is_empty() && seen.on.iter().all(may_have_it) && !holds_a_secret(text);
    begins.then_some(Way::Writes)
}

fn takes(field: &Element, text: &str, before: &[Ran]) -> bool {
    let kind = kind(field);
    // What stands around the body of a mail can sound like a chat: "New Message".
    if kind != Kind::Body && reads_like_a_chat(field) {
        return false;
    }
    let is_free = || is_empty(field) || holds_nothing_else(field, before);
    match kind {
        Kind::Address => true,
        // In a dialog or a popover it adds people, or shares something with them.
        Kind::Search => is_empty(field) && field.dialog.is_empty() && field.layer.is_empty(),
        Kind::Document | Kind::Body => !calls_somebody(text) && is_free(),
        Kind::Head => is_free(),
        Kind::Hides | Kind::Terminal | Kind::Shared | Kind::Unknown => false,
    }
}

/// A part of a text that appears where they dictate it. It can have lines: in such a field a new one sends nothing.
pub(super) fn grows(text: &str, seen: &Seen) -> bool {
    let is_there = |field: &Arc<Element>| matches!(kind(field), Kind::Document | Kind::Body);
    let begins = seen.held.is_empty() && !seen.on.is_empty() && seen.on.iter().all(is_there);
    begins && !calls_somebody(text) && !holds_a_secret(text)
}

/// Where a text may appear bit by bit while they still dictate it. For a developer it says why not.
pub fn may_grow(field: &Element) -> Grows {
    let why_not = match kind(field) {
        Kind::Document | Kind::Body if is_empty(field) => return Grows::Here,
        Kind::Document | Kind::Body => "something stands there",
        Kind::Address | Kind::Search => "it searches or goes there while one writes",
        Kind::Head | Kind::Shared => "somebody may see it being written",
        Kind::Terminal => "a terminal",
        Kind::Hides => "it hides what is in it",
        Kind::Unknown => "nobody knows what happens there",
    };
    Grows::OutOfSight(why_not)
}

/// Not in a code editor: that saves by itself, and other programs run what was saved.
fn is_document(field: &Element) -> bool {
    let is_there = field
        .app()
        .is_some_and(|app| DOCUMENT_APPS.contains(&lower(app).as_str()));
    is_there && keeps_return(field) && !reads_like_a_chat(field)
}

/// What a mail is about: all of the name says so, with a colon or without.
fn is_subject(field: &Element) -> bool {
    let name = strip(field.name()).trim_end_matches([':', '：']);
    // In French a space stands before it.
    let name = lower_without_marks(strip(name));
    let is_it = |language| {
        subject(language)
            .split('|')
            .any(|word| lower_without_marks(word) == name)
    };
    Language::ALL.into_iter().any(is_it) && is_mail(field)
}

/// As mail programs call it, with `|` between the words.
fn subject(language: Language) -> &'static str {
    match language {
        Language::English => "subject",
        Language::Spanish => "asunto",
        Language::French => "objet|sujet",
        Language::German => "betreff",
        Language::Italian => "oggetto",
        Language::Portuguese => "assunto",
        Language::Dutch => "onderwerp",
        Language::Polish => "temat",
        Language::Greek => "θέμα",
        Language::Arabic => "الموضوع|موضوع",
        Language::Japanese => "件名",
        Language::Korean => "제목",
        Language::Chinese => "主题|主題|主旨",
        Language::Vietnamese => "chủ đề|tiêu đề",
    }
}

/// As far as its app tells. One of which nobody was told what stands there looks the same, and that is so today of all that
/// has the keys: whoever asks has to have looked.
fn is_empty(field: &Element) -> bool {
    field.hidden.is_none() && strip(&field.value).is_empty()
}

/// All that stands there was written for the same words. `before`: what ran for them.
fn holds_nothing_else(field: &Element, before: &[Ran]) -> bool {
    let is_it = |on: &Arc<Element>| (&on.role, on.name(), &on.app) == (&field.role, field.name(), &field.app);
    let there = before
        .iter()
        .filter(|ran| !ran.on.is_empty() && ran.on.iter().all(is_it));
    let ours: String = there.filter_map(|ran| ran.cmd.typed()).collect();
    // As an app tells it: on one line, and of a long one only the beginning.
    strip(&clean(&ours)) == strip(&field.value)
}

/// A word of it begins with "@". In a shared note, or in Outlook, that tells whoever is called so.
fn calls_somebody(text: &str) -> bool {
    let begins_a_word = |at: usize| !text[..at].ends_with(char::is_alphanumeric);
    text.match_indices(['@', '＠']).any(|(at, _)| begins_a_word(at))
}

#[cfg(test)]
mod tests {
    use dardo_protocol::brain::Hidden;

    use super::*;
    use crate::keys::Held;
    use crate::testing::{element, seen, typed};

    const CHROME: &str = "com.google.Chrome";
    const MAIL: &str = "com.apple.mail";
    const NOTES: &str = "com.apple.Notes";

    fn of(app: &str, role: &str, title: &str) -> Element {
        Element {
            app: app.into(),
            ..element(role, title)
        }
    }

    fn holding(value: &str, field: Element) -> Element {
        Element {
            value: value.into(),
            ..field
        }
    }

    fn note() -> Element {
        of(NOTES, "AXTextArea", "Note")
    }

    fn body() -> Element {
        Element {
            takes_text: Some(true),
            ..of(MAIL, "AXWebArea", "message body")
        }
    }

    /// The one of Gmail, in its window for a new mail.
    fn body_on_a_page() -> Element {
        Element {
            dialog: "New Message".into(),
            ..of(CHROME, "AXTextArea", "Message Body")
        }
    }

    fn all(on: &[&Element]) -> Vec<Arc<Element>> {
        on.iter().map(|on| Arc::new((*on).clone())).collect()
    }

    /// `before`: what the lines before it typed, and where.
    fn begins_after(before: &[(&str, &Element)], text: &str, on: &[&Element]) -> bool {
        let ran = |(text, on): &(&str, &Element)| Ran {
            cmd: typed(text),
            on: all(&[*on]),
        };
        let before: Vec<Ran> = before.iter().map(ran).collect();
        let (on, held) = (all(on), Held::default());
        let seen = Seen {
            before: &before,
            ..seen(&on, &held)
        };
        way(text, &seen) == Some(Way::Writes)
    }

    fn begins(text: &str, field: &Element) -> bool {
        begins_after(&[], text, &[field])
    }

    #[test]
    fn a_text_goes_into_a_field_of_the_list() {
        for field in [
            // Whatever stands there.
            holding(
                "https://example.org",
                of(CHROME, "AXTextField", "Address and search bar"),
            ),
            of("com.apple.finder", "AXSearchField", "Search"),
            of(CHROME, "AXTextField", "Buscar"),
            note(),
            holding(" ", note()),
            of("com.apple.TextEdit", "AXTextArea", ""),
            Element {
                takes_text: Some(true),
                ..of("com.apple.iWork.Pages", "AXWebArea", "")
            },
            body(),
            body_on_a_page(),
            of(MAIL, "AXTextField", "To:"),
            of(MAIL, "AXTextField", "Cc:"),
            of(MAIL, "AXTextField", "Subject:"),
        ] {
            assert!(begins("The train is late", &field), "{field:?}");
        }
        // All that may have the keys has to be on it.
        let search = of("com.apple.finder", "AXSearchField", "Search");
        assert!(begins_after(&[], "trains", &[&note(), &search]));
        assert!(!begins_after(
            &[],
            "trains",
            &[&note(), &of(CHROME, "AXTextField", "Name")]
        ));
        assert!(!begins_after(&[], "trains", &[]));
    }

    #[test]
    fn a_text_for_any_other_field_waits() {
        let with = |change: fn(&mut Element), mut field: Element| {
            change(&mut field);
            field
        };
        for field in [
            // It is none, or its app says something against it.
            of(NOTES, "AXButton", "Note"),
            of(MAIL, "AXWebArea", "message body"),
            with(|field| field.takes_text = Some(false), note()),
            with(|field| field.is_disabled = true, note()),
            // It hides what is in it.
            of(MAIL, "AXSecureTextField", "Subject"),
            of(MAIL, "AXTextField", "Your password"),
            with(|field| field.hidden = Some(Hidden::Empty), note()),
            // It runs what is written, or does something else with it.
            of("com.apple.Terminal", "AXTextArea", ""),
            with(|field| field.ancestor = "terminal_output".into(), note()),
            of("com.apple.campo", "AXSearchField", "Search"),
            // Others see it.
            of("net.whatsapp.WhatsApp", "AXTextArea", "Write a message"),
            of(CHROME, "AXTextArea", "Comment"),
            of(CHROME, "AXTextArea", "Report"),
            of(CHROME, "AXTextField", "Name"),
            of("com.apple.reminders", "AXTextField", "New Reminder"),
            // A chat in one of the apps on the list.
            of(NOTES, "AXTextArea", "Ask anything"),
            with(|field| field.dialog = "Reply to Ana".into(), note()),
            of(CHROME, "AXSearchField", "Search messages"),
            // It saves by itself.
            of("com.microsoft.VSCode", "AXTextArea", "Editor content"),
            // Something of theirs stands there.
            holding("Flour and water", note()),
            holding("Flour", of(NOTES, "AXSearchField", "Search")),
            holding("Dear Ana", body()),
            holding("ana@example.org", of(MAIL, "AXTextField", "To:")),
            holding("Trains", of(MAIL, "AXTextField", "Subject:")),
            // It adds people, or shares with them.
            with(
                |field| field.dialog = "Share".into(),
                of(NOTES, "AXSearchField", "Search"),
            ),
            with(
                |field| field.layer = "popover".into(),
                of(NOTES, "AXSearchField", "Search"),
            ),
            // The line for a title, and a bank that asks to whom the money goes.
            of(NOTES, "AXTextField", "Title"),
            of(CHROME, "AXTextField", "To"),
            of(CHROME, "AXTextField", "Subject"),
        ] {
            assert!(!begins("The train is late", &field), "{field:?}");
        }
    }

    #[test]
    fn a_text_waits_that_is_more_than_a_plain_line() {
        for text in [
            "",
            " ",
            "two\nlines",
            "away\tfrom it",
            "unse\u{200b}en",
            "my password is hunter2",
            "the code of the door is 4711",
        ] {
            assert!(!begins(text, &note()), "{text:?}");
        }
        for (text, calls) in [
            ("@Theo look at this", true),
            ("look at this, @Theo", true),
            ("look at this (@Theo)", true),
            ("＠Theo", true),
            ("@", true),
            ("write to theo@example.org", false),
        ] {
            for field in [note(), body(), body_on_a_page()] {
                assert_eq!(!begins(text, &field), calls, "{text} in {field:?}");
            }
        }
        // To look for somebody tells them nothing.
        assert!(begins("@Theo", &of("com.apple.finder", "AXSearchField", "Search")));
    }

    #[test]
    fn a_text_goes_on_behind_what_was_written_for_the_same_words() {
        let there = |value: &str| holding(value, note());
        let field = note();
        let (first, second) = (("Train at nine, ", &field), ("platform  four. ", &field));
        for (before, value, goes_on) in [
            (&[first][..], "Train at nine,", true),
            (&[first, second], " Train at nine, platform four. ", true),
            // Nobody has told it yet.
            (&[first], "", true),
            // More stands there, or less.
            (&[first], "Train at nine, ask Theo", false),
            (&[first], "Also: Train at nine,", false),
            (&[first, second], "Train at nine,", false),
            (&[second, first], "Train at nine, platform four.", false),
            (&[], "Train at nine,", false),
        ] {
            assert_eq!(
                begins_after(before, "Ada", &[&there(value)]),
                goes_on,
                "{value:?} after {} lines",
                before.len()
            );
        }
        let elsewhere = [
            of(NOTES, "AXTextArea", "Recipes"),
            of(NOTES, "AXTextField", "Note"),
            of("com.apple.TextEdit", "AXTextArea", "Note"),
        ];
        for other in &elsewhere {
            let before = [("Train at nine, ", other)];
            assert!(
                !begins_after(&before, "Ada", &[&there("Train at nine,")]),
                "it went into {other:?}"
            );
        }
        // A search has to be empty, whoever wrote there.
        let search = of(NOTES, "AXSearchField", "Search");
        let before = [("night ", &search)];
        assert!(!begins_after(&before, "trains", &[&holding("night", search.clone())]));
    }

    /// Nobody is told more than its beginning.
    #[test]
    fn a_long_text_is_known_by_its_beginning() {
        let long = "The night train to Bern leaves from platform four. ".repeat(6);
        let told = clean(&long);
        assert_eq!(told.chars().count(), 200);
        let goes_on = |value: &str| begins_after(&[(long.as_str(), &note())], "Ada", &[&holding(value, note())]);
        assert!(goes_on(&told));
        assert!(!goes_on(&told[..100]), "the rest of it went somewhere else");
        assert!(!goes_on(&told.replacen("Bern", "Lugo", 1)));
    }

    #[test]
    fn a_mail_says_what_it_is_about_in_every_language() {
        for language in Language::ALL {
            for word in subject(language).split('|') {
                for name in [
                    word.to_owned(),
                    format!("{word}:"),
                    format!("{} :", word.to_uppercase()),
                ] {
                    assert!(is_subject(&of(MAIL, "AXTextField", &name)), "{name}");
                    assert!(!is_subject(&of(CHROME, "AXTextField", &name)), "{name} of a form");
                }
                let more = format!("{word} 2");
                assert!(!is_subject(&of(MAIL, "AXTextField", &more)), "{more}");
            }
        }
        assert!(is_subject(&of(MAIL, "AXTextField", "件名：")));
        assert!(!is_subject(&of(MAIL, "AXTextField", "")));
    }

    #[test]
    fn a_text_grows_where_half_of_it_does_no_harm() {
        const SEEN: &str = "somebody may see it being written";
        const SEARCHES: &str = "it searches or goes there while one writes";
        const NOBODY_KNOWS: &str = "nobody knows what happens there";
        for (field, why_not) in [
            (note(), None),
            (body(), None),
            (body_on_a_page(), None),
            (holding("Flour", note()), Some("something stands there")),
            (holding("Dear Ana", body()), Some("something stands there")),
            (of("net.whatsapp.WhatsApp", "AXTextArea", "Write a message"), Some(SEEN)),
            (of(NOTES, "AXTextArea", "Ask anything"), Some(SEEN)),
            (of(CHROME, "AXTextField", "Name"), Some(SEEN)),
            (of(CHROME, "AXTextArea", "Report"), Some(SEEN)),
            (of(MAIL, "AXTextField", "Subject:"), Some(SEEN)),
            (of(CHROME, "AXTextField", "Search messages"), Some(SEARCHES)),
            (of(CHROME, "AXTextField", "Address and search bar"), Some(SEARCHES)),
            (of("com.apple.Terminal", "AXTextArea", ""), Some("a terminal")),
            (of(CHROME, "AXSecureTextField", ""), Some("it hides what is in it")),
            (of(CHROME, "AXTextField", "Card number"), Some("it hides what is in it")),
            (of(NOTES, "AXButton", "New Note"), Some(NOBODY_KNOWS)),
            (of("com.apple.campo", "AXTextField", "Search"), Some(NOBODY_KNOWS)),
            (
                of("com.microsoft.VSCode", "AXTextArea", "Editor content"),
                Some(NOBODY_KNOWS),
            ),
        ] {
            let grows = why_not.map_or(Grows::Here, Grows::OutOfSight);
            assert_eq!(may_grow(&field), grows, "{field:?}");
            let is_for_a_text = matches!(kind(&field), Kind::Document | Kind::Body);
            // The two never disagree.
            assert_eq!(
                is_for_a_text && begins("Milk", &field),
                grows == Grows::Here,
                "{field:?}"
            );
        }
    }
}
