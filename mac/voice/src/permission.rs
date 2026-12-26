//! What macOS lets this app do. Reading it never opens a window of the system.

#[cfg(target_os = "macos")]
mod this_mac;

#[cfg(target_os = "macos")]
pub use this_mac::ask_for_speech;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    /// To see the screen.
    Screen,
    /// To read other apps, and to click and type in them.
    Accessibility,
    Microphone,
    /// For Apple's speech recognition.
    Speech,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Allowed,
    /// Accessibility, for the apps that the user chose and no other.
    SomeApps,
    NotAsked,
    /// Of the screen and accessibility macOS only says that it does not allow
    /// them: it may not have asked yet.
    Denied,
    /// By a profile or Screen Time: the user cannot change it.
    Restricted,
}

impl Permission {
    fn can_ask(self, access: Access) -> bool {
        match self {
            Permission::Screen | Permission::Accessibility => access == Access::Denied,
            Permission::Microphone | Permission::Speech => access == Access::NotAsked,
        }
    }
}

/// `any`: macOS lets it use one app or more. `all`: whether that is every app,
/// or `None` where macOS knows no difference.
fn accessibility_of(any: bool, all: impl FnOnce() -> Option<bool>) -> Access {
    match any {
        false => Access::Denied,
        true if all() == Some(false) => Access::SomeApps,
        true => Access::Allowed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_asks_once_and_then_the_user_goes_to_its_settings() {
        for permission in [Permission::Microphone, Permission::Speech] {
            assert!(permission.can_ask(Access::NotAsked));
            for decided in [Access::Allowed, Access::Denied, Access::Restricted] {
                assert!(!permission.can_ask(decided));
            }
        }
    }

    #[test]
    fn an_app_is_in_the_settings_of_the_screen_only_after_it_asked() {
        for permission in [Permission::Screen, Permission::Accessibility] {
            assert!(permission.can_ask(Access::Denied));
            assert!(!permission.can_ask(Access::Allowed));
        }
        let chosen = Permission::Accessibility.can_ask(Access::SomeApps);
        assert!(!chosen, "they change it in the settings");
    }

    #[test]
    fn some_apps_are_not_the_whole_mac() {
        for (any, all, access) in [
            (false, Some(false), Access::Denied),
            (true, Some(false), Access::SomeApps),
            (true, Some(true), Access::Allowed),
            (false, None, Access::Denied),
            (true, None, Access::Allowed),
        ] {
            assert_eq!(accessibility_of(any, || all), access, "{any} {all:?}");
        }
    }
}
