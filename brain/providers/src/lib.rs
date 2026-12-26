//! Who offers models that Dardo can use, what each one needs, and what it can.
//!
//! One row for each, in `table`: whoever speaks a protocol that is known here
//! is a new row and no code. Nothing here asks anybody, reads a setting or knows a
//! system. The settings and the consent ask this (`brain/kernel`), and so do the
//! adapters, one for each protocol (`brain/models`). A window shows an `Offer` of each,
//! and hands back a `Pick`. Whatever stands in the way is a `Trouble`, which says itself.

mod barred;
mod offer;
pub mod ollama;
mod pick;
mod provider;
mod spec;
mod table;
mod trouble;

pub use barred::{BARRED, Barred, WhyNot};
pub use offer::{Found, Is, NoList, Offer, Offered, SignIn};
pub use pick::{Pick, key_in};
pub use provider::{Ask, At, Chat, Keeps, Key, Picture, Program, Provider, Speaks, Start, Thinking};
pub use spec::{bare_model, split_spec};
pub use table::{CHATGPT, all, find};
pub use trouble::{NoAddress, NotOpen, Trouble, Where};
