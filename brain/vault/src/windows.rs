//! The Credential Manager of Windows: a generic credential for each key. The user sees
//! them there under "Windows Credentials".

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::{ptr, slice};

use dardo_kernel::vault::Vault;
use dardo_providers::NotOpen;
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
    CredEnumerateW, CredFree, CredReadW, CredWriteW,
};
use windows::core::{Error, HSTRING, PWSTR};

/// Two bytes for each letter, as the programs of Windows write a password.
const LETTER: usize = 2;
const LONGEST: usize = CRED_MAX_CREDENTIAL_BLOB_SIZE as usize / LETTER;

pub fn vault() -> CredentialManager {
    CredentialManager { ours: "Dardo:" }
}

pub struct CredentialManager {
    /// What the names of ours begin with.
    ours: &'static str,
}

impl CredentialManager {
    fn target(&self, name: &str) -> HSTRING {
        HSTRING::from(format!("{}{name}", self.ours))
    }
}

impl Vault for CredentialManager {
    fn name(&self) -> &'static str {
        "the Credential Manager of Windows"
    }

    fn names(&self) -> Result<BTreeSet<String>, NotOpen> {
        let (mut count, mut found) = (0, ptr::null_mut());
        // SAFETY: Windows writes both, and neither is read when it says that it failed.
        let asked = unsafe { CredEnumerateW(&self.target("*"), None, &mut count, &mut found) };
        match asked {
            Err(why) if is_not_found(&why) => return Ok(BTreeSet::new()),
            asked => asked.map_err(said)?,
        }
        let found = Held(found);
        // SAFETY: that many pointers lie there, until it is dropped.
        let all = unsafe { slice::from_raw_parts(found.0, count as usize) };
        let target = |one: &*mut CREDENTIALW| {
            // SAFETY: each points to a whole credential that lives as long, with a name that ends.
            unsafe { (**one).TargetName.to_string() }.ok()
        };
        let names = all.iter().filter_map(target);
        Ok(names
            .filter_map(|name| name.strip_prefix(self.ours).map(str::to_owned))
            .collect())
    }

    fn key(&self, name: &str) -> Result<Option<String>, NotOpen> {
        let mut found = ptr::null_mut();
        // SAFETY: Windows writes it, and it is not read when it says that it failed.
        let asked = unsafe { CredReadW(&self.target(name), CRED_TYPE_GENERIC, None, &mut found) };
        match asked {
            Err(why) if is_not_found(&why) => return Ok(None),
            asked => asked.map_err(said)?,
        }
        let found = Held(found);
        // SAFETY: it points to a whole credential, until it is dropped.
        let credential = unsafe { &*found.0 };
        let letters: Vec<u16> = match credential.CredentialBlob.is_null() {
            true => vec![],
            false => {
                // SAFETY: that many bytes lie there, as long as the credential.
                let bytes =
                    unsafe { slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize) };
                let pairs = bytes.chunks_exact(LETTER);
                pairs.map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect()
            }
        };
        Ok(String::from_utf16(&letters).ok())
    }

    fn save(&self, name: &str, key: &str) -> Result<(), NotOpen> {
        let mut bytes: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
        if bytes.len() > LONGEST * LETTER {
            let why = format!("It is too long: Windows keeps {LONGEST} letters.");
            return Err(NotOpen::Says(why));
        }
        let (target, user) = (self.target(name), HSTRING::from(name));
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            UserName: PWSTR(user.as_ptr().cast_mut()),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..CREDENTIALW::default()
        };
        // SAFETY: Windows only reads it, and all that it points to is alive here.
        unsafe { CredWriteW(&credential, 0) }.map_err(said)
    }

    fn forget(&self, name: &str) -> Result<(), NotOpen> {
        // SAFETY: it reads the name and nothing else.
        match unsafe { CredDeleteW(&self.target(name), CRED_TYPE_GENERIC, None) } {
            Err(why) if is_not_found(&why) => Ok(()),
            done => done.map_err(said),
        }
    }
}

/// What Windows gave, and wants back.
struct Held<T>(*mut T);

impl<T> Drop for Held<T> {
    fn drop(&mut self) {
        // SAFETY: it came from one of the calls above, and nobody has it any more.
        unsafe { CredFree(self.0.cast_const().cast::<c_void>()) }
    }
}

fn is_not_found(why: &Error) -> bool {
    why.code() == ERROR_NOT_FOUND.to_hresult()
}

/// In the words of Windows, and in its language.
fn said(why: Error) -> NotOpen {
    NotOpen::Says(why.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the real one, by a name that no key of the user has.
    #[test]
    fn a_key_is_kept_until_it_is_forgotten() {
        let vault = CredentialManager { ours: "Dardo, a test:" };
        for name in vault.names().unwrap() {
            vault.forget(&name).unwrap();
        }
        vault.save("openai", "one").unwrap();
        vault.save("openai", "two").unwrap();
        vault.save("llama-cpp", &"k".repeat(LONGEST)).unwrap();
        let names = ["llama-cpp", "openai"].map(str::to_owned);
        assert_eq!(vault.names(), Ok(names.clone().into()));
        assert_eq!(vault.key("openai"), Ok(Some("two".into())));
        let longest = "k".repeat(LONGEST);
        assert_eq!(vault.key("llama-cpp"), Ok(Some(longest.clone())));
        let why = "It is too long: Windows keeps 1280 letters.";
        assert_eq!(vault.save("openai", &(longest + "k")), Err(NotOpen::Says(why.into())));
        for name in names {
            vault.forget(&name).unwrap();
            vault.forget(&name).unwrap();
        }
        assert_eq!(vault.names(), Ok(BTreeSet::new()));
        assert_eq!(vault.key("openai"), Ok(None));
    }
}
