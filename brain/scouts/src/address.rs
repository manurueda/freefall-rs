//! Which address is meant, and whether it is a page of the open web.

mod acts;
mod written;

use dardo_lines::links::{decoded, link_error};
use dardo_text::text::{is_space, len, lower};
use url::{Position, Url};

pub use self::acts::acts;
pub use self::written::{named_in, written_in};

const HTTPS: &str = "https://";
/// In characters. A longer one carries something.
const LONGEST: usize = 2000;

/// Nothing that ends in one of these names is a page of the open web.
const INSIDE: [&str; 7] = [
    // This computer.
    "localhost localdomain",
    // The network of a home or of a company.
    "local lan home home.arpa corp internal intranet private",
    // Their router answers to these.
    "fritz.box easy.box speedport.ip my.router routerlogin.net routerlogin.com tplinkwifi.net tplinkmodem.net miwifi.com",
    // The whole world knows these, and they lead to this computer, or to the number that stands before them.
    "nip.io sslip.io xip.io localtest.me lvh.me vcap.me lacolhost.com",
    // The way into a home, with a certificate of its own, so that `https` is no help.
    "plex.direct ui.direct quickconnect.to myfritz.net synology.me duckdns.org nabu.casa",
    // The way into somebody's computer.
    "ts.net ngrok.io ngrok.app ngrok.dev ngrok-free.app ngrok-free.dev trycloudflare.com loca.lt serveo.net lhr.life \
     localhost.run bore.pub pagekite.me",
    // For tests, and of another net.
    "test invalid onion",
];

/// The page at that address, if it is one of the open web, and nothing on this computer, in their network or on the way
/// into somebody's. Claude Code fetches whatever it is allowed, also `https://192.168.1.1/`: nothing else stops it.
///
/// What is written counts first, and then what `url` makes of it. That mends what a browser mends, such as
/// `https:/a.example` or a tab in the middle, and reads `0x7f.1` as this computer.
pub fn public(address: &str) -> Option<Url> {
    let host = address.strip_prefix(HTTPS)?.split(['/', '?', '#']).next()?;
    // The others that a browser mends are refused by `open`, too.
    let is_mended = |c: char| is_space(c) || "`^{}".contains(c);
    let is_right = is_name(host.strip_suffix(":443").unwrap_or(host))
        && len(address) <= LONGEST
        && !address.contains(is_mended)
        && link_error(address).is_none();
    let page = Url::parse(address).ok().filter(|_| is_right)?;
    page.domain().is_some_and(is_outside).then_some(page)
}

/// Letters, digits and `-`, with a dot in it. The last part has only letters, so it is no number in any way to write one,
/// and more than one, so it is no "e.g.".
fn is_name(host: &str) -> bool {
    let is_part = |part: &str| {
        let is_plain = part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        is_plain && !part.is_empty() && !part.starts_with('-') && !part.ends_with('-')
    };
    let is_last = |part: &str| part.len() > 1 && part.bytes().all(|b| b.is_ascii_alphabetic());
    host.rsplit_once('.')
        .is_some_and(|(parts, last)| parts.split('.').all(is_part) && is_last(last))
}

/// `host`: as `url` writes it, in small letters.
fn is_outside(host: &str) -> bool {
    // A name in the letters of another script, which can look like those of another name.
    let is_foreign = host.split('.').any(|part| part.starts_with("xn--"));
    let mut inside = INSIDE.iter().flat_map(|names| names.split(' '));
    let is_below = |rest: &str| rest.is_empty() || rest.ends_with('.');
    !is_foreign && !inside.any(|name| host.strip_suffix(name).is_some_and(is_below))
}

/// Whether both are the same page, however somebody writes it. They are `public`: nobody looks at their scheme or port.
pub fn is_same(a: &Url, b: &Url) -> bool {
    let bare = |page: &Url| lower(path(page).trim_end_matches('/'));
    is_of_site(a, b) && bare(a) == bare(b) && a.query_pairs().eq(b.query_pairs())
}

/// Whether the site hears the same of both, letter by letter. It never hears what stands behind the `#`.
pub fn is_to_the_letter(a: &Url, b: &Url) -> bool {
    a[..Position::AfterQuery] == b[..Position::AfterQuery]
}

/// The front door of its site.
pub fn is_home(page: &Url) -> bool {
    page.path() == "/" && page.query().is_none()
}

pub fn is_of_site(a: &Url, b: &Url) -> bool {
    site(a) == site(b)
}

/// The host, as people say it.
pub fn site(page: &Url) -> &str {
    let host = page.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}

/// As people read it: `%C3%A9` is `é`.
fn path(page: &Url) -> String {
    decoded(page.path()).unwrap_or_else(|| page.path().into())
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    /// Whoever judges the lines goes by the same table.
    #[test]
    fn every_address_of_the_table_is_what_it_says() {
        let table = include_str!("../tests/fixtures/hosts.jsonl").lines();
        let rows: Vec<Value> = table.map(|row| serde_json::from_str(row).unwrap()).collect();
        assert!(rows.len() > 70);
        for row in &rows {
            let address = row["address"].as_str().unwrap();
            assert_eq!(public(address).is_some(), row["public"], "{address}: {}", row["why"]);
        }
        // "a way into somebody's computer: ngrok.io, loca.lt" names more of that kind.
        let named = rows.iter().filter_map(|row| row["why"].as_str()?.split_once(": "));
        let hosts: Vec<&str> = named.flat_map(|(_, hosts)| hosts.split(", ")).collect();
        assert!(hosts.len() > 15);
        for host in hosts {
            for address in [format!("https://{host}/"), format!("https://a.{host}/b")] {
                assert_eq!(public(&address), None, "{address}");
            }
        }
    }

    #[test]
    fn an_address_is_written_as_it_should_be() {
        for (address, page) in [
            ("https://museum.example", "https://museum.example/"),
            ("https://museum.example?day=2", "https://museum.example/?day=2"),
            (
                "https://Museum.example:443/Hours#sunday",
                "https://museum.example/Hours#sunday",
            ),
            ("https://museum.example/caf\u{e9}", "https://museum.example/caf%C3%A9"),
            (
                "https://museum.example/@ferry/a%20b",
                "https://museum.example/@ferry/a%20b",
            ),
            // Only what ends in such a name is inside.
            ("https://localhost.example/", "https://localhost.example/"),
            ("https://mylvh.me/", "https://mylvh.me/"),
        ] {
            assert_eq!(public(address), Some(url(page)), "{address}");
        }
        for address in [
            "",
            "museum.example",
            "http://museum.example/",
            " https://museum.example/",
            "https://museum.example/ ",
            "https://museum.example/a b",
            "https://museum.example/a\tb",
            "https://museum.example/a\nb",
            "https://museum.example/a\\b",
            "https://museum.example/{a}",
            "https://museum.example/a^b`",
            "https://museum.example/a\u{200b}b",
            "https://museum.example/a%0Ab",
            "https://museum.example/100%",
            "https://museum.example\\@example.org/",
            "https://museum.example:/",
            "https://museum.example:0443/",
            "https://museum.example.:443/",
            "https://museum..example/",
            "https://museum-.example/",
            "https://museum.e/",
            "https://XN--bcher-kva.example/",
        ] {
            assert_eq!(public(address), None, "{address:?}");
        }
    }

    #[test]
    fn a_long_address_carries_something() {
        let begins = "https://museum.example/";
        let long = |letters: usize| format!("{begins}{}", "a".repeat(letters - begins.len()));
        assert!(public(&long(LONGEST)).is_some());
        assert_eq!(public(&long(LONGEST + 1)), None);
    }

    #[test]
    fn a_page_is_the_same_however_it_is_written() {
        for (a, b) in [
            ("https://museum.example", "https://museum.example/"),
            ("https://www.Museum.example/Hours/", "https://museum.example/hours"),
            (
                "https://museum.example/hours#sunday",
                "https://museum.example/hours#monday",
            ),
            ("https://museum.example/caf%C3%A9", "https://museum.example/CAFÉ"),
            (
                "https://museum.example/ferry_%28boat%29",
                "https://museum.example/ferry_(boat)",
            ),
            (
                "https://museum.example/a?q=caf%c3%a9",
                "https://museum.example/a/?q=café",
            ),
            ("https://museum.example/a?", "https://museum.example/a"),
            // That code stands for nothing.
            ("https://museum.example/100%", "https://museum.example/100%/"),
        ] {
            assert!(is_same(&url(a), &url(b)) && is_same(&url(b), &url(a)), "{a} {b}");
        }
        for (a, b) in [
            ("https://museum.example/hours", "https://example.org/hours"),
            ("https://tickets.museum.example/hours", "https://museum.example/hours"),
            ("https://museum.example/hours", "https://museum.example/"),
            ("https://museum.example/hours", "https://museum.example/hours/sunday"),
            ("https://museum.example/a?day=2", "https://museum.example/a"),
            ("https://museum.example/a?day=2", "https://museum.example/a?day=3"),
            ("https://museum.example/a?room=a", "https://museum.example/a?room=A"),
            // An `&` in a value is no other question.
            ("https://museum.example/a?q=b%26c=d", "https://museum.example/a?q=b&c=d"),
        ] {
            assert!(!is_same(&url(a), &url(b)) && !is_same(&url(b), &url(a)), "{a} {b}");
        }
    }

    #[test]
    fn to_the_letter_is_what_the_site_hears() {
        let hours = url("https://museum.example/caf%C3%A9?q=b%20c");
        for same in [
            "https://MUSEUM.example:443/caf\u{e9}?q=b%20c",
            "https://museum.example/caf%C3%A9?q=b%20c#sunday",
        ] {
            assert!(is_to_the_letter(&hours, &url(same)), "{same}");
        }
        for other in [
            "https://museum.example/Caf%C3%A9?q=b%20c",
            "https://museum.example/%63af%C3%A9?q=b%20c",
            "https://museum.example/caf%c3%a9?q=b%20c",
            "https://museum.example/caf%C3%A9/?q=b%20c",
            "https://museum.example/caf%C3%A9?q=b+c",
            "https://museum.example/caf%C3%A9?q=b%20c&",
            "https://www.museum.example/caf%C3%A9?q=b%20c",
        ] {
            assert!(!is_to_the_letter(&hours, &url(other)), "{other}");
        }
    }

    #[test]
    fn a_site_is_its_host_without_www() {
        for (a, b, is_it) in [
            (
                "https://www.museum.example/hours",
                "https://MUSEUM.example/?day=2",
                true,
            ),
            ("https://museum.example/", "https://museum.example.org/", false),
            ("https://tickets.museum.example/", "https://museum.example/", false),
            ("https://notmuseum.example/", "https://museum.example/", false),
        ] {
            assert_eq!(is_of_site(&url(a), &url(b)), is_it, "{a} {b}");
        }
        assert_eq!(site(&url("https://www.Museum.example/hours")), "museum.example");
        assert_eq!(site(&url("https://tickets.museum.example/")), "tickets.museum.example");
    }
}
