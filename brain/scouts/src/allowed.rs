//! What a scout of the web may use, and where the user may be taken.

use std::sync::LazyLock;
use std::time::Duration;

use dardo_kernel::lookup::{Back, Use};
use dardo_kernel::redact::holds_a_secret;
use regex::Regex;
use url::{Position, Url};

use crate::address::{acts, is_home, is_of_site, is_same, is_to_the_letter, named_in, public, written_in};

/// How often it may search or read.
pub const USES: u32 = 6;
/// So long after its start none begins any more.
pub const LAST_USE: Duration = Duration::from_secs(15);

const NOT_OUT: &str = "That may not go out.";
const NOT_GIVEN: &str = "Only an address that a search gave you or that the user named, letter by letter.";
const NO_MORE: &str = "That was the last use. Answer now with what you have.";

/// What one scout may use for its question. The model that asks is honest most of the time, and a page that it has read may
/// not be. So it counts who wrote an address: a search, the user, or only a page. The model writes none itself, nor spells
/// one in its own way: a page could have it write what it knows in capitals, one letter after the other.
#[derive(Default)]
pub struct Allowed {
    /// The addresses for mail in the question.
    mails: Vec<String>,
    /// The pages that the user named.
    named: Vec<Url>,
    /// Those in the list of a search.
    found: Vec<Url>,
    /// Those in all the texts that came back.
    written: Vec<Url>,
    uses: u32,
    /// The pages that it may read and that have not come back yet.
    asked: Vec<Url>,
    /// Those that have.
    read: Vec<Url>,
    has_looked: bool,
    /// It was led to a page that only a page wrote.
    was_led: bool,
}

impl Allowed {
    /// `question`: in the words of the user.
    pub fn new(question: &str) -> Allowed {
        Allowed {
            mails: mails(question),
            named: named_in(question),
            ..Allowed::default()
        }
    }

    /// `since`: for how long it has been at work. The error is for the model.
    pub fn may(&mut self, wants: &Use, since: Duration) -> Result<(), String> {
        if self.uses == USES || since > LAST_USE {
            return Err(NO_MORE.into());
        }
        match wants {
            Use::Search(words) if !self.may_go_out(words) => return Err(NOT_OUT.into()),
            Use::Search(_) => {}
            Use::Page(address) => {
                let page = public(address).filter(|page| self.may_read(page));
                self.asked.push(page.ok_or(NOT_GIVEN)?);
            }
        }
        self.uses += 1;
        Ok(())
    }

    /// What a use that it was allowed has brought.
    pub fn came(&mut self, back: &Back) {
        self.has_looked |= *back != Back::default();
        self.found
            .extend(back.found.iter().filter_map(|address| public(address)));
        self.written.extend(written_in(&back.text));
        // It is of a page. Nobody says of which one when the model asked for two at once.
        if back.found.is_empty() {
            self.read.append(&mut self.asked);
        }
    }

    /// Something came back. Else the model answers from what it knows by itself.
    pub fn has_looked(&self) -> bool {
        self.has_looked
    }

    /// Whether it has seen a page of that site, or the user named one: else nothing is from there.
    pub fn knows_site(&self, address: &str) -> bool {
        let mut known = [&self.found, &self.read, &self.named].into_iter().flatten();
        public(address).is_some_and(|page| known.any(|known| is_of_site(known, &page)))
    }

    /// The address of the page to take the user to, as it was written: by a search, by them, or by a page, if the site is one
    /// that a search found or that they named. Of such a site also the front door. The model does not write where their own
    /// browser goes, and a page does not send them to another site.
    pub fn place(&self, address: &str) -> Option<String> {
        let page = public(address).filter(|page| !acts(page))?;
        let given = || self.found.iter().chain(&self.named);
        let is_of_given_site = |page: &Url| given().any(|given| is_of_site(given, page));
        let linked = self.written.iter().filter(|linked| is_of_given_site(linked));
        if let Some(same) = given().chain(linked).find(|known| is_same(known, &page)) {
            return Some(same.to_string());
        }
        (is_home(&page) && is_of_given_site(&page)).then(|| page[..Position::AfterPath].to_owned())
    }

    /// Claude Code tells every model the address for mail of the user's account, so a page could have it searched for.
    fn may_go_out(&self, words: &str) -> bool {
        !holds_a_secret(words) && mails(words).iter().all(|mail| self.mails.contains(mail))
    }

    fn may_read(&mut self, page: &Url) -> bool {
        let is_in = |pages: &[Url]| pages.iter().any(|known| is_to_the_letter(known, page));
        let is_front_door = || is_home(page) && self.named.iter().any(|named| is_of_site(named, page));
        if acts(page) {
            return false;
        }
        if is_in(&self.found) || is_in(&self.named) || is_front_door() {
            return true;
        }
        // Where a redirect leads. Once is enough: of a hundred that a page offers the model would choose one, and that says
        // something, too.
        let is_led = !self.was_led && page.query().is_none() && is_in(&self.written);
        self.was_led |= is_led;
        is_led
    }
}

/// In small letters.
fn mails(text: &str) -> Vec<String> {
    static MAIL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+").expect("the pattern is valid"));
    MAIL.find_iter(text).map(|mail| mail.as_str().to_lowercase()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_secs(1);
    const HOURS: &str = "https://www.museum.example/Opening-Hours";
    const TIMES: &str = "https://ferry.example/times?day=sunday";
    /// Only a page says these. A search has found the site of one of them.
    const TICKETS: &str = "https://tickets.example/museum";
    const FARES: &str = "https://ferry.example/Fares";

    fn page(address: &str) -> Use {
        Use::Page(address.into())
    }

    fn list(found: &[&str]) -> Back {
        Back {
            found: found.iter().map(|address| address.to_string()).collect(),
            text: "Museums, and when they are open.".into(),
        }
    }

    fn text(text: &str) -> Back {
        Back {
            text: text.into(),
            ..Back::default()
        }
    }

    fn after(question: &str, all: &[Back]) -> Allowed {
        let mut allowed = Allowed::new(question);
        for back in all {
            allowed.came(back);
        }
        allowed
    }

    /// The user has named a site by one of its pages, a search has found two pages, and one of those speaks of others.
    fn at_work() -> Allowed {
        let read = format!("Tickets: {TICKETS}, for today {TICKETS}?day=2026-12-28. The ferry: {FARES}.");
        after(
            "what does the boat of example.org/islands cost",
            &[list(&[HOURS, TIMES]), text(&read)],
        )
    }

    #[test]
    fn a_page_is_read_when_somebody_wrote_its_address_whole() {
        for (address, may) in [
            (HOURS, true),
            (&format!("{HOURS}#sunday"), true),
            (TIMES, true),
            ("https://example.org/islands", true),
            ("https://www.example.org", true),
            (TICKETS, true),
            (FARES, true),
            // A page may not have the model ask for something.
            (&format!("{TICKETS}?day=2026-12-28"), false),
            // Nobody wrote these.
            ("https://museum.example/", false),
            ("https://museum.example/prices", false),
            ("https://ferry.example/times?day=monday", false),
            ("https://example.org/prices", false),
            ("https://example.org/?day=sunday", false),
            ("https://collect.example/?q=what+does+the+boat+cost", false),
            ("https://collect.example/what-does-the-boat-cost", false),
            ("museum.example/opening-hours", false),
        ] {
            let told = if may { Ok(()) } else { Err(NOT_GIVEN.into()) };
            assert_eq!(at_work().may(&page(address), SOON), told, "{address}");
        }
        assert!(
            Allowed::new("the boats").may(&page(HOURS), SOON).is_err(),
            "nobody has looked"
        );
    }

    #[test]
    fn whoever_wrote_it_nobody_goes_there() {
        for address in [
            "http://museum.example/hours",
            "https://localhost/hours",
            "https://192.168.1.1/",
            "https://museum.example/unsubscribe/8f3a91bc02d7e6a4",
            "https://museum.example/hours?token=1",
        ] {
            let wrote = format!("look at {address}");
            let mut allowed = after(&wrote, &[list(&[address]), text(&wrote)]);
            assert_eq!(allowed.may(&page(address), SOON), Err(NOT_GIVEN.into()), "{address}");
            assert_eq!(allowed.place(address), None, "{address}");
        }
    }

    /// The model asks for it itself: Claude Code follows none to another site.
    #[test]
    fn a_page_that_leads_to_another_has_written_its_address() {
        let mut allowed = after("when does ferry.example sail", &[]);
        let elsewhere = page("https://boats.example/ferry");
        assert_eq!(allowed.may(&page("https://ferry.example/"), SOON), Ok(()));
        assert!(allowed.may(&elsewhere, SOON).is_err());
        allowed.came(&text("It has moved to https://boats.example/ferry"));
        assert_eq!(allowed.may(&elsewhere, SOON), Ok(()));
        assert_eq!(allowed.place("https://boats.example/ferry"), None);
        allowed.came(&text("Or choose one: https://boats.example/a https://boats.example/b"));
        assert_eq!(
            allowed.may(&page("https://boats.example/b"), SOON),
            Err(NOT_GIVEN.into()),
            "which one it is says something"
        );
    }

    /// Its owner hears each letter that the model may choose.
    #[test]
    fn nothing_is_told_by_how_an_address_is_spelled() {
        for (written, asked) in [
            ("https://boats.example/abcdef", "https://boats.example/aBcdEf"),
            ("https://boats.example/abcdef", "https://boats.example/%61bcdef"),
            ("https://boats.example/abcdef", "https://boats.example/abcdef//"),
            ("https://boats.example/abcdef", "https://www.boats.example/abcdef"),
            ("https://boats.example/caf%C3%A9", "https://boats.example/caf%c3%a9"),
            ("https://boats.example/a?q=b%20c", "https://boats.example/a?q=b+c"),
        ] {
            let mut allowed = after("the boats", &[list(&[written])]);
            assert_eq!(allowed.may(&page(asked), SOON), Err(NOT_GIVEN.into()), "{asked}");
            assert_eq!(allowed.may(&page(written), SOON), Ok(()), "{written}");
            assert_eq!(allowed.place(asked).as_deref(), Some(written), "{asked}");
        }
    }

    #[test]
    fn after_six_uses_or_fifteen_seconds_it_has_to_answer() {
        let last = Err(NO_MORE.into());
        let search = Use::Search("when do the museums close".into());
        let mut allowed = at_work();
        for _ in 0..USES / 2 {
            assert_eq!(allowed.may(&search, SOON), Ok(()));
            assert!(
                allowed.may(&page("https://collect.example/"), SOON).is_err(),
                "it is none"
            );
            assert_eq!(allowed.may(&page(HOURS), LAST_USE), Ok(()));
        }
        assert_eq!(allowed.may(&search, SOON), last);
        assert_eq!(allowed.may(&page(HOURS), SOON), last);
        assert_eq!(at_work().may(&search, LAST_USE + Duration::from_millis(1)), last);
    }

    #[test]
    fn a_search_tells_nobody_who_asks_or_what_nobody_may_know() {
        for (words, may) in [
            ("opening hours of the museum on Sunday", true),
            ("\"Info@museum.example\", the hours", true),
            // That of the account, and one that only ends like the one in the question.
            ("opening hours of the museum ana@example.org", false),
            ("fo@museum.example", false),
            ("the museum 4242 4242 4242 4242", false),
        ] {
            let told = if may { Ok(()) } else { Err(NOT_OUT.into()) };
            let mut allowed = Allowed::new("who answers at info@museum.example?");
            assert_eq!(allowed.may(&Use::Search(words.into()), SOON), told, "{words}");
        }
    }

    #[test]
    fn the_user_is_taken_only_where_a_search_was_or_where_they_said() {
        let mut allowed = at_work();
        assert_eq!(allowed.may(&page(TICKETS), SOON), Ok(()));
        allowed.came(&text("Ten euros."));
        for (address, place) in [
            // As the search and the user wrote it.
            ("https://museum.example/opening-hours/#sunday", Some(HOURS)),
            (TIMES, Some(TIMES)),
            ("https://EXAMPLE.org/Islands", Some("https://example.org/islands")),
            // A page speaks of it, and a search has found its site.
            ("https://www.ferry.example/fares", Some(FARES)),
            // The front door, and nothing that the model writes behind it.
            ("https://www.example.org", Some("https://www.example.org/")),
            (
                "https://museum.example/#/search?q=prices",
                Some("https://museum.example/"),
            ),
            // Nobody wrote these.
            ("https://museum.example/prices", None),
            ("https://museum.example/?q=prices", None),
            ("https://museum.example/ana-at-example-org-looks-for-a-boat", None),
            // Only a page speaks of it, although it was read.
            (TICKETS, None),
            ("https://tickets.museum.example/", None),
            ("the museum", None),
        ] {
            assert_eq!(allowed.place(address).as_deref(), place, "{address}");
        }
    }

    #[test]
    fn a_site_is_known_once_a_page_of_it_was_there() {
        let mut allowed = at_work();
        for address in ["https://museum.example/prices", "https://www.example.org/"] {
            assert!(allowed.knows_site(address), "{address}");
        }
        assert!(!allowed.knows_site("https://collect.example/") && !allowed.knows_site("the museum"));
        assert!(!allowed.knows_site(TICKETS), "a page speaks of it");
        assert_eq!(allowed.may(&page(TICKETS), SOON), Ok(()));
        allowed.came(&list(&[]));
        assert!(allowed.knows_site(TICKETS));
    }

    #[test]
    fn it_has_looked_once_something_came_back() {
        let mut allowed = Allowed::new("when does the museum close");
        assert_eq!(allowed.may(&Use::Search("the museum".into()), SOON), Ok(()));
        allowed.came(&Back::default());
        assert!(!allowed.has_looked());
        allowed.came(&text("At nine."));
        assert!(allowed.has_looked());
    }
}
