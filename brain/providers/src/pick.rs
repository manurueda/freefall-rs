//! What a user says when they take somebody to think for them.

use std::fmt;

use crate::{Provider, Trouble};

/// What they leave empty they do not say.
#[derive(Clone, PartialEq)]
pub struct Pick {
    pub provider: &'static Provider,
    /// Empty: the one to start with.
    pub model: String,
    /// Where they are, if the settings do not know it. As they typed it, like the key.
    pub address: String,
    /// Empty: the one that is there, if there has to be one.
    pub key: String,
}

impl Pick {
    pub fn of(provider: &'static Provider) -> Pick {
        Pick {
            provider,
            model: String::new(),
            address: String::new(),
            key: String::new(),
        }
    }

    pub fn address(&self) -> Option<&str> {
        Some(self.address.trim()).filter(|address| !address.is_empty())
    }

    pub fn key(&self) -> Result<Option<&str>, Trouble> {
        key_in(&self.key)
    }
}

/// No key gets into a log this way.
impl fmt::Debug for Pick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Pick {
            provider,
            model,
            address,
            key,
        } = self;
        let has_key = !key.is_empty();
        write!(f, "Pick({}:{model}, {address:?}, a key: {has_key})", provider.id)
    }
}

/// The key in what somebody typed: what people copy has spaces around it. `None`: they
/// typed nothing.
pub fn key_in(typed: &str) -> Result<Option<&str>, Trouble> {
    match typed.trim() {
        "" => Ok(None),
        key if key.chars().all(|letter| letter.is_ascii_graphic()) => Ok(Some(key)),
        _ => Err(Trouble::IsNoKey),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find;

    fn typed(address: &str, key: &str) -> Pick {
        Pick {
            address: address.into(),
            key: key.into(),
            ..Pick::of(find("openai").unwrap())
        }
    }

    #[test]
    fn what_is_no_key_is_known_before_anybody_is_asked() {
        assert_eq!(key_in("  sk-abc_1\n"), Ok(Some("sk-abc_1")));
        for word in ["export KEY=sk-abc", "sk-abc\u{1b}[D", "sk-ábc"] {
            assert_eq!(key_in(word), Err(Trouble::IsNoKey), "{word:?}");
        }
    }

    #[test]
    fn what_they_leave_empty_they_do_not_say() {
        let nothing = typed(" ", "\n");
        assert_eq!((nothing.address(), nothing.key()), (None, Ok(None)));
        let both = typed(" https://x.example/v1 ", " sk-abc ");
        assert_eq!(
            (both.address(), both.key()),
            (Some("https://x.example/v1"), Ok(Some("sk-abc")))
        );
    }

    #[test]
    fn a_key_is_shown_to_nobody() {
        let shown = format!("{:?}", typed("", "sk-never-shown"));
        assert_eq!(shown, r#"Pick(openai:, "", a key: true)"#);
    }
}
