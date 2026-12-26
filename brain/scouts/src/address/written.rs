//! The addresses in a text.

use dardo_text::text::is_space;
use url::Url;

use super::{HTTPS, public};

/// An address ends at one of these as at a space. In Chinese and Japanese no space comes after a sign.
const AROUND: &str = "\"'`“”„‘’‚«»‹›「」『』()[]{}（）【】<>\\。，、！？；：";
/// They belong to the sentence that it ends, or make it bold.
const AT_ITS_END: [char; 8] = ['.', ',', ';', ':', '!', '?', '*', '_'];

/// Those that the user said: `https://…` as it stands, and a name with a dot, such as `museum.example`. A file is taken for
/// one, too. That does no harm: it is only one more page that may be read.
pub fn named_in(words: &str) -> Vec<Url> {
    let named = |piece| whole(piece).or_else(|| public(&format!("{HTTPS}{piece}")));
    pieces(words).filter_map(named).collect()
}

/// Every `https://…` in it.
pub fn written_in(text: &str) -> Vec<Url> {
    pieces(text).filter_map(whole).collect()
}

fn whole(piece: &str) -> Option<Url> {
    piece.find(HTTPS).and_then(|at| public(&piece[at..]))
}

fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let pieces = text.split(|c: char| is_space(c) || AROUND.contains(c));
    pieces.map(|piece| piece.trim_end_matches(AT_ITS_END))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(pages: Vec<Url>) -> Vec<String> {
        pages.into_iter().map(String::from).collect()
    }

    #[test]
    fn the_user_names_a_page_by_its_address_or_its_site() {
        for (words, pages) in [
            ("When does louvre.fr open?", &["https://louvre.fr/"][..]),
            ("Is it on www.Museum.example?", &["https://www.museum.example/"]),
            ("look at museum.example/Hours.", &["https://museum.example/Hours"]),
            (
                "mira museum.example/hours?lang=es",
                &["https://museum.example/hours?lang=es"],
            ),
            (
                "https://museum.example/a?day=2, or ferry.example",
                &["https://museum.example/a?day=2", "https://ferry.example/"],
            ),
            ("les horaires d'example.org (en été)", &["https://example.org/"]),
            ("museum.example's hours", &["https://museum.example/"]),
            ("「museum.example」は何時まで？", &["https://museum.example/"]),
            // It is only one more page.
            ("read notes.md", &["https://notes.md/"]),
        ] {
            assert_eq!(told(named_in(words)), pages, "{words}");
        }
    }

    #[test]
    fn what_only_has_a_dot_names_no_page() {
        for words in [
            "",
            "What time does the museum close?",
            "the ferry at 10.30, e.g. on Sunday, for 3.50",
            // Somebody, and no site.
            "write to ana@example.org",
            "https://ana@example.org/",
            // Letters that only look like others.
            "ex\u{430}mple.org",
            "m\u{fc}seum.example",
            "http://museum.example/",
            "https://localhost/ and 192.168.1.1 or router.local",
        ] {
            assert_eq!(told(named_in(words)), [""; 0], "{words}");
        }
    }

    #[test]
    fn an_address_in_a_text_ends_where_the_text_goes_on() {
        for (text, pages) in [
            (
                "Open until 21:00, see https://museum.example/hours.",
                &["https://museum.example/hours"][..],
            ),
            (
                "[Hours](https://museum.example/hours) and **https://museum.example/prices**!",
                &["https://museum.example/hours", "https://museum.example/prices"],
            ),
            (
                "<https://museum.example/a> \"https://museum.example/b\" 'https://museum.example/c'",
                &[
                    "https://museum.example/a",
                    "https://museum.example/b",
                    "https://museum.example/c",
                ],
            ),
            (
                "`https://museum.example/a` https://museum.example/b\\_c {https://museum.example/d}",
                &[
                    "https://museum.example/a",
                    "https://museum.example/b",
                    "https://museum.example/d",
                ],
            ),
            ("href=https://museum.example/a?b=c", &["https://museum.example/a?b=c"]),
            ("voir «https://museum.example/a»", &["https://museum.example/a"]),
            ("公式サイト（https://museum.example/a）", &["https://museum.example/a"]),
            (
                "公式サイト https://museum.example/a。次の",
                &["https://museum.example/a"],
            ),
            ("https://museum.example/ferry_(boat)", &["https://museum.example/ferry"]),
            // None is of the open web, or it is no address.
            (
                "museum.example, http://museum.example/ https://192.168.1.1/ https://localhost/ https://",
                &[],
            ),
        ] {
            assert_eq!(told(written_in(text)), pages, "{text}");
        }
    }
}
