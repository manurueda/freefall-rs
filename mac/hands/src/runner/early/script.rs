//! Which app is a script that somebody saved as an app. It does its work as soon as it opens.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// In `Contents` of what Automator, the Script Editor and "Add to Dock" of Shortcuts make. One of them is enough.
const SIGNS: [&str; 7] = [
    "document.wflow",
    "MacOS/Automator Application Stub",
    "MacOS/Application Stub",
    "MacOS/applet",
    "MacOS/droplet",
    "Resources/Scripts/main.scpt",
    "MacOS/ShortcutDroplet",
];

/// Platypus leaves both of them. Any app may have one.
const OF_PLATYPUS: [&str; 2] = ["Resources/AppSettings.plist", "Resources/script"];

/// `app`: its folder. One that nobody can look into may be a script, too.
pub fn is_script(app: &Path) -> bool {
    let contents = app.join("Contents");
    let has = |file: &&str| may_be_file(&contents.join(file));
    fs::read_dir(&contents).is_err() || SIGNS.iter().any(has) || OF_PLATYPUS.iter().all(has)
}

/// Also when the Mac does not say what is there.
fn may_be_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(it) => it.is_file(),
        Err(why) => why.kind() != ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    use tempfile::TempDir;

    use super::*;

    const OWN: &str = "Contents/MacOS/Tidy up";

    fn app_with(files: &[&str]) -> TempDir {
        let app = tempfile::tempdir().unwrap();
        for file in files {
            let file = app.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        app
    }

    #[test]
    fn a_script_that_was_saved_as_an_app_shows_by_what_is_in_it() {
        for (files, is_one) in [
            (&[OWN, "Contents/document.wflow"][..], true),
            (&["Contents/MacOS/Automator Application Stub"], true),
            (&["Contents/MacOS/Application Stub"], true),
            (&["Contents/MacOS/applet"], true),
            (&["Contents/MacOS/droplet"], true),
            (&[OWN, "Contents/Resources/Scripts/main.scpt"], true),
            (&["Contents/MacOS/ShortcutDroplet"], true),
            (
                &[OWN, "Contents/Resources/AppSettings.plist", "Contents/Resources/script"],
                true,
            ),
            (&[OWN], false),
            (&[OWN, "Contents/Resources/AppSettings.plist"], false),
            (&[OWN, "Contents/Resources/script"], false),
            // A program is a file, and is nowhere else.
            (&[OWN, "Contents/MacOS/applet/readme"], false),
            (&[OWN, "Contents/Resources/applet"], false),
        ] {
            assert_eq!(is_script(app_with(files).path()), is_one, "{files:?}");
        }
    }

    #[test]
    fn what_nobody_can_look_into_may_be_a_script() {
        let app = app_with(&[OWN]);
        for closed in ["Contents", "Contents/MacOS"] {
            let allow = |mode| fs::set_permissions(app.path().join(closed), Permissions::from_mode(mode)).unwrap();
            allow(0o000);
            let is_one = is_script(app.path());
            allow(0o700);
            assert!(is_one, "{closed}");
        }
        assert!(!is_script(app.path()));
        assert!(is_script(app_with(&["Tidy up"]).path()), "it has no such folder");
        assert!(is_script(&app.path().join("gone")));
    }
}
