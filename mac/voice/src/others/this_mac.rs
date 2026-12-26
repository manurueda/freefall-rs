//! Follows the programs that Core Audio tells of.

use std::ffi::c_void;
use std::mem;
use std::path::Path;
use std::process;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use dardo_system::Process;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSBundle, NSString, ns_string};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{Look, News, follow, next};
use crate::core_audio::{ANYTHING, INPUTS, Listener, Object, PID, PROGRAMS, Property, SYSTEM, USES_INPUT};
use crate::whom::{Whom, whom};

/// They are followed for as long as this lives.
pub struct Others {
    news: Sender<News>,
}

impl Others {
    /// Whom the user talks to: at once, and each time that they are others.
    pub fn watch() -> (Others, UnboundedReceiver<Vec<Whom>>) {
        Others::watch_as(whom_in)
    }

    /// `who`: one that uses a microphone, if it counts.
    fn watch_as(who: impl Fn(Object) -> Option<Whom> + Send + 'static) -> (Others, UnboundedReceiver<Vec<Whom>>) {
        let (told, them) = unbounded_channel();
        let (news, changes) = channel();
        let bell = news.clone();
        let work = move || {
            let _list = listen(SYSTEM, &PROGRAMS, &bell);
            let mut programs = vec![];
            let look = || autoreleasepool(|_| look(&mut programs, &bell, &who));
            follow(look, |limit| next(&changes, limit), &told);
        };
        // Without a thread nobody tells of them, and everything else works.
        let _ = thread::Builder::new().name("others".into()).spawn(work);
        (Others { news }, them)
    }
}

impl Drop for Others {
    fn drop(&mut self) {
        let _ = self.news.send(News::Over);
    }
}

fn look(programs: &mut Vec<(Object, Listener)>, bell: &Sender<News>, who: impl Fn(Object) -> Option<Whom>) -> Look {
    let mut look = Look::nobody();
    let there = SYSTEM.list(&PROGRAMS);
    programs.retain(|(program, _)| there.contains(program));
    for program in there {
        if !programs.iter().any(|(known, _)| *known == program) {
            programs.push((program, listen(program, &ANYTHING, bell)));
            // What it does in this moment may be no news yet.
            look.sure = false;
        }
    }
    for (program, _) in programs {
        let uses_one = program.get(&USES_INPUT) == Some(1);
        look.add(uses_one, !program.list(&INPUTS).is_empty(), || who(*program));
    }
    look
}

fn listen<T: ?Sized>(object: Object, property: &Property<T>, bell: &Sender<News>) -> Listener {
    let bell = bell.clone();
    Listener::new(object, property, move || {
        let _ = bell.send(News::Changed);
    })
}

/// `None`: it is this app itself, or nobody.
fn whom_in(program: Object) -> Option<Whom> {
    let pid = program.get(&PID)?;
    let owner = owner(pid).unwrap_or(pid);
    if [pid, owner].contains(&(process::id() as i32)) {
        return None;
    }
    // One that has ended may still be in the list.
    let file = Process::program(pid)?;
    let owner = Process::program(owner).unwrap_or_else(|| file.clone());
    whom(&file, &owner, name)
}

/// The program that one works for, as macOS itself counts it when it asks for
/// a permission: a page in Safari hears through a program of the system, whose
/// file says nothing of Safari. No header has this function. `None`: this
/// macOS has it no more, or it does not say.
fn owner(pid: i32) -> Option<i32> {
    type Owner = unsafe extern "C" fn(i32) -> i32;
    // SAFETY: a name goes in, and an address or nothing comes out.
    let found = unsafe {
        libc::dlsym(
            libc::RTLD_DEFAULT,
            c"responsibility_get_pid_responsible_for_pid".as_ptr(),
        )
    };
    // SAFETY: the function of that name takes the id of a process and gives
    // one.
    let owner = (!found.is_null()).then(|| unsafe { mem::transmute::<*mut c_void, Owner>(found)(pid) });
    owner.filter(|owner| *owner > 0)
}

/// What an app calls itself.
fn name(app: &Path) -> Option<String> {
    let app = NSBundle::bundleWithPath(&NSString::from_str(app.to_str()?))?;
    let keys = [ns_string!("CFBundleDisplayName"), ns_string!("CFBundleName")];
    let mut names = keys.into_iter().filter_map(|key| {
        let name = app.objectForInfoDictionaryKey(key)?;
        Some(name.downcast_ref::<NSString>()?.to_string())
    });
    names.find(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use super::*;

    #[test]
    fn they_are_told_at_once_and_until_nobody_wants_to_know() {
        let (others, mut them) = Others::watch();
        let first = them.blocking_recv().unwrap();
        assert!(first.iter().all(|who| !who.to_string().is_empty()), "{first:?}");
        drop(others);
        while them.blocking_recv().is_some() {}
    }

    #[test]
    fn who_starts_a_helper_is_asked_for_it() {
        let mut helper = Command::new("/bin/sleep").arg("9").spawn().unwrap();
        assert_eq!(owner(helper.id() as i32), owner(process::id() as i32));
        helper.kill().unwrap();
        helper.wait().unwrap();
        assert_eq!(owner(-1), None);
    }

    #[test]
    fn an_app_has_the_name_that_it_shows() {
        let folder = tempfile::tempdir().unwrap();
        let called = |file: &str, names: &str| {
            let app = folder.path().join(file);
            fs::create_dir_all(app.join("Contents")).unwrap();
            let info = format!("<plist version=\"1.0\"><dict>{names}</dict></plist>");
            fs::write(app.join("Contents/Info.plist"), info).unwrap();
            name(&app)
        };
        let file = "<key>CFBundleName</key><string>zoom.us</string>";
        let shown = "<key>CFBundleDisplayName</key><string>Zoom</string>";
        assert_eq!(called("a.app", &format!("{file}{shown}")).as_deref(), Some("Zoom"));
        assert_eq!(called("b.app", file).as_deref(), Some("zoom.us"));
        assert_eq!(called("c.app", ""), None);
        assert_eq!(name(&folder.path().join("none.app")), None);
    }

    /// Call somebody, dictate or record meanwhile. It tells the program of
    /// each, and whom that makes.
    #[test]
    #[ignore = "tells for as long as it is let who uses a microphone of this Mac"]
    fn who_uses_one_can_be_followed() {
        let file = |program: Object| Process::program(program.get(&PID)?);
        let (_others, mut them) = Others::watch_as(move |program| {
            let file = file(program).unwrap_or_default();
            Some(Whom::App(format!("{}: {:?}", file.display(), whom_in(program))))
        });
        while let Some(them) = them.blocking_recv() {
            println!("{them:#?}");
        }
    }
}
