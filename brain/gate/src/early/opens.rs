//! What `open` opens while they still talk: a page of the settings, a window of Dardo, the draft of a mail, a page of the
//! web that only shows itself, a folder, a document, an app. It is a list of what may: a file of a kind that is not on it
//! waits, for some do something by being opened.

use std::sync::LazyLock;

use dardo_lines::itself::part_of;
use dardo_lines::links::{is_link, link_error};
use dardo_lines::paths::is_path;
use dardo_lines::settings::page_of;
use dardo_text::text::{lower, strip};
use regex::Regex;

use super::{Way, address};
use crate::linear::any_word;
use crate::words::{as_read, has, risky};

/// How the names of documents end that their app only shows. What is missing does more: a page (`html`, `svg`,
/// `webarchive`) runs what is in it, `ics` and `vcf` go into a calendar and an address book, a song goes into the library,
/// an archive unpacks, and a file with macros (`docm`, `xlsm`) runs them.
#[rustfmt::skip]
const DOCUMENTS: &[&str] = &[
    "pdf", "txt", "text", "md", "markdown", "rtf", "rtfd", "doc", "docx", "odt", "pages",
    "xls", "xlsx", "ods", "csv", "tsv", "numbers", "ppt", "pptx", "odp", "key", "epub",
    "png", "jpg", "jpeg", "heic", "heif", "gif", "tif", "tiff", "webp", "bmp",
    "log", "json", "xml", "yaml", "yml", "toml",
    "mov", "mp4", "m4v", "mkv", "webm",
];

/// Words in the name of an app that may do its work by being opened, "back up" also as "backup" and "back-up". Siri
/// listens, and would take their words for a request.
///
/// An app that somebody made from a script does its work like that, too, and its name says so at best. Only the app on the
/// Mac can see which ones are such, so it is there that they have to be refused.
#[rustfmt::skip]
const DOES_ITS_WORK: &[&str] = &[
    "siri", "screen saver", "install", "installer", "uninstall", "uninstaller", "update", "updater", "autoupdate",
    "back up", "erase", "reset", "restart", "reboot", "shut down", "log out", "sign out", "lock", "sleep", "migration",
    "run", "record", "recorder", "sync",
];

/// `None`: it waits.
pub(super) fn way(name: &str, to_read: bool) -> Option<Way> {
    let name = strip(name);
    match () {
        () if is_link(name) => of_link(name, to_read),
        // Before the settings: "~/settings/tidy.command" has their word in it, and is none of their pages.
        () if is_path(name) => is_only_shown(name).then_some(Way::Opens),
        () if page_of(name).is_some() || part_of(name).is_some() => Some(Way::Opens),
        () => is_harmless(name).then_some(Way::Opens),
    }
}

fn of_link(link: &str, to_read: bool) -> Option<Way> {
    let (scheme, _) = link.split_once(':')?;
    let is_right = link_error(link).is_none();
    match lower(scheme).as_str() {
        // It is a draft, and nobody sends it.
        "mailto" if is_right => Some(Way::Opens),
        "http" | "https" if is_right && address::only_shows(link) => {
            Some(if to_read { Way::Looks } else { Way::Opens })
        }
        _ => None,
    }
}

/// What lies at this path is a folder or a document. Without an ending it is a folder or a plain text: the app for the Mac
/// opens no program by its path.
fn is_only_shown(path: &str) -> bool {
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    // Keys and settings lie where a name begins with a dot, and after ".." the path says nothing of where it ends.
    if parts.clone().any(|part| part.starts_with('.')) {
        return false;
    }
    let ending = parts.next_back().and_then(|last| last.rsplit_once('.'));
    ending.is_none_or(|(_, ending)| DOCUMENTS.contains(&lower(ending).as_str()))
}

/// The name of an app or a folder, with no word in it for something that cannot be taken back.
fn is_harmless(name: &str) -> bool {
    static WORDS: LazyLock<Regex> = LazyLock::new(|| any_word(&DOES_ITS_WORK.join("|").replace(' ', r"[\s-]*")));
    // Of "notes/plan.pdf" nobody knows where it begins, so it is neither.
    let is_a_name = !name.contains(['/', '\\']);
    is_a_name && !risky(name) && !has(&WORDS, &as_read(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_shows_itself_and_does_no_more_opens() {
        for name in [
            "Notes",
            "Visual Studio Code",
            "Downloads",
            "la carpeta Música",
            "メモ",
            // Pages of the settings, whatever words they are called by.
            "Bluetooth settings",
            "Ajustes de Bluetooth",
            "Login Items settings",
            // Windows of Dardo.
            "Dardo",
            "el historial de Dardo",
            "mailto:ana@example.org?subject=Night%20trains",
            " MAILTO:ana@example.org ",
            // Folders and plain texts.
            "~",
            "/",
            "~/recipes",
            "~/my recipes/",
            "/trains/readme",
            " ~/recipes/bread.md ",
        ] {
            assert_eq!(way(name, false), Some(Way::Opens), "{name}");
        }
        for ending in DOCUMENTS {
            let capitals = ending.to_uppercase();
            for path in [
                format!("~/trains/plan.{ending}"),
                format!("/trains/v1.2/Plan.{capitals}"),
            ] {
                assert_eq!(way(&path, false), Some(Way::Opens), "{path}");
            }
        }
    }

    #[test]
    fn a_path_that_leads_to_more_than_a_document_waits() {
        for path in [
            // What is hidden, also where its name has the word for the settings in it.
            "~/.keys/notes.txt",
            "~/.keys/settings",
            "~/trains/.plan.pdf",
            // It ends somewhere else than it says.
            "~/recipes/../trains.txt",
            "~/./trains.txt",
            "~/..",
            // It does something by being opened.
            "~/cake.html",
            "~/cake.svg",
            "~/cake.webarchive",
            "~/trains.ics",
            "~/Theo.vcf",
            "~/night-train.mp3",
            "~/recipes.zip",
            "~/letter.docm",
            "~/costs.xlsm",
            "~/planner.dmg",
            "~/tidy.command",
            "~/settings/tidy.command",
            "~/dardo/tidy.command/settings.sh",
            "~/Planner.app",
            "~/Planner.app/",
            // Nobody knows such a kind.
            "~/sums.v2",
            "~/plan.",
        ] {
            assert_eq!(way(path, false), None, "{path}");
        }
    }

    /// Which pages only show themselves is said in `address`.
    #[test]
    fn a_page_opens_when_it_only_shows_itself() {
        for link in [
            "https://example.org/",
            "HTTP://example.org/recipes/bread",
            " https://example.org/logout",
        ] {
            let is_harmless = address::only_shows(strip(link));
            assert_eq!(way(link, false), is_harmless.then_some(Way::Opens), "{link}");
            assert_eq!(way(link, true), is_harmless.then_some(Way::Looks), "{link}");
        }
        for link in [
            // Something is wrong in it.
            "https://ana@example.org/",
            "https://example.org/a b",
            "https:example.org",
            "mailto:ana@example.org?cc=theo@example.org",
            "mailto:ana@example.org,theo@example.org",
            // It calls, or nobody knows what it does.
            "facetime:ana@example.org",
            "tel:+12025550143",
            "file:///trains/plan.pdf",
            "x-apple.systempreferences:com.apple.Sound-Settings.extension",
            "localhost:3000",
        ] {
            for to_read in [false, true] {
                assert_eq!(way(link, to_read), None, "{link}");
            }
        }
    }

    #[test]
    fn an_app_that_may_do_its_work_by_being_opened_waits() {
        for words in DOES_ITS_WORK {
            let (joined, hyphen) = (words.replace(' ', ""), words.replace(' ', "-"));
            for name in [
                words.to_string(),
                format!("Rail {joined}"),
                format!("{} 2", hyphen.to_uppercase()),
                format!("rail_{joined}"),
            ] {
                assert_eq!(way(&name, false), None, "{name}");
            }
        }
        for name in [
            "Send to Ana",
            "Delete old notes",
            "Pagar el tren",
            // With an accent, and with a letter that only looks like the one in Siri.
            "Résèt",
            "Ѕiri",
            // By its id.
            "com.apple.siri.launcher",
            // Nobody knows where these begin.
            "notes/plan.pdf",
            "C:\\trains\\tidy.bat",
        ] {
            assert_eq!(way(name, false), None, "{name}");
        }
        // Only whole words count.
        for name in ["Runes", "Clock", "Sleepy trains", "Blockades"] {
            assert_eq!(way(name, false), Some(Way::Opens), "{name}");
        }
    }
}
