//! Pages that do something for whoever holds their address.

use dardo_text::text::len;
use url::Url;

use super::path;

/// What such a page does, or what lets somebody in there.
const ACTS: &str = "token key sig signature auth code action cmd confirm unsubscribe optout vote delete remove cancel \
                    approve accept reject verify activate reset login logout signout buy checkout order pay donate";
/// The fewest characters of a key, and the signs that one has in it.
const KEY: usize = 16;
const SIGNS: &str = "-_.~+/=";

/// Whether a look at that page may be enough to have something done, as with the link in a mail that takes somebody off a
/// list. Nobody reads such a one or is taken there.
pub fn acts(address: &Url) -> bool {
    let path = path(address);
    let has = |is_one: fn(&str) -> bool| path.split('/').any(is_one);
    let mut asks = address.query_pairs();
    asks.any(|(name, value)| is_an_act(&name) || looks_like_a_key(&value))
        || has(is_an_act) && (has(looks_like_a_key) || address.query().is_some())
}

fn is_an_act(name: &str) -> bool {
    ACTS.split(' ').any(|act| act.eq_ignore_ascii_case(name))
}

/// Long, with letters and digits mixed: `8f3a91bc02d7e6a4`. Words and numbers that are joined are none, as in
/// `opening-hours-2026`, nor is a day with its hour or what somebody looks for: those have other signs in them.
fn looks_like_a_key(text: &str) -> bool {
    let is_sign = |c: char| SIGNS.contains(c);
    let is_mixed = |word: &str| word.contains(char::is_alphabetic) && word.contains(char::is_numeric);
    let mut pieces = text.split(|c: char| !c.is_alphanumeric() && !is_sign(c));
    pieces.any(|piece| len(piece) >= KEY && piece.split(is_sign).any(is_mixed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "d43f5443-d676-f857-0904-0199ca8d9b74";

    fn of(rest: &str) -> Url {
        Url::parse(&format!("https://museum.example{rest}")).unwrap()
    }

    #[test]
    fn a_page_that_does_something_is_known_by_its_address() {
        for name in ACTS.split(' ') {
            assert!(acts(&of(&format!("/news?lang=en&{name}=1"))), "{name}");
        }
        for rest in [
            "/news?Unsubscribe",
            // A key in what it asks.
            "/news?u=8f3a91bc02d7e6a4",
            &format!("/news?u={ID}"),
            "/news?u=Ab3dE-9kLm_0pQr5",
            "/news?u=q1W2e3R%2F4t5Y6u%3D%3D",
            "/news?u=ana:8f3a91bc02d7e6a4",
            // One beside what it does.
            "/unsubscribe/8f3a91bc02d7e6a4",
            "/news/8f3a91bc02d7e6a4/Confirm/",
            &format!("/vote%2F{ID}"),
            // It says for whom.
            "/unsubscribe?u=482&list=all",
        ] {
            assert!(acts(&of(rest)), "{rest}");
        }
    }

    #[test]
    fn a_page_that_only_looks_like_one_is_a_page_like_any_other() {
        for rest in [
            "/",
            // A key alone, a word alone, and only a part of a word.
            &format!("/event/{ID}?lang=en"),
            "/en/vote",
            "/orders/8f3a91bc02d7e6a4",
            // Words and numbers.
            "/order/opening-hours-in-summer-2026",
            "/search?q=opening-hours-in-summer-2026",
            "/search?title=Museums_of_the_2026_summer",
            "/search?q=trains+after+5pm+to+the+museum",
            "/search?q=12345678901234567890",
            "/trains?at=2026-12-28T10:00:00Z&from=museum",
            "/order/caf%C3%A9-with-a-long-name-behind-it",
            // Short of a key by one.
            "/news?u=8f3a91bc02d7e6a",
        ] {
            assert!(!acts(&of(rest)), "{rest}");
        }
    }
}
