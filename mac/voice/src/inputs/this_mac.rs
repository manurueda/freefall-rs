//! The microphones as Core Audio has them.

use std::ptr::NonNull;
use std::sync::Arc;

use block2::RcBlock;
use objc2_core_audio::{
    AudioDeviceCreateIOProcIDWithBlock, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart,
    AudioDeviceStop, kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBuiltIn,
};
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp, kAudioFormatFlagIsFloat, kAudioFormatLinearPCM};

use super::{Input, first_channel, speaker_of};
use crate::core_audio::{
    DEFAULT_INPUT, DEVICES, FORMAT, ID, INPUT_STREAMS, Listener, NAME, Object, SYSTEM, TRANSPORT, check,
};
use crate::lid;
use crate::microphone::{Bell, Inputs, Line, Lost};
use crate::ring::Ring;

/// The brain gets so many pieces of sound in a second. Waking up more often
/// is of no use.
const PIECES: u32 = 25;

/// The microphones that are there now. None is opened for it.
pub fn inputs() -> Vec<Input> {
    let describe = |device: Object| {
        Some(Input {
            id: device.text(&ID)?,
            name: device.text(&NAME)?,
        })
    };
    devices().filter_map(describe).collect()
}

fn devices() -> impl Iterator<Item = Object> {
    let all = SYSTEM.list(&DEVICES).into_iter();
    all.filter(|device| !device.list(&INPUT_STREAMS).is_empty())
}

fn find(input: Option<&str>) -> Option<Object> {
    let wanted = input.and_then(|id| devices().find(|device| device.text(&ID).as_deref() == Some(id)));
    // Without any, it is an object that does not exist.
    wanted.or_else(|| SYSTEM.get(&DEFAULT_INPUT).filter(|device| *device != Object(0)))
}

/// Samples in a second, where it gives sound that can be read.
fn rate(stream: Object) -> Option<u32> {
    let format = stream.get(&FORMAT)?;
    let is_float = format.mFormatID == kAudioFormatLinearPCM
        && format.mFormatFlags & kAudioFormatFlagIsFloat != 0
        && format.mBitsPerChannel == 32;
    (is_float && format.mSampleRate >= 1.0).then_some(format.mSampleRate.round() as u32)
}

pub struct CoreAudio;

pub struct Device {
    is: Object,
    stream: Object,
    rate: u32,
    _io: Io,
    _silence: Option<Io>,
    _listeners: [Listener; 3],
}

impl Inputs for CoreAudio {
    type Device = Device;

    fn open(&self, input: Option<&str>, bell: &Bell) -> Result<Line<Device>, Lost> {
        let device = find(input).ok_or(Lost::NoMicrophone)?;
        let stream = device.list(&INPUT_STREAMS).first().copied().ok_or(Lost::Gone)?;
        let changed = || {
            let bell = bell.clone();
            move || bell.changed()
        };
        let listeners = [
            Listener::new(SYSTEM, &DEFAULT_INPUT, changed()),
            Listener::new(SYSTEM, &DEVICES, changed()),
            Listener::new(stream, &FORMAT, changed()),
        ];
        let rate = rate(stream).ok_or(Lost::Strange)?;
        // Room for a second: this thread is never that late.
        let ring = Arc::new(Ring::new(rate as usize));
        let io = Io::start(device, hear(ring.clone(), bell.clone(), (rate / PIECES) as usize))?;
        let name = device.text(&NAME).unwrap_or_default();
        let silence = own_speaker(device).and_then(|speaker| Io::start(speaker, silence()).ok());
        let device = Device {
            is: device,
            stream,
            rate,
            _io: io,
            _silence: silence,
            _listeners: listeners,
        };
        Ok(Line {
            device,
            name,
            ring,
            rate,
        })
    }

    fn is_current(&self, device: &Device, input: Option<&str>) -> bool {
        find(input) == Some(device.is) && rate(device.stream) == Some(device.rate)
    }

    fn is_shut(&self, device: &Device) -> bool {
        device.is.get(&TRANSPORT) == Some(kAudioDeviceTransportTypeBuiltIn) && lid::is_closed()
    }

    fn is_wireless(&self, device: &Device) -> bool {
        is_wireless(device.is)
    }
}

fn is_wireless(device: Object) -> bool {
    device.get(&TRANSPORT) == Some(kAudioDeviceTransportTypeBluetooth)
}

/// Of a wireless headset, to which silence is played for as long as its
/// microphone is open. AirPods hang up after three seconds without any. macOS
/// sends it by itself, but once a short sound was played meanwhile, such as
/// the one for a key that nobody takes, it forgets to (macOS 27.0).
fn own_speaker(microphone: Object) -> Option<Object> {
    let id = microphone.text(&ID).filter(|_| is_wireless(microphone))?;
    let speaker = speaker_of(&id)?;
    let all = SYSTEM.list(&DEVICES);
    all.into_iter()
        .find(|device| device.text(&ID).as_ref() == Some(&speaker))
}

/// The sound to be played comes as zeros, for whoever has something to add.
fn silence() -> Block {
    RcBlock::new(|_, _, _, _, _| ())
}

type Block = RcBlock<
    dyn Fn(
        NonNull<AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<AudioTimeStamp>,
    ),
>;

/// On the thread of the sound: nothing here waits, or asks for memory.
fn hear(ring: Arc<Ring>, bell: Bell, piece: usize) -> Block {
    RcBlock::new(move |_, sound: NonNull<AudioBufferList>, _, _, _| {
        // SAFETY: Core Audio lends it for this call.
        let sound = unsafe { sound.as_ref() };
        let first = &sound.mBuffers[0];
        if sound.mNumberBuffers == 0 || first.mData.is_null() {
            return;
        }
        let count = first.mDataByteSize as usize / size_of::<f32>();
        // SAFETY: so much of it is there, and it is `f32`: the format says so.
        let samples = unsafe { std::slice::from_raw_parts(first.mData.cast::<f32>(), count) };
        ring.write(first_channel(samples, first.mNumberChannels as usize));
        if ring.waiting() >= piece {
            bell.ring();
        }
    })
}

/// Calls for as long as this lives.
struct Io {
    device: Object,
    id: AudioDeviceIOProcID,
}

impl Io {
    fn start(device: Object, hear: Block) -> Result<Io, Lost> {
        let check = |status| check(status, "refused").map_err(Lost::Shut);
        let mut id = None;
        // SAFETY: the block may run on any thread, and Core Audio holds it
        // until its id is destroyed.
        let made = unsafe {
            AudioDeviceCreateIOProcIDWithBlock(NonNull::from(&mut id), device.0, None, RcBlock::as_ptr(&hear))
        };
        check(made)?;
        let io = Io { device, id };
        // SAFETY: the id is of this device.
        check(unsafe { AudioDeviceStart(device.0, id) })?;
        Ok(io)
    }
}

impl Drop for Io {
    fn drop(&mut self) {
        // SAFETY: the id is of this device, and nothing uses it after this.
        unsafe {
            AudioDeviceStop(self.device.0, self.id);
            AudioDeviceDestroyIOProcID(self.device.0, self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use objc2_core_audio::{kAudioDevicePropertyDeviceIsRunning, kAudioObjectPropertyScopeGlobal};

    use super::*;
    use crate::core_audio::{Property, property};
    use crate::microphone::Microphone;

    #[test]
    fn the_microphones_are_told_without_opening_one() {
        for input in inputs() {
            assert!(!input.id.is_empty() && !input.name.is_empty());
        }
    }

    #[test]
    #[ignore = "opens the microphone of this Mac for a moment"]
    fn a_headset_is_sent_silence_while_its_microphone_is_open() {
        /// In this process.
        const RUNS: Property<u32> = property(kAudioDevicePropertyDeviceIsRunning, kAudioObjectPropertyScopeGlobal);
        let Some(speaker) = find(None).and_then(own_speaker) else {
            return println!("the microphone of this Mac is no wireless headset");
        };
        let runs = || speaker.get(&RUNS);
        assert_eq!(runs(), Some(0));
        let (microphone, mut heard) = Microphone::open(None);
        println!("{:?}", heard.blocking_recv());
        assert_eq!(runs(), Some(1));
        drop(microphone);
        while heard.blocking_recv().is_some() {}
        assert_eq!(runs(), Some(0));
    }
}
