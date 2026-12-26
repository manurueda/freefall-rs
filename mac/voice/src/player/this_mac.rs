//! Plays the voice on the speaker of this Mac.

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use super::{Order, Playing, ROOM};
use crate::ring::Ring;
use crate::speaker::Speaker;

/// Nothing runs while nothing plays. Dropped, it is silent at once.
pub struct Player {
    orders: Sender<Order>,
}

impl Player {
    pub fn new() -> Player {
        let (orders, todo) = channel();
        let work = move || {
            let ring = Arc::new(Ring::new(ROOM));
            Playing::new(Speaker::new(ring.clone()), ring).work(&todo);
        };
        // Without a thread there is no voice, and everything else works.
        let _ = thread::Builder::new().name("voice".into()).spawn(work);
        Player { orders }
    }

    /// 24 kHz, one channel. It comes after what is still to be played.
    pub fn play(&self, sound: &[i16]) {
        let _ = self.orders.send(Order::Play(sound.into()));
    }

    /// The user speaks: what was not played yet is not heard any more.
    pub fn flush(&self) {
        let _ = self.orders.send(Order::Flush);
    }
}

impl Default for Player {
    fn default() -> Player {
        Player::new()
    }
}
