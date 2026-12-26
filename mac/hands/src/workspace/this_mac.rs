//! The services of this Mac.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use block2::RcBlock;
use dardo_lines::apps::is_terminal;
use dardo_lines::itself::Part;
use dardo_protocol::NotDone;
use dardo_system::Desk;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSImage, NSPasteboard, NSPasteboardTypePNG, NSRunningApplication, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{NSArray, NSData, NSError, NSString, NSURL, ns_string};

use super::{Itself, Opened, Opening, Workspace};
use crate::order::Refusal;
use crate::places::{self, Place, Places};
use crate::runs;

pub struct MacWorkspace {
    places: Places,
    desk: Arc<dyn Desk>,
    itself: Box<dyn Itself>,
}

impl MacWorkspace {
    pub fn new(desk: Arc<dyn Desk>, itself: Box<dyn Itself>) -> MacWorkspace {
        MacWorkspace {
            places: Places::of_this_mac(),
            desk,
            itself,
        }
    }

    fn open_itself(&self, part: Part, in_front: bool) -> Receiver<Option<Opened>> {
        let (told, opened) = mpsc::channel();
        let pid = std::process::id() as i32;
        // As it is called while it is in front.
        let name = self.desk.running(pid).map(|app| app.name).unwrap_or_default();
        let tell = move |window: Option<u32>| {
            let opened = window.map(|window| Opened {
                pid,
                name,
                in_dock: false,
                window: Some(window),
            });
            // Nobody listens any more when it took too long.
            let _ = told.send(opened);
        };
        self.itself.open(part, in_front, Box::new(tell));
        opened
    }
}

impl Workspace for MacWorkspace {
    fn find(&self, name: &str) -> Option<Place> {
        self.places.find(name, &*self.desk)
    }

    fn like(&self, name: &str) -> Vec<String> {
        self.places.like(name)
    }

    fn bundle_id(&self, app: &Path) -> Option<String> {
        places::bundle_id(app)
    }

    fn is_browser(&self, app: &Path) -> bool {
        ["https://example.com", "http://example.com"].iter().all(|page| {
            let page = link(page).expect("a link");
            let openers = NSWorkspace::sharedWorkspace().URLsForApplicationsToOpenURL(&page);
            let mut paths = openers.iter().filter_map(|opener| opener.to_file_path());
            paths.any(|opener| places::is_same(&opener, app))
        })
    }

    fn open(&self, what: &Opening, front: bool) -> Result<Receiver<Option<Opened>>, Refusal> {
        let failed = || Refusal::new(NotDone::OpenFailed);
        let mac = NSWorkspace::sharedWorkspace();
        let how = NSWorkspaceOpenConfiguration::configuration();
        how.setActivates(front);
        let (told, opened) = mpsc::channel();
        let done = RcBlock::new(move |app: *mut NSRunningApplication, _: *mut NSError| {
            // SAFETY: it is an app, or null when there was an error.
            let opened = unsafe { app.as_ref() }.map(|app| Opened {
                pid: app.processIdentifier(),
                name: app.localizedName().map(|name| name.to_string()).unwrap_or_default(),
                in_dock: app.activationPolicy() == NSApplicationActivationPolicy::Regular,
                window: None,
            });
            // Nobody listens any more when it took too long.
            let _ = told.send(opened);
        });
        let with = |urls: Retained<NSURL>, app: &NSURL| {
            let urls = NSArray::from_retained_slice(&[urls]);
            mac.openURLs_withApplicationAtURL_configuration_completionHandler(&urls, app, &how, Some(&done));
        };
        match what {
            Opening::Place(Place::App(app)) => {
                let app = file(app).ok_or_else(failed)?;
                mac.openApplicationAtURL_configuration_completionHandler(&app, &how, Some(&done));
            }
            // In the Finder, never in what a folder may have been set to.
            Opening::Place(Place::Folder(folder)) => {
                let finder = mac.URLForApplicationWithBundleIdentifier(ns_string!("com.apple.finder"));
                with(file(folder).ok_or_else(failed)?, &*finder.ok_or_else(failed)?);
            }
            Opening::Place(Place::File(document)) => {
                let document = file(document).ok_or_else(failed)?;
                let opener = mac.URLForApplicationToOpenURL(&document);
                let opener = opener.and_then(|opener| opener.to_file_path());
                let no_app = || Refusal::saying(NotDone::OpenFailed, "this computer has no app for such a file");
                // That would run it.
                if places::bundle_id(&opener.ok_or_else(no_app)?).is_some_and(|id| is_terminal(&id)) {
                    return Err(runs::refused());
                }
                mac.openURL_configuration_completionHandler(&document, &how, Some(&done));
            }
            Opening::Place(Place::Program(_)) => return Err(runs::refused()),
            Opening::Place(Place::Page(page)) => {
                let settings = file(Path::new(places::SETTINGS)).ok_or_else(failed)?;
                with(link(&page.link()).ok_or_else(failed)?, &settings);
            }
            Opening::Place(Place::Itself(part)) => return Ok(self.open_itself(*part, front)),
            Opening::Link { url, with: app } => {
                let url = link(url).ok_or_else(|| Refusal::new(NotDone::OpenInvalidUrl))?;
                match app {
                    Some(app) => with(url, &*file(app).ok_or_else(failed)?),
                    None => mac.openURL_configuration_completionHandler(&url, &how, Some(&done)),
                }
            }
        }
        Ok(opened)
    }

    /// Never by force: what is not saved would be lost.
    fn ends(&self, app: i32) -> bool {
        NSRunningApplication::runningApplicationWithProcessIdentifier(app).is_some_and(|app| app.terminate())
    }

    fn cancel_ours(&self) -> Receiver<bool> {
        let (told, asked) = mpsc::channel();
        let tell = move |asked| {
            // Nobody listens any more when it took too long.
            let _ = told.send(asked);
        };
        self.itself.cancel(Box::new(tell));
        asked
    }

    fn copy(&self, png: &[u8]) -> bool {
        let data = NSData::with_bytes(png);
        if NSImage::initWithData(NSImage::alloc(), &data).is_none() {
            return false;
        }
        let clipboard = NSPasteboard::generalPasteboard();
        clipboard.clearContents();
        // SAFETY: a name of the system, there for as long as the program runs.
        clipboard.setData_forType(Some(&data), unsafe { NSPasteboardTypePNG })
    }

    fn clipboard(&self) -> isize {
        NSPasteboard::generalPasteboard().changeCount()
    }
}

fn file(path: &Path) -> Option<Retained<NSURL>> {
    NSURL::from_file_path(path)
}

fn link(url: &str) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(url))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use dardo_system::Mac;
    use dardo_system::testing::FakeDesk;

    use super::super::Tell;
    use super::*;
    use crate::open_now::{apps_by_use, what_browsers_show};
    use crate::tabs::AppWindow;
    use crate::testing::NoWindows;
    use crate::web::field_with;

    /// Opens every window as number 12, and notes which. One of them asks something
    /// until any is open.
    #[derive(Clone, Default)]
    struct Windows(Arc<Mutex<Vec<(Part, bool)>>>);

    impl Itself for Windows {
        fn open(&self, part: Part, in_front: bool, tell: Tell) {
            self.0.lock().unwrap().push((part, in_front));
            tell(Some(12));
        }

        fn cancel(&self, tell: Box<dyn FnOnce(bool) + Send>) {
            tell(self.0.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn a_program_never_opens_by_its_path() {
        let mac = MacWorkspace::new(Arc::new(FakeDesk::new()), Box::new(Windows::default()));
        let program = Opening::Place(Place::Program("/nowhere/tidy.command".into()));
        let refused = mac.open(&program, true).unwrap_err();
        assert!(
            refused.error.starts_with("open_failed: it can run"),
            "{}",
            refused.error
        );
    }

    #[test]
    fn a_window_of_dardo_opens_in_dardo() {
        let (desk, windows) = (Arc::new(FakeDesk::new()), Windows::default());
        let pid = std::process::id() as i32;
        desk.open_app(pid, "Dardo", "org.example.dardo");
        let mac = MacWorkspace::new(desk, Box::new(windows.clone()));
        assert!(mac.cancel_ours().try_recv().unwrap(), "what it asked has gone");
        let history = Opening::Place(Place::Itself(Part::History));
        for front in [true, false] {
            let opened = mac.open(&history, front).unwrap().try_recv().unwrap();
            let expected = Opened {
                pid,
                name: "Dardo".into(),
                in_dock: false,
                window: Some(12),
            };
            assert_eq!(opened, Some(expected));
        }
        assert!(!mac.cancel_ours().try_recv().unwrap(), "it asked nothing");
        let asked = windows.0.lock().unwrap().clone();
        assert_eq!(asked, [(Part::History, true), (Part::History, false)]);
    }

    /// With the apps of this Mac. It prints how many there are and no name:
    /// `cargo test --release -p dardo-hands -- --ignored --nocapture browsers`
    #[test]
    #[ignore = "reads the browsers of this Mac, to measure"]
    fn asking_the_browsers_for_their_pages() {
        /// As long as an app gets in `open_now.rs`.
        const TELLS_WITHIN: Duration = Duration::from_millis(400);
        let desk = Arc::new(Mac);
        let mac = MacWorkspace::new(desk.clone(), Box::new(NoWindows));
        for _ in 0..10 {
            let start = Instant::now();
            let mut apps = apps_by_use(&*desk, None);
            let (all, listed) = (apps.len(), start.elapsed());
            let start = Instant::now();
            apps.retain(|app| app.path.as_ref().is_some_and(|path| mac.is_browser(path)));
            let (browsers, chosen) = (apps.len(), start.elapsed());
            let start = Instant::now();
            let open = what_browsers_show(&*desk, apps, |_| false);
            let asked = start.elapsed();
            let windows = || open.iter().flat_map(|open| &open.windows);
            let pages = windows().filter(|window| window.page.is_some()).count();
            let tabs: usize = windows().map(|window| window.tabs.len()).sum();
            println!("{all} apps: {listed:?}, {browsers} browsers: {chosen:?}");
            // Where the next link of a site can go into the same tab.
            let has_the_field = |window: &&AppWindow| {
                let page = window.page.as_deref();
                page.is_some_and(|page| field_with(page, &window.window, Instant::now() + TELLS_WITHIN).is_some())
            };
            let fields = windows().filter(has_the_field).count();
            let all = windows().count();
            println!("{all} windows, {pages} pages, {fields} fields with their address, {tabs} tabs: {asked:?}");
        }
    }
}
