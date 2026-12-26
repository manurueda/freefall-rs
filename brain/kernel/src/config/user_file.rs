//! The settings file that the user writes: where it is, and how a program puts a
//! setting into it that they chose, with every other line as it was.

use std::fs;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};

use toml::de::{DeTable, DeValue};
use toml::{Table, Value};

use super::{ConfigError, Env};
use crate::private;

pub fn user_file(env: &Env) -> PathBuf {
    env.home().join(".config/dardo/config.toml")
}

/// A setting that a program writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written<'a> {
    pub name: &'a str,
    /// Of whom, in a setting that has a value for each: `base_urls`.
    pub of: Option<&'a str>,
    pub value: &'a str,
}

/// Puts these into a file of settings, which may not be there yet.
pub fn write_settings(file: &Path, settings: &[Written]) -> Result<(), ConfigError> {
    let cannot = |what, why: String| ConfigError(format!("cannot {what} {}: {why}", file.display()));
    // Some keep the real one elsewhere, and have a link to it here.
    let place = fs::canonicalize(file).unwrap_or(file.into());
    let mut text = match fs::read_to_string(&place) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(cannot("read", private::reason(&e))),
    };
    for setting in settings {
        text = with(&text, setting).ok_or_else(|| {
            let line = format!("{} = {}", setting.path(), Value::from(setting.value));
            cannot("change", format!("write this into it yourself: {line}"))
        })?;
    }
    private::replace(&place, text.as_bytes()).map_err(|e| cannot("write", private::reason(&e)))
}

impl Written<'_> {
    fn path(&self) -> String {
        match self.of {
            Some(of) => format!("{}.{of}", self.name),
            None => self.name.into(),
        }
    }

    fn put(&self, settings: &mut Table) -> Option<()> {
        let (table, name) = match self.of {
            Some(of) => {
                let all = settings.entry(self.name).or_insert_with(|| Table::new().into());
                (all.as_table_mut()?, of)
            }
            None => (settings, self.name),
        };
        table.insert(name.into(), self.value.into());
        Some(())
    }
}

/// The text with this setting. `None`: it is written there in a way that only a
/// person can change.
fn with(text: &str, setting: &Written) -> Option<String> {
    // Windows PowerShell writes a byte order mark first.
    let text = text.trim_start_matches('\u{feff}');
    let mut wanted: Table = text.parse().ok()?;
    setting.put(&mut wanted)?;
    let (at, new) = change(text, setting)?;
    let mut changed = text.to_owned();
    changed.replace_range(at, &new);
    // Whatever stands there, the file says this now and all that it said before.
    let is_right = changed.parse::<Table>().is_ok_and(|said| said == wanted);
    is_right.then_some(changed)
}

/// What takes the place of what.
fn change(text: &str, setting: &Written) -> Option<(Range<usize>, String)> {
    let settings = DeTable::parse(text).ok()?;
    let value = Value::from(setting.value);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let first_line = (0..0, format!("{} = {value}{end}", setting.path()));
    let Some(there) = settings.get_ref().get(setting.name) else {
        return Some(first_line);
    };
    let Some(of) = setting.of else {
        return Some((there.span(), value.to_string()));
    };
    let DeValue::Table(all) = there.get_ref() else {
        return None;
    };
    if let Some(there) = all.get(of) {
        return Some((there.span(), value.to_string()));
    }
    let start = there.span().start;
    Some(match text.as_bytes().get(start)? {
        // `[base_urls]`: in a line of its own after that.
        b'[' => {
            let line = text[start..].find(['\r', '\n']).map_or(text.len(), |at| start + at);
            (line..line, format!("{end}{of} = {value}"))
        }
        // `base_urls = { … }`
        b'{' => (start + 1..start + 1, format!(" {of} = {value},")),
        // `base_urls.vllm = "…"`
        _ => first_line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(value: &str) -> Written<'_> {
        Written {
            name: "provider",
            of: None,
            value,
        }
    }

    fn address(value: &str) -> Written<'_> {
        Written {
            name: "base_urls",
            of: Some("vllm"),
            value,
        }
    }

    #[test]
    fn a_setting_changes_and_every_other_line_stays() {
        let mine = "# mine\nmax_turns = 4 # few\nprovider = 'ollama:x' # at home\n\n[keys]\nopenai = 'MY_KEY'\n";
        for (text, changed) in [
            ("", "provider = \"openai:gpt\"\n"),
            ("max_turns = 4", "provider = \"openai:gpt\"\nmax_turns = 4"),
            // In a table it would be a setting of that table.
            (
                "[keys]\nopenai = 'MY_KEY'\n",
                "provider = \"openai:gpt\"\n[keys]\nopenai = 'MY_KEY'\n",
            ),
            (mine, &*mine.replace("'ollama:x'", "\"openai:gpt\"")),
            (
                "\u{feff}max_turns = 4\r\n",
                "provider = \"openai:gpt\"\r\nmax_turns = 4\r\n",
            ),
        ] {
            assert_eq!(with(text, &provider("openai:gpt")).as_deref(), Some(changed), "{text}");
        }
    }

    #[test]
    fn an_address_goes_where_the_others_are() {
        for (text, changed) in [
            ("", "base_urls.vllm = \"U\"\n"),
            (
                "[base_urls] # mine\nollama = 'O'\n[ollama]\nthink = true",
                "[base_urls] # mine\nvllm = \"U\"\nollama = 'O'\n[ollama]\nthink = true",
            ),
            (
                "max_turns = 4\r\n[base_urls]",
                "max_turns = 4\r\n[base_urls]\r\nvllm = \"U\"",
            ),
            ("[base_urls]\nvllm = 'old'\n", "[base_urls]\nvllm = \"U\"\n"),
            (
                "base_urls = {ollama = 'O'}\n",
                "base_urls = { vllm = \"U\",ollama = 'O'}\n",
            ),
            ("base_urls = {}", "base_urls = { vllm = \"U\",}"),
            (
                "base_urls.ollama = 'O'\n",
                "base_urls.vllm = \"U\"\nbase_urls.ollama = 'O'\n",
            ),
        ] {
            assert_eq!(with(text, &address("U")).as_deref(), Some(changed), "{text}");
        }
    }

    #[test]
    fn what_cannot_be_changed_is_left_to_the_user() {
        for text in ["base_urls = 7", "not settings at all"] {
            assert_eq!(with(text, &address("U")), None, "{text}");
        }
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("config.toml");
        fs::write(&file, "base_urls = 7").unwrap();
        let why = write_settings(&file, &[address("U")]).unwrap_err().to_string();
        assert!(
            why.ends_with("config.toml: write this into it yourself: base_urls.vllm = \"U\""),
            "{why}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "base_urls = 7");
    }

    #[test]
    fn the_file_is_made_when_it_is_missing_and_a_link_stays_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("dardo/config.toml");
        write_settings(&file, &[address("U"), provider("vllm:m")]).unwrap();
        let written = "provider = \"vllm:m\"\nbase_urls.vllm = \"U\"\n";
        assert_eq!(fs::read_to_string(&file).unwrap(), written);
        #[cfg(unix)]
        {
            let link = folder.path().join("link.toml");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            write_settings(&link, &[provider("vllm:n")]).unwrap();
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
            assert_eq!(fs::read_to_string(&file).unwrap(), written.replace(":m", ":n"));
        }
    }
}
