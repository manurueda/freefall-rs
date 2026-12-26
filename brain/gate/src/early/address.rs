//! Whether a page may be asked for while the user still talks, by its address alone. To ask a site for a page is a
//! question to it, with all that the user is signed in to, and some sites do something when they hear it: they sign
//! out, unsubscribe, buy, vote. Nobody can list all of these, so this is a list of what may: a wrong no costs two
//! seconds, since the page opens when they have finished, and a wrong yes what they were working on.

mod hosts;
mod parts;
mod sites;
mod words;

use dardo_kernel::redact::holds_a_secret;
use dardo_lines::links::{decoded, link_error};
use url::Url;

pub use hosts::public;
use parts::{is_language, is_number, is_of_letters, is_place, is_title};
use sites::{OF_GITHUB, ONLY_HOME, SITES};

/// `link`: `https://…`, as `open` takes it.
pub fn only_shows(link: &str) -> bool {
    link_error(link).is_none() && (hosts::is_own_home(link) || public(link).is_some_and(|url| shows(&url)))
}

fn shows(url: &Url) -> bool {
    let path = url.path().strip_prefix('/').and_then(parts::of);
    let (Some(host), Some(path)) = (url.host_str(), path) else {
        return false;
    };
    let is_home = path.is_empty() && url.query().is_none() && url.fragment().is_none();
    match pages_of(host) {
        Some(pages) => is_home || pages.iter().any(|page| is_page(page, &path, url)),
        // `docs.new` makes a document by being opened, and a machine may do on its first page what it is there for.
        None if host.ends_with(".new") || has_a_machine(host) => false,
        None if is_below_a_known_one(host) => is_home,
        None => url.query().is_none() && only_tells(&path) && url.fragment().is_none_or(is_place),
    }
}

/// A part of its host is the name of one: `login.example.org`. The last two say only whose it is.
fn has_a_machine(host: &str) -> bool {
    host.rsplit('.').skip(2).any(words::is_a_machine)
}

/// On a site that nobody knows each part shows something by its name, and one at most is the title of a text.
fn only_tells(path: &[String]) -> bool {
    let is_known = |part: &str| words::shows(part) || is_language(part) || is_number(part, 4);
    let mut others = path.iter().filter(|part| !is_known(part));
    path.len() <= 6 && others.next().is_none_or(|part| is_title(part)) && others.next().is_none()
}

/// The pages in the row of a site. `None`: it is not known.
fn pages_of(host: &str) -> Option<&'static [&'static str]> {
    let bare = host.strip_prefix("www.").unwrap_or(host);
    if ONLY_HOME.iter().any(|hosts| hosts.split(' ').any(|name| name == bare)) {
        return Some(&[]);
    }
    let is_it = |hosts: &str| hosts.split(' ').any(|name| is_called(host, name));
    SITES.iter().find(|site| is_it(site.hosts)).map(|site| site.pages)
}

fn is_below_a_known_one(host: &str) -> bool {
    host.match_indices('.')
        .any(|(dot, _)| pages_of(&host[dot + 1..]).is_some())
}

/// `name`: a host as a row has it.
fn is_called(host: &str, name: &str) -> bool {
    let (host, name) = match name.strip_prefix("[www.]") {
        Some(name) => (host.strip_prefix("www.").unwrap_or(host), name),
        None => (host, name),
    };
    let (Some((first, rest)), Some((name, ends))) = (host.split_once('.'), name.split_once('.')) else {
        return false;
    };
    let is_first = match name {
        "*" => true,
        "WIKI" => (2..=12).contains(&first.len()) && first.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-'),
        name => name == first,
    };
    is_first && ends.split('|').any(|end| end == rest)
}

/// `page`: as a row has it.
fn is_page(page: &str, path: &[String], url: &Url) -> bool {
    let (page, places) = match page.split_once(" #") {
        Some((page, places)) => (page, Some(places)),
        None => (page, None),
    };
    let (way, names) = page.split_once(" ? ").unwrap_or((page, ""));
    let is_there = |place: &str| match places {
        Some(places) => {
            let place = parts::of(place);
            place.is_some_and(|place| places.split_whitespace().any(|way| leads_to(way, &place)))
        }
        None => is_place(place),
    };
    leads_to(way, path) && asks_only(names, url.query()) && url.fragment().is_none_or(is_there)
}

/// Part by part. `way`: a path or a place as a row has it.
fn leads_to(way: &str, path: &[String]) -> bool {
    let mut rest = path.iter();
    let fits = way.split('/').filter(|one| !one.is_empty()).all(|one| match one {
        "**" => rest.len() <= 12 && rest.by_ref().all(|part| is_any(part)),
        one => rest.next().is_some_and(|part| is_one(one, part)),
    });
    fits && rest.next().is_none()
}

/// `one`: a part as a row has it.
fn is_one(one: &str, part: &str) -> bool {
    let is_sign = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    match one {
        "N" => is_number(part, 12),
        "OWNER" => is_any(part) && !OF_GITHUB.split(' ').any(|own| own.eq_ignore_ascii_case(part)),
        "VIDEO" => part.len() == 11 && part.bytes().all(is_sign),
        "LANGUAGE" => is_language(part),
        "TITLE" => is_title(part),
        _ => match one.strip_suffix('*') {
            Some(start) => part.starts_with(start) && is_any(part),
            None => one.split('|').any(|word| word == part),
        },
    }
}

/// A colon leads to what is no page to read, as in `Special:UserLogout`.
fn is_any(part: &str) -> bool {
    part.chars().count() <= 100 && !part.contains(':')
}

/// Only the `names` of the row are in the query, each once, and those that have to be there are.
fn asks_only(names: &str, query: Option<&str>) -> bool {
    let mut left: Vec<&str> = names.split_whitespace().collect();
    let is_asked = |field: &str| {
        let Some((name, value)) = field.split_once('=') else {
            return false;
        };
        let at = left.iter().position(|one| one.split(['=', '!']).next() == Some(name));
        at.is_some_and(|at| is_value(left.swap_remove(at), value))
    };
    query.is_none_or(|query| query.split('&').all(is_asked)) && !left.iter().any(|one| one.contains('='))
}

/// `one`: its name as the row has it.
fn is_value(one: &str, value: &str) -> bool {
    let Some(value) = decoded(&value.replace('+', " ")) else {
        return false;
    };
    let is_right = one.split_once('=').is_none_or(|(_, only)| value == only);
    // "!w trains" goes on to an encyclopedia, from wherever it stands in a search, and "\trains" to what comes first.
    let leads_on = one.ends_with('!') && value.contains(['!', '\\']);
    let is_plain = is_of_letters(&value) && !value.contains(char::is_control) && !value.contains("://");
    is_right && !leads_on && is_plain && value.chars().count() <= 400 && !holds_a_secret(&value)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Row {
        address: String,
        shows: bool,
        why: String,
    }

    fn rows() -> Vec<Row> {
        let list = include_str!("../../tests/fixtures/early-pages/pages.jsonl");
        list.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn there_is_none(wrong: &[String]) {
        assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn every_page_of_the_list_shows_or_waits_as_it_says() {
        let rows = rows();
        let addresses: HashSet<&str> = rows.iter().map(|row| row.address.as_str()).collect();
        assert!(rows.len() >= 150);
        assert_eq!(addresses.len(), rows.len(), "one is there twice");
        let said = |row: &Row| match row.shows {
            true => format!("waits, and should not: {:?}, {}", row.address, row.why),
            false => format!("goes out, and must not: {:?}, {}", row.address, row.why),
        };
        let wrong = rows.iter().filter(|row| only_shows(&row.address) != row.shows);
        there_is_none(&wrong.map(said).collect::<Vec<_>>());
    }

    /// What no address reaches may be written wrong in the table, and nobody would know.
    #[test]
    fn each_host_and_each_page_of_the_table_is_tried() {
        let rows = rows();
        let shown = rows.iter().filter(|row| row.shows);
        let shown: Vec<Url> = shown.filter_map(|row| public(&row.address)).collect();
        let is_on = |url: &Url, name: &str| url.host_str().is_some_and(|host| is_called(host, name));
        let is_tried = |hosts: &str, page: &str| {
            shown.iter().any(|url| {
                let path = url.path().strip_prefix('/').and_then(parts::of);
                hosts.split(' ').any(|name| is_on(url, name)) && path.is_some_and(|path| is_page(page, &path, url))
            })
        };
        let mut missing: Vec<String> = vec![];
        for site in SITES {
            let hosts = site.hosts.split(' ');
            let hosts = hosts.filter(|name| !shown.iter().any(|url| is_on(url, name)));
            missing.extend(hosts.map(str::to_owned));
            let pages = site.pages.iter().filter(|page| !is_tried(site.hosts, page));
            missing.extend(pages.map(|page| format!("{} {page}", site.hosts)));
        }
        there_is_none(&missing);
    }

    #[test]
    fn a_query_with_anything_else_in_it_waits() {
        let rows = rows();
        let asked = rows.iter().filter(|row| row.shows && row.address.contains('?'));
        let mut wrong: Vec<String> = vec![];
        for address in asked.map(|row| row.address.as_str()) {
            let (_, query) = address.split_once('?').unwrap();
            let first = query.split('&').next().unwrap();
            let (name, _) = first.split_once('=').unwrap();
            // Once more, one more, nothing, no name, and a name in codes.
            for more in [first, "nobody=1", "", "=", "%71=1"] {
                wrong.push(format!("{address}&{more}"));
            }
            for value in [
                "https%3A%2F%2Fexample.org",
                "https://example.org",
                "my+password",
                &"a".repeat(401),
            ] {
                wrong.push(address.replacen(first, &format!("{name}={value}"), 1));
            }
        }
        assert!(wrong.len() > 300);
        wrong.retain(|address| only_shows(address));
        there_is_none(&wrong);
    }

    #[test]
    fn of_some_sites_only_the_home_page_shows() {
        for host in ONLY_HOME.iter().flat_map(|hosts| hosts.split(' ')) {
            for home in [format!("https://{host}"), format!("https://www.{host}/")] {
                assert!(only_shows(&home), "{home}");
            }
            for behind in ["about", "?q=trains", "#timetable", "the-night-trains-of-europe"] {
                let page = format!("https://{host}/{behind}");
                assert!(!only_shows(&page), "{page}");
            }
        }
    }

    #[test]
    fn each_limit_holds_on_both_of_its_sides() {
        type Page<'a> = &'a dyn Fn(usize) -> String;
        let many = |part: &str, count: usize| vec![part; count].join("/");
        // 26 words of five letters with a sign behind each, and one that fills it up.
        let title = |letters: usize| format!("{}{}", "train-".repeat(26), "a".repeat(letters - 156));
        let limits: [(usize, Page); 10] = [
            (160, &|n| format!("https://example.org/{}", title(n))),
            (24, &|n| format!("https://example.org/the-old-train-{}", "a".repeat(n))),
            (8, &|n| {
                format!("https://example.org/the-old-train-{}", &"1a".repeat(n)[..n])
            }),
            (4, &|n| format!("https://example.org/news/{}", "1".repeat(n))),
            (6, &|n| format!("https://example.org/{}", many("news", n))),
            (60, &|n| format!("https://example.org/#{}", "a".repeat(n))),
            (100, &|n| format!("https://en.wikipedia.org/wiki/{}", "é".repeat(n))),
            (12, &|n| format!("https://github.com/a/b/issues/{}", "1".repeat(n))),
            (12, &|n| format!("https://github.com/a/b/blob/{}", many("c", n))),
            (400, &|n| format!("https://www.google.com/search?q={}", "é".repeat(n))),
        ];
        for (longest, page) in limits {
            let [inside, outside] = [longest, longest + 1].map(page);
            assert!(only_shows(&inside), "{inside}");
            assert!(!only_shows(&outside), "{outside}");
        }
    }

    /// Whatever a model writes, or the half of it.
    #[test]
    fn nothing_is_too_odd_for_it() {
        let mut odd = vec![String::new()];
        for link in [
            "https://es.wikipedia.org/wiki/M%C3%A1laga?q=%F0%9F%9A%82#é",
            "https://www.google.com/search?q=León%20🚂&hl=es",
            "https://mail.google.com/mail/u/0/#search/%E2%82%AC+tren",
            "https://example.org/blog/the-night-trains-of-europe.html#early-history",
            "http://localhost:3000/",
        ] {
            // Also in the middle of a code, and of a letter with more than one byte.
            let cut = |end: usize| String::from_utf8_lossy(&link.as_bytes()[..end]).into_owned();
            odd.extend((0..=link.len()).map(cut));
            for sign in ["%", "\\", "/", "\0", "🚂", ":", "@", "[", "#?", "%C3"] {
                odd.extend([8, 12, 20, link.len()].map(|at| format!("{}{sign}{}", &link[..at], &link[at..])));
            }
        }
        for start in [
            "https://example.org",
            "https://github.com/",
            "https://",
            "http://localhost",
            "",
        ] {
            for sign in ["/", "%", "-", ".", "?", "#", "&", "=", "a/", "é", "%C3", "%2F"] {
                odd.push(format!("{start}{}", sign.repeat(1000)));
            }
        }
        assert!(odd.len() > 500);
        for link in &odd {
            let is_read = hosts::is_own_home(link) || public(link).is_some();
            assert!(!only_shows(link) || is_read, "{link:?}");
        }
    }
}
