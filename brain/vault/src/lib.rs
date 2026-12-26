//! The safe place of each system for the keys of the user, behind the port of the
//! kernel (`vault`). A key lies there for itself, by the name of whose it is, so the
//! user finds it in the program that their system has for that, too.

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use dardo_kernel::vault::Vault;

#[cfg(all(unix, not(target_os = "macos")))]
use self::linux as system;
#[cfg(target_os = "macos")]
use self::mac as system;
#[cfg(windows)]
use self::windows as system;

/// The one of this system. Nothing is opened before somebody needs a key.
pub fn vault() -> Arc<dyn Vault> {
    Arc::new(system::vault())
}
