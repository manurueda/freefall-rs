//! Looking something up on the web, by a model that can do nothing else.

use std::cell::Cell;

use dardo_protocol::brain::Tokens;
use futures_util::future::LocalBoxFuture;

use crate::model::ModelError;

/// What the model wants to use on its way to an answer. There is no word here for
/// anything that sends, buys, signs in or changes a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// These words go to a search engine.
    Search(String),
    /// The page at this address, read without anything of the user's: no cookies, no
    /// sign-in.
    Page(String),
}

/// What came back of it. Somebody else wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Back {
    /// The addresses in the list of a search. None for a page.
    pub found: Vec<String>,
    /// All that the model reads of it.
    pub text: String,
}

/// Whoever decides what the model may use. It is asked before each use, and nothing is
/// used without its yes.
pub trait Rules {
    /// The error is for the model: why not, and what to do instead.
    fn may(&mut self, wants: &Use) -> Result<(), String>;

    /// What a use that it let pass has brought.
    fn came(&mut self, back: &Back);
}

/// A model that looks things up. Each question is a conversation of its own: nothing of
/// one is ever in another.
pub trait Lookup {
    /// The last thing that it says. Dropping the future stops the model at once, and
    /// nothing of it stays. `used` is what it took until now, so that it counts also when
    /// nobody waits for the end.
    fn ask<'a>(
        &'a self,
        question: &'a str,
        rules: &'a mut dyn Rules,
        used: &'a Cell<Tokens>,
    ) -> LocalBoxFuture<'a, Result<String, ModelError>>;
}
