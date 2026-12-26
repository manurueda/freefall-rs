//! The Keychain of macOS: a password for each key. macOS hands it to the program that
//! saved it, and to a newer one of the same author. For any other it asks the user.

use std::collections::BTreeSet;

use dardo_kernel::vault::Vault;
use dardo_providers::NotOpen;
use security_framework::base::Error;
use security_framework::item::{ItemClass, ItemSearchOptions, Limit, SearchResult};
use security_framework::passwords::{PasswordOptions, delete_generic_password, generic_password, set_generic_password};

/// `errSecItemNotFound`.
const NOT_FOUND: i32 = -25300;
/// What the Keychain calls the name of an account.
const ACCOUNT: &str = "acct";

pub fn vault() -> Keychain {
    Keychain { service: "Dardo" }
}

pub struct Keychain {
    /// Ours are those with this name.
    service: &'static str,
}

impl Vault for Keychain {
    fn name(&self) -> &'static str {
        "your Keychain"
    }

    fn names(&self) -> Result<BTreeSet<String>, NotOpen> {
        let mut search = ItemSearchOptions::new();
        search
            .class(ItemClass::generic_password())
            .service(self.service)
            .load_attributes(true)
            .limit(Limit::All);
        let found = match search.search() {
            Err(why) if why.code() == NOT_FOUND => vec![],
            found => found.map_err(said)?,
        };
        let about = found.iter().filter_map(SearchResult::simplify_dict);
        Ok(about.filter_map(|mut about| about.remove(ACCOUNT)).collect())
    }

    fn key(&self, name: &str) -> Result<Option<String>, NotOpen> {
        match generic_password(PasswordOptions::new_generic_password(self.service, name)) {
            Err(why) if why.code() == NOT_FOUND => Ok(None),
            key => Ok(String::from_utf8(key.map_err(said)?).ok()),
        }
    }

    fn save(&self, name: &str, key: &str) -> Result<(), NotOpen> {
        set_generic_password(self.service, name, key.as_bytes()).map_err(said)
    }

    fn forget(&self, name: &str) -> Result<(), NotOpen> {
        match delete_generic_password(self.service, name) {
            Err(why) if why.code() == NOT_FOUND => Ok(()),
            done => done.map_err(said),
        }
    }
}

/// In the words of macOS, and in its language.
fn said(why: Error) -> NotOpen {
    NotOpen::Says(why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "it puts a password into the Keychain of whoever runs it, and takes it out again"]
    fn a_key_is_kept_until_it_is_forgotten() {
        let vault = Keychain {
            service: "Dardo, a test",
        };
        assert_eq!(vault.names(), Ok(BTreeSet::new()));
        vault.save("openai", "one").unwrap();
        vault.save("openai", "two").unwrap();
        assert_eq!(vault.names(), Ok(["openai".to_owned()].into()));
        assert_eq!(vault.key("openai"), Ok(Some("two".into())));
        for _ in 0..2 {
            vault.forget("openai").unwrap();
        }
        assert_eq!(vault.names(), Ok(BTreeSet::new()));
        assert_eq!(vault.key("openai"), Ok(None));
    }
}
