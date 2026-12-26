//! The other programs that use a microphone of this Mac, as Core Audio tells
//! it. None is opened for it, and macOS wants no permission.

#[cfg(target_os = "macos")]
mod this_mac;

use std::sync::mpsc::Receiver;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use crate::whom::Whom;
#[cfg(target_os = "macos")]
pub use this_mac::Others;

/// It looks again after this when it cannot rely on news, then after twice
/// that, and so on.
const SOON: Duration = Duration::from_millis(50);
/// But not less often than this.
const SELDOM: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum News {
    Changed,
    /// Nobody wants to know any more.
    Over,
}

/// What Core Audio says at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Look {
    /// Whom the user talks to.
    them: Vec<Whom>,
    /// There will be news when that changes.
    sure: bool,
}

/// `news`: waits for some, for so long or for ever.
fn follow(
    mut look: impl FnMut() -> Look,
    mut news: impl FnMut(Option<Duration>) -> Option<News>,
    told: &UnboundedSender<Vec<Whom>>,
) {
    let (mut before, mut wait) = (None, SOON);
    loop {
        let Look { them, sure } = look();
        if before.as_ref() != Some(&them) {
            let _ = told.send(them.clone());
            before = Some(them);
        }
        wait = match news((!sure).then_some(wait)) {
            Some(News::Over) => return,
            Some(News::Changed) => SOON,
            None => (wait * 2).min(SELDOM),
        };
    }
}

/// Many come at once, and one look is enough for them.
fn next(changes: &Receiver<News>, limit: Option<Duration>) -> Option<News> {
    let first = match limit {
        Some(limit) => changes.recv_timeout(limit).ok(),
        None => changes.recv().ok(),
    };
    first.into_iter().chain(changes.try_iter()).max()
}

impl Look {
    fn nobody() -> Self {
        Look {
            them: vec![],
            sure: true,
        }
    }

    /// `has_one`: a device with a microphone is among those of the program.
    ///
    /// Only of that is there news, on macOS 27, and of nothing else that has
    /// to do with microphones. It comes a moment before the microphone is in
    /// use, and there is none when a program begins to use that of a headset
    /// on which it plays something, nor when the second of two uses ends. In
    /// each of these cases the two do not agree.
    fn add(&mut self, uses_one: bool, has_one: bool, who: impl FnOnce() -> Option<Whom>) {
        if (uses_one || has_one)
            && let Some(who) = who()
        {
            self.sure &= uses_one == has_one;
            // An app may have several programs.
            if uses_one && !self.them.contains(&who) {
                self.them.push(who);
                self.them.sort();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::iter;
    use std::sync::mpsc::channel;

    use tokio::sync::mpsc::unbounded_channel;

    use super::*;

    const NOBODY: &[&str] = &[];
    const ZOOM: &[&str] = &["Zoom"];

    fn apps(names: &[&str]) -> Vec<Whom> {
        names.iter().map(|name| Whom::App(name.to_string())).collect()
    }

    /// The looks that it takes, and what comes when it waits after each: how
    /// long it waits, and what it tells.
    fn follows(looks: &[(&[&str], bool)], news: &[Option<News>]) -> (Vec<Option<Duration>>, Vec<Vec<Whom>>) {
        let (mut looks, mut news, mut waits) = (looks.iter(), news.iter(), vec![]);
        let (told, mut them) = unbounded_channel();
        let look = || {
            let (names, sure) = looks.next().unwrap();
            Look {
                them: apps(names),
                sure: *sure,
            }
        };
        let wait = |limit| {
            waits.push(limit);
            *news.next().unwrap()
        };
        follow(look, wait, &told);
        (waits, iter::from_fn(|| them.try_recv().ok()).collect())
    }

    #[test]
    fn it_waits_for_news_and_tells_what_is_new() {
        let (changed, over) = (Some(News::Changed), Some(News::Over));
        let looks = [(NOBODY, true), (ZOOM, true), (ZOOM, true), (NOBODY, true)];
        let (waits, told) = follows(&looks, &[changed, changed, changed, over]);
        assert_eq!(waits, [None; 4], "it does not look by itself");
        assert_eq!(told, [vec![], apps(ZOOM), vec![]]);
    }

    /// The news of a call comes a moment before it hears.
    #[test]
    fn it_looks_again_by_itself_while_it_cannot_rely_on_news() {
        let (changed, over) = (Some(News::Changed), Some(News::Over));
        let looks = [(NOBODY, true), (NOBODY, false), (NOBODY, false), (ZOOM, true)];
        let (waits, told) = follows(&looks, &[changed, None, None, over]);
        let limit = |ms| Some(Duration::from_millis(ms));
        assert_eq!(waits, [None, limit(50), limit(100), None]);
        assert_eq!(told, [vec![], apps(ZOOM)]);

        // An app that plays something on a headset may do so for hours.
        let mut news = [None; 9];
        (news[7], news[8]) = (changed, over);
        let (waits, _) = follows(&[(NOBODY, false); 9], &news);
        assert_eq!(waits, [50, 100, 200, 400, 800, 1600, 2000, 2000, 50].map(limit));
    }

    #[test]
    fn only_of_the_devices_of_a_program_is_there_news() {
        for (uses_one, has_one, counts, them, sure) in [
            (false, false, true, NOBODY, true),
            (true, true, true, ZOOM, true),
            (false, true, true, NOBODY, false),
            (true, false, true, ZOOM, false),
            (true, true, false, NOBODY, true),
            (false, true, false, NOBODY, true),
        ] {
            let mut look = Look::nobody();
            look.add(uses_one, has_one, || counts.then(|| Whom::App("Zoom".into())));
            assert_eq!((look.them, look.sure), (apps(them), sure));
        }
    }

    #[test]
    fn an_app_with_several_programs_is_one() {
        let mut look = Look::nobody();
        for name in ["Zoom", "FaceTime", "Zoom"] {
            look.add(true, true, || Some(Whom::App(name.into())));
        }
        assert_eq!(look.them, apps(&["FaceTime", "Zoom"]));
    }

    #[test]
    fn many_news_are_one_and_the_end_is_not_missed() {
        let (news, changes) = channel();
        for one in [News::Changed, News::Changed] {
            news.send(one).unwrap();
        }
        assert_eq!(next(&changes, None), Some(News::Changed));
        assert_eq!(next(&changes, Some(Duration::ZERO)), None);
        for one in [News::Changed, News::Over, News::Changed] {
            news.send(one).unwrap();
        }
        assert_eq!(next(&changes, None), Some(News::Over));
    }
}
