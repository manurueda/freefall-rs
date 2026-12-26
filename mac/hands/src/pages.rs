//! The pages of System Settings. The Mac says itself which there are: each has
//! an id for its link, and a name in every language. So has each of those inside
//! of the one for privacy, where the user says what apps may do.

#[cfg(target_os = "macos")]
mod this_mac;

use dardo_text::unicode::lower_without_marks;

/// Between the halves of a name: "Date and Time", "Fecha y hora".
const AND: [&str; 5] = ["and", "y", "e", "et", "und"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    id: String,
    /// In every language, each in its [`halves`].
    names: Vec<Vec<String>>,
}

impl Page {
    pub fn link(&self) -> String {
        format!("x-apple.systempreferences:{}", self.id)
    }

    /// In whatever language and spelling: "wifi" is "Wi-Fi".
    pub fn is_called(&self, name: &str) -> bool {
        let wanted = halves(name).concat();
        self.names.iter().any(|name| name.concat() == wanted)
    }

    /// One of its halves is what somebody wants to set: "display" for
    /// "Displays", "dock" for "Desktop & Dock".
    fn is_about(&self, subject: &str) -> bool {
        let wanted = halves(subject).concat();
        let is_it = |half: &String| is_plural(half, &wanted) || is_plural(&wanted, half);
        self.names.iter().flatten().any(is_it)
    }

    /// Whether the other one is inside of it.
    pub fn holds(&self, other: &Page) -> bool {
        other.id.split_once('?').is_some_and(|(holder, _)| holder == self.id)
    }

    /// What else a name says that has the one of this page in it, before that or
    /// behind it: "camera" for "Privacy: Camera".
    fn beside(&self, name: &str) -> Vec<String> {
        let whole = halves(name).concat();
        let own = self.names.iter();
        let own = own.flat_map(|name| name.iter().cloned().chain([name.concat()]));
        let rests = own.flat_map(|own| {
            let rests = [whole.strip_prefix(&*own), whole.strip_suffix(&*own)];
            rests.map(|rest| rest.map(str::to_owned))
        });
        rests.flatten().collect()
    }

    /// Beside "Privacy", the word of its place is as good as its name: what all know
    /// as "Accessibility" has another one in macOS 27. The `namesake` outside, a page
    /// of that name too, has the word in every language.
    fn is_there(&self, name: &str, namesake: Option<&Page>) -> bool {
        let place = self.id.rsplit('_').next().unwrap_or_default().to_lowercase();
        self.is_called(name) || name == place || namesake.is_some_and(|page| page.is_called(&place))
    }
}

/// All that this Mac has, each with those inside of it. Only an update of the
/// system changes them.
pub struct Pages(Vec<(Page, Vec<Page>)>);

impl Pages {
    /// The page of that name, all of it.
    pub fn called(&self, name: &str) -> Option<&Page> {
        self.only(|page| page.is_called(name))
    }

    /// The page for the settings of that.
    pub fn about(&self, subject: &str) -> Option<&Page> {
        self.called(subject)
            .or_else(|| self.only(|page| page.is_about(subject)))
    }

    /// The page for that inside of another one, whose name may be beside it. Some
    /// are called as a page of their own, or as an app: whoever asks looks for
    /// these first.
    pub fn inside(&self, subject: &str) -> Option<&Page> {
        only(self.0.iter().flat_map(|(holder, inside)| {
            let beside = holder.beside(subject).into_iter();
            let beside: Vec<_> = beside.map(|name| (self.called(&name), name)).collect();
            let is_there = move |page: &Page| beside.iter().any(|(namesake, name)| page.is_there(name, *namesake));
            inside
                .iter()
                .filter(move |page| page.is_called(subject) || is_there(page))
        }))
    }

    fn only(&self, is_it: impl Fn(&Page) -> bool) -> Option<&Page> {
        only(self.0.iter().map(|(page, _)| page).filter(|page| is_it(page)))
    }
}

/// Two are none.
fn only<'a>(mut found: impl Iterator<Item = &'a Page>) -> Option<&'a Page> {
    found.next().filter(|_| found.next().is_none())
}

/// See [`halves`]. Each only once.
fn in_halves(names: &[String]) -> Vec<Vec<String>> {
    let names = names.iter().map(|name| halves(name));
    let mut names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
    names.sort();
    names.dedup();
    names
}

/// Each in small letters, in one piece and without accents: "Wi-Fi" has one,
/// "wifi", and "Date & Time" has two.
fn halves(name: &str) -> Vec<String> {
    let name = lower_without_marks(name).replace('&', " and ");
    let words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let words: Vec<&str> = words.collect();
    let halves = words.split(|word| AND.contains(word)).map(|half| half.concat());
    halves.filter(|half| !half.is_empty()).collect()
}

/// Or the same: "displays" of "display", "notificaciones" of "notificacion".
fn is_plural(many: &str, one: &str) -> bool {
    many.strip_prefix(one).is_some_and(|end| ["", "s", "es"].contains(&end))
}

/// What the tests of this crate have instead of the Mac's own.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn page(id: &str, name: &str) -> Page {
        let names = vec![halves(name)];
        Page { id: id.into(), names }
    }

    /// One with a "?" in its id is inside of the one before that.
    pub fn pages(known: Vec<Page>) -> Pages {
        let inside = |holder: &Page| known.iter().filter(|page| holder.holds(page)).cloned().collect();
        let outside = known.iter().filter(|page| !page.id.contains('?'));
        Pages(outside.map(|page| (page.clone(), inside(page))).collect())
    }
}
