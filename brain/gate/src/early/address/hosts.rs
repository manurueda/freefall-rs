//! Whose computer answers an address, as its text says: one of the open net, or one that is near the user. Their
//! router, their own programs and the machines of their company do things for whoever asks from inside, and nobody
//! can list all the ways to write their names. So this is a list of what may, too: a plain name, read in one way only.

use dardo_text::text::is_printable_char;
use url::Url;

/// How names end in a network at home or at work, and those that stand for this computer or for nothing.
const NEAR: &str = "local localhost localdomain internal intranet lan home corp private test invalid onion home.arpa";
/// Names of the open net that lead to the user's own computer, into a network or to a router, and what is below them.
const LEADS_IN: &str = "nip.io sslip.io xip.io localtest.me lvh.me vcap.me lacolhost.com ts.net ngrok.io ngrok.app \
     ngrok-free.app ngrok.dev trycloudflare.com loca.lt serveo.net fritz.box easy.box speedport.ip my.router \
     routerlogin.net routerlogin.com tplinkwifi.net tplinkmodem.net miwifi.com";

/// The page of the open net that this address is. It takes the text, because `Url` mends what is wrong in one, and then
/// nobody can see it any more. `None`: it is another one, or not just what stands there.
pub fn public(address: &str) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?;
    // With a name before the host or a port behind it these are not the same.
    let is_alone = url.authority() == host;
    (is_alone && is_of_the_open_net(host) && written_out(address)? == url.as_str()).then_some(url)
}

/// The first page of a program on this computer: `http://localhost:3000`. Who writes one opens it all day.
/// `link`: with a port that is one, if it has any.
pub(super) fn is_own_home(link: &str) -> bool {
    let link = link.to_ascii_lowercase();
    let Some(host) = link.strip_prefix("http://").or_else(|| link.strip_prefix("https://")) else {
        return false;
    };
    let host = host.strip_suffix('/').unwrap_or(host);
    let (name, port) = host.split_once(':').unwrap_or((host, ""));
    ["localhost", "127.0.0.1"].contains(&name) && port.bytes().all(|b| b.is_ascii_digit())
}

/// The address as `Url` writes one that it has not mended: its scheme and host in small letters, without the port that
/// goes without saying, a `/` behind a bare host, and codes for the letters behind it that are not of ASCII.
fn written_out(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let usual_port = match scheme.as_str() {
        "http" => ":80",
        "https" => ":443",
        _ => return None,
    };
    let (host, behind) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = host.to_ascii_lowercase();
    let host = host.strip_suffix(usual_port).unwrap_or(&host);
    let behind = if behind.is_empty() { "/" } else { behind };
    let mut out = format!("{scheme}://{host}");
    for c in behind.chars() {
        match c {
            _ if c.is_ascii() => out.push(c),
            _ if is_printable_char(c) => out.extend(c.encode_utf8(&mut [0; 4]).bytes().map(|b| format!("%{b:02X}"))),
            // Nobody sees that it is there.
            _ => return None,
        }
    }
    Some(out)
}

/// Small letters, digits and hyphens, with a dot between them. An address in numbers ends in one.
fn is_of_the_open_net(host: &str) -> bool {
    let is_sign = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    // What begins with `xn--` stands for letters that can look like those of another name.
    let is_odd =
        |part: &str| part.is_empty() || part.starts_with('-') || part.ends_with('-') || part.starts_with("xn--");
    let is_plain = host.split('.').all(|part| !is_odd(part) && part.bytes().all(is_sign));
    let ends_in_letters = |(_, last): (&str, &str)| last.bytes().all(|b| b.is_ascii_lowercase());
    let is_or_is_below = |name: &str| {
        host.strip_suffix(name)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    let is_near = [NEAR, LEADS_IN]
        .iter()
        .any(|names| names.split(' ').any(is_or_is_below));
    is_plain && host.rsplit_once('.').is_some_and(ends_in_letters) && !is_near
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Row {
        address: String,
        public: bool,
        why: String,
    }

    #[test]
    fn every_host_of_the_list_is_what_it_says() {
        let list = include_str!("../../../tests/fixtures/early-pages/hosts.jsonl");
        let rows: Vec<Row> = list.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert!(rows.len() > 70);
        let wrong: Vec<String> = rows
            .iter()
            .filter(|row| public(&row.address).is_some() != row.public)
            .map(|row| format!("{:?}: it says {}, and it is {}", row.address, !row.public, row.why))
            .collect();
        assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn it_reads_just_what_stands_there() {
        for (address, read) in [
            ("https://example.org", "https://example.org/"),
            ("HTTP://Example.ORG:80/About", "http://example.org/About"),
            ("https://example.org/?q=León", "https://example.org/?q=Le%C3%B3n"),
            (
                "https://example.org/wiki/Málaga#é",
                "https://example.org/wiki/M%C3%A1laga#%C3%A9",
            ),
            ("https://example.org/a%2fb%zz", "https://example.org/a%2fb%zz"),
            ("https://example.org/a//b/", "https://example.org/a//b/"),
        ] {
            assert_eq!(public(address).as_ref().map(Url::as_str), Some(read), "{address}");
        }
        for mended in [
            " https://example.org/",
            "https://example.org/ ",
            "https://example.org/a b",
            "https://example.org/a\nb",
            "https://example.org\\a",
            "https://example.org/a\\b",
            "https://example.org/a/../b",
            "https://example.org/a/./b",
            "https://example.org/a/%2E%2e/b",
            "https://example.org/a/..",
            "https://example.org?q=a",
            "https://example.org#a",
            "https://example.org/<a>",
            "https://@example.org/",
            "https://example.org:/",
            "https://example.org:0443/",
            "https://example.org:80/",
            "https:////example.org/",
            // Unseen between two letters.
            "https://example.org/a\u{200b}b",
            "https://example.org/a\u{202e}b",
        ] {
            assert_eq!(public(mended), None, "{mended:?}");
        }
    }

    #[test]
    fn a_name_counts_from_a_dot_on() {
        for near in [
            "lan",
            "a.lan",
            "a.b.home.arpa",
            "ts.net",
            "a.b.ts.net",
            "my.router",
            "a.b.localhost",
        ] {
            assert_eq!(public(&format!("https://{near}/")), None, "{near}");
        }
        for far in [
            "alan.example",
            "plan.org",
            "home.example",
            "lan.example.org",
            "its.net",
            "example.arpa",
        ] {
            assert!(public(&format!("https://{far}/")).is_some(), "{far}");
        }
    }

    #[test]
    fn the_first_page_of_a_program_here_is_no_page_of_the_open_net() {
        for link in [
            "http://localhost",
            "http://localhost/",
            "HTTP://LocalHost:3000",
            "https://localhost:8443/",
            "http://127.0.0.1:8080/",
        ] {
            assert!(is_own_home(link) && public(link).is_none(), "{link}");
        }
        for link in [
            "localhost:3000",
            "ftp://localhost/",
            "http://localhost:3000/a",
            "http://localhost:3000//",
            "http://localhost:3000/?a=b",
            "http://localhost?a",
            "http://localhost/#a",
            "http://localhost.example.org/",
            "http://a.localhost/",
            "http://a@localhost/",
            "http://127.0.0.11/",
            "http://10.0.0.7/",
        ] {
            assert!(!is_own_home(link), "{link}");
        }
    }
}
