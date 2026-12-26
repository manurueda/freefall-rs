//! Which models of Ollama are for Dardo. Its own list says what a model can since 0.30, and
//! of an older one only their names tell it.

use crate::offer::Offered;

/// The one to get for Dardo.
pub const START: &str = "qwen3-vl:4b-instruct";

/// Parts of the names of those that take pictures.
const SEES: [&str; 28] = [
    "qwen4",
    "qwen3.8",
    "qwen3.6",
    "qwen3.5",
    "qwen2.5vl",
    "holo",
    "gemma4",
    "gemma3",
    "llama4",
    "muse-glimmer",
    "mistral-medium-3.5",
    "mistral-small3",
    "ministral-3",
    "devstral-small-2",
    "nemotron-3.5-super",
    "nemotron-3.5-bolt",
    "nemotron3",
    "inkling-2",
    "mimo-v2.6",
    "ornith-1.5",
    "bonsai-2",
    "molmo",
    "lfm3-omni",
    "llava",
    "minicpm-v",
    "moondream",
    "-vl",
    "vision",
];
/// The sizes of those that do not.
const BLIND: [&str; 3] = ["gemma3:1b", "gemma3:270m", "nemotron-3.5-bolt:e2b"];

/// Ollama runs these in its own cloud, although the Ollama on this computer is asked
/// for them: `gemma4:cloud`, `gpt-oss:120b-cloud`.
pub fn in_its_cloud(model: &str) -> bool {
    let tag = model.rsplit_once(':').map(|(_, tag)| tag.to_ascii_lowercase());
    tag.is_some_and(|tag| tag.ends_with("cloud"))
}

/// Those that take pictures and run on the user's own computer, the one of Dardo's
/// choice before the others.
pub(crate) fn that_see<'a>(pulled: impl IntoIterator<Item = &'a Offered>) -> Vec<&'a str> {
    let sees = |model: &&Offered| {
        let name = model.id.trim();
        !in_its_cloud(name) && model.sees.unwrap_or_else(|| its_name_tells(name))
    };
    let that_see = pulled.into_iter().filter(sees);
    let mut models: Vec<_> = that_see.map(|model| model.id.trim()).collect();
    models.sort_by_key(|name| *name != START);
    models
}

fn its_name_tells(model: &str) -> bool {
    let name = model.to_lowercase();
    let is_one_of = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    is_one_of(&SEES) && !is_one_of(&BLIND)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(pulled: &[(&str, Option<bool>)]) -> Vec<String> {
        let offered = |(id, sees): &(&str, Option<bool>)| Offered {
            id: id.to_string(),
            sees: *sees,
        };
        let pulled: Vec<_> = pulled.iter().map(offered).collect();
        that_see(&pulled).into_iter().map(String::from).collect()
    }

    /// Whatever their names say.
    #[test]
    fn what_its_list_says_counts() {
        for (pulled, expected) in [
            (
                &[("my-own:latest", Some(true)), ("llava:7b", Some(false))][..],
                &["my-own:latest"][..],
            ),
            // It could not read the second one.
            (
                &[("my-own:latest", Some(true)), ("gemma3:4b", None), ("mine:4b", None)],
                &["my-own:latest", "gemma3:4b"],
            ),
            (
                &[("my-own:latest", Some(true)), (START, Some(true))],
                &[START, "my-own:latest"],
            ),
            // They are not on this computer.
            (&[("gemma4:cloud", Some(true)), ("gemma4:31b-cloud", Some(true))], &[]),
        ] {
            assert_eq!(seen(pulled), expected, "{pulled:?}");
        }
    }

    #[test]
    fn their_names_tell_which_of_them_see() {
        for (names, expected) in [
            (
                &["gemma3:4b", "llava:7b", "qwen3-vl:4b-instruct"][..],
                &["qwen3-vl:4b-instruct", "gemma3:4b", "llava:7b"][..],
            ),
            (&["llama3:8b", " Qwen2.5VL:7b "], &["Qwen2.5VL:7b"]),
            (&["ahmadwaqar/holo-3.1:4b-q4"], &["ahmadwaqar/holo-3.1:4b-q4"]),
            (&["llama3:8b", " "], &[]),
            (
                &["qwen4:latest", "gemma4:e4b", "Qwen3.6:27b", "nemotron-3.5-super:120b"],
                &["qwen4:latest", "gemma4:e4b", "Qwen3.6:27b", "nemotron-3.5-super:120b"],
            ),
            // Of one family some see and some do not.
            (
                &[
                    "nemotron-3.5-lightning:30b",
                    "nemotron-3-nano:30b",
                    "ornith:9b",
                    "devstral-2:123b",
                ],
                &[],
            ),
            (&["embeddinggemma-2:440m", "nemotron-3.5-bolt:e2b-q8_0"], &[]),
            (&["gemma3:1b", "gemma3:270m-it-qat", "gemma3:12b"], &["gemma3:12b"]),
            // Those of its cloud are not on this computer.
            (&["qwen3-vl:235b-cloud", "gemma3:cloud", "gemma3:4b"], &["gemma3:4b"]),
        ] {
            let pulled: Vec<_> = names.iter().map(|name| (*name, None)).collect();
            assert_eq!(seen(&pulled), expected);
        }
    }
}
