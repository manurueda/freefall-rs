//! A real GNOME Keyring, one that nobody uses. `.github/keyring-linux.sh` starts it on a
//! machine of GitHub's and runs these by their names: the second one after it was started
//! anew without its password, as after a login that typed none.

#![cfg(target_os = "linux")]

use std::collections::BTreeSet;

use dardo_vault::vault;

#[test]
#[ignore = "it needs a keyring that nobody uses: .github/keyring-linux.sh"]
fn a_key_is_kept_until_it_is_forgotten() {
    let vault = vault();
    assert_eq!(vault.names(), Ok(BTreeSet::new()));
    vault.save("openai", "one").unwrap();
    vault.save("openai", "two").unwrap();
    vault.save("groq", "three").unwrap();
    assert_eq!(vault.names(), Ok(["groq", "openai"].map(str::to_owned).into()));
    assert_eq!(vault.key("openai"), Ok(Some("two".into())));
    for _ in 0..2 {
        vault.forget("openai").unwrap();
    }
    assert_eq!(vault.key("openai"), Ok(None));
    assert_eq!(vault.names(), Ok(["groq".to_owned()].into()));
}

#[test]
#[ignore = "it needs a keyring that is locked: .github/keyring-linux.sh"]
fn a_locked_one_says_whose_keys_it_has() {
    assert_eq!(vault().names(), Ok(["groq".to_owned()].into()));
}
