//! The keyring of a Linux desktop: an item for each key, where the user's passwords are.

mod service;

use std::collections::BTreeSet;
use std::slice;

use dardo_kernel::config::whose_keys;
use dardo_kernel::vault::Vault;
use dardo_providers::NotOpen;

use self::service::{Marks, Service};

/// Every item of ours says this of itself.
const OURS: (&str, &str) = ("application", "dardo");
/// And whose key it is.
const WHOSE: &str = "key";

pub fn vault() -> Keyring {
    Keyring
}

pub struct Keyring;

/// How the item with one key is found.
fn marks(name: &str) -> Marks<'_> {
    Marks::from([OURS, (WHOSE, name)])
}

impl Vault for Keyring {
    fn name(&self) -> &'static str {
        "your keyring"
    }

    fn names(&self) -> Result<BTreeSet<String>, NotOpen> {
        let service = Service::connect()?;
        let (open, locked) = service.find(&Marks::from([OURS]))?;
        let mut names = BTreeSet::new();
        let mut is_hidden = false;
        for item in open.iter().chain(&locked) {
            let mut marks = service.marks(item).unwrap_or_default();
            match marks.remove(WHOSE) {
                Some(name) => _ = names.insert(name),
                None => is_hidden = true,
            }
        }
        // One of GNOME that is locked finds an item by its marks, and does not say them.
        if is_hidden {
            for name in whose_keys() {
                let (open, locked) = service.find(&marks(name))?;
                if !(open.is_empty() && locked.is_empty()) {
                    names.insert(name.to_owned());
                }
            }
        }
        Ok(names)
    }

    fn key(&self, name: &str) -> Result<Option<String>, NotOpen> {
        let service = Service::connect()?;
        let (open, locked) = service.find(&marks(name))?;
        let Some(item) = open.first().or(locked.first()) else {
            return Ok(None);
        };
        service.unlock(slice::from_ref(item))?;
        Ok(String::from_utf8(service.secret(item)?).ok())
    }

    fn save(&self, name: &str, key: &str) -> Result<(), NotOpen> {
        Service::connect()?.save(&format!("Dardo: {name}"), &marks(name), key.as_bytes())
    }

    fn forget(&self, name: &str) -> Result<(), NotOpen> {
        let service = Service::connect()?;
        let (open, locked) = service.find(&marks(name))?;
        service.unlock(&locked)?;
        open.iter().chain(&locked).try_for_each(|item| service.delete(item))
    }
}
