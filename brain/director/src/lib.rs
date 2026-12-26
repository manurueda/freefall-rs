//! The Director hears the user sentence by sentence while they still talk, and
//! answers with a line of the list for each thing that follows. It does nothing
//! itself, sees no picture and is told no name of a tab or a window.

mod claude;
mod read;
#[cfg(feature = "testing")]
pub mod testing;
mod told;

use std::rc::Rc;

use dardo_kernel::config::Remembered;
use dardo_kernel::noted::Notes;
use dardo_kernel::{Conversation, ModelError, Sentence};
use dardo_list::{Entry, Line};
use futures_util::future::{LocalBoxFuture, ready};
use futures_util::stream::LocalBoxStream;

pub use read::read;

/// What its model is told before anything else. The user's own words come behind
/// it.
pub const INSTRUCTIONS: &str = include_str!("instructions.txt");

/// The one that asks a model, which was told the `INSTRUCTIONS`. `remembered`: what
/// the user wants kept in mind says what their words mean, so it is told, too.
pub fn director(
    conversation: Box<dyn Conversation>,
    notes: Rc<dyn Notes>,
    remembered: Remembered,
) -> Box<dyn Director> {
    Box::new(claude::Claude::new(conversation, notes, remembered))
}

pub trait Director {
    /// Somebody begins to talk, so a question may come soon. This asks none.
    fn warm(&mut self) -> LocalBoxFuture<'_, ()> {
        Box::pin(ready(()))
    }

    /// The lines of its answer, as they come. One question at a time: dropping the
    /// answer ends it.
    fn hears<'a>(&'a mut self, now: Now<'a>) -> LocalBoxStream<'a, Result<Line, Lost>>;
}

/// How things are when it is asked. All of it, each time.
#[derive(Debug, Clone, Copy)]
pub struct Now<'a> {
    pub front: &'a Front,
    /// Also what is done, of this order and of the one before it: they may want it
    /// back.
    pub entries: &'a [Entry],
    /// Of this order.
    pub sentences: &'a [Sentence],
    /// Its lines that were not taken, and why.
    pub refused: &'a [String],
    /// They have finished.
    pub finished: bool,
}

/// What the user has in front of them, as far as the Director is told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Front {
    pub app: String,
    /// What they type goes into a text.
    pub writes: bool,
}

/// Why no more lines come.
#[derive(Debug, Clone, PartialEq)]
pub enum Lost {
    Late,
    Gone(ModelError),
}
