//! Opens a microphone of this Mac.

use tokio::sync::mpsc::UnboundedReceiver;

use super::{Heard, Microphone, PATIENCE, listen};
use crate::inputs::CoreAudio;

impl Microphone {
    /// `input`: the `id` of one of [`inputs`](crate::inputs). While that one
    /// is not there, it is the one that the Mac uses.
    ///
    /// Nothing waits for the device: what goes wrong is [`Heard::Lost`].
    /// Without the permission macOS gives silence.
    pub fn open(input: Option<&str>) -> (Microphone, UnboundedReceiver<Heard>) {
        listen(CoreAudio, input, PATIENCE)
    }
}
