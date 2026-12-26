//! What macOS keeps of this app.

use objc2::rc::Retained;
use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use super::{Item, State, turn, turned_on};

pub fn state() -> State {
    MainApp.state()
}

/// Also while it waits for the user to approve it.
pub fn is_on() -> bool {
    turned_on(&MainApp)
}

/// An error is what macOS says of it.
pub fn set(on: bool) -> Result<(), String> {
    turn(&MainApp, on)
}

struct MainApp;

impl Item for MainApp {
    fn state(&self) -> State {
        // SAFETY: it only reads.
        match unsafe { SMAppService::mainAppService().status() } {
            SMAppServiceStatus::Enabled => State::On,
            SMAppServiceStatus::RequiresApproval => State::NeedsApproval,
            SMAppServiceStatus::NotFound => State::Unavailable,
            _ => State::Off,
        }
    }

    fn register(&self) -> Result<(), String> {
        // SAFETY: nothing to hold: it is this app, and may be told anywhere.
        unsafe { SMAppService::mainAppService().registerAndReturnError() }.map_err(|why| reason(&why))
    }

    fn unregister(&self) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { SMAppService::mainAppService().unregisterAndReturnError() }.map_err(|why| reason(&why))
    }
}

fn reason(why: &Retained<NSError>) -> String {
    why.localizedDescription().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_without_a_bundle_cannot() {
        assert_eq!((state(), is_on()), (State::Unavailable, false));
    }
}
