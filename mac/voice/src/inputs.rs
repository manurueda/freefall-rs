//! The microphones of this Mac, through Core Audio.

#[cfg(target_os = "macos")]
mod this_mac;

#[cfg(target_os = "macos")]
pub use this_mac::{CoreAudio, inputs};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// Stays the same when it was unplugged, and after a restart.
    pub id: String,
    pub name: String,
}

/// macOS makes two devices of a headset, and names them after its address.
fn speaker_of(microphone: &str) -> Option<String> {
    Some(format!("{}:output", microphone.strip_suffix(":input")?))
}

/// Never a mix: a microphone may have channels that say nothing of where they
/// are, and Core Audio mixes those to silence.
fn first_channel(samples: &[f32], channels: usize) -> impl Iterator<Item = f32> {
    samples.iter().copied().step_by(channels.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::{Chunks, level};

    /// Of many channels, as a device gives them: one sample of each in turn.
    fn sound(channels: usize, heard: usize) -> Vec<f32> {
        let sample = |at: usize| match at % channels == heard {
            true => 0.25 * (std::f32::consts::TAU * 440.0 / 48_000.0 * (at / channels) as f32).sin(),
            false => 0.0,
        };
        (0..4_800 * channels).map(sample).collect()
    }

    fn heard(channels: usize, heard: usize) -> Vec<f64> {
        let mut chunks = Chunks::default();
        let first: Vec<_> = first_channel(&sound(channels, heard), channels).collect();
        chunks.feed(&first, 48_000);
        chunks.finish().iter().map(|chunk| level(chunk)).collect()
    }

    #[test]
    fn the_first_channel_is_heard_whatever_the_others_are() {
        for channels in [1, 2, 3, 9] {
            let levels = heard(channels, 0);
            assert_eq!(levels.len(), 3);
            assert!(
                levels.iter().all(|level| *level > 0.6),
                "{channels} channels: {levels:?}"
            );
        }
        for channels in [2, 3, 9] {
            assert_eq!(heard(channels, 1), [0.0; 3], "{channels} channels");
        }
    }

    #[test]
    fn the_speaker_of_a_headset_is_told_by_its_address() {
        let speaker = speaker_of("00-11-22-33-44-55:input");
        assert_eq!(speaker.as_deref(), Some("00-11-22-33-44-55:output"));
        assert_eq!(speaker_of("BuiltInMicrophoneDevice"), None);
    }
}
