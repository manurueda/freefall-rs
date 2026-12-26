//! What puts back what a key for the sound, the brightness or the music did, where
//! nobody can say how it was before.

use dardo_lines::keys::Key;

/// `None`: it is no such key.
pub fn opposite(key: Key) -> Option<Key> {
    Some(match key {
        "volumeup" => "volumedown",
        "volumedown" => "volumeup",
        "brightnessup" => "brightnessdown",
        "brightnessdown" => "brightnessup",
        "nexttrack" => "previoustrack",
        "previoustrack" => "nexttrack",
        // Once more, and it is as it was.
        "mute" => "mute",
        "playpause" => "playpause",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use dardo_lines::keys::{KEYS, is_media};

    use super::*;

    #[test]
    fn each_of_these_keys_has_one_that_puts_it_back() {
        for (key, back) in [
            ("volumeup", "volumedown"),
            ("brightnessup", "brightnessdown"),
            ("nexttrack", "previoustrack"),
            ("mute", "mute"),
            ("playpause", "playpause"),
        ] {
            assert_eq!((opposite(key), opposite(back)), (Some(back), Some(key)), "{key}");
        }
        for key in KEYS {
            assert_eq!(opposite(key).is_some(), is_media(key), "{key}");
        }
    }
}
