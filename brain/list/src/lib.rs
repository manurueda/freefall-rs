//! The living list: all that the user wants, in the order in which they said it,
//! and how far each of it is. Whoever speaks, types or asks from another program
//! writes on it, whoever works takes from it, and nobody asks anybody else. So
//! one more thing to do stops nothing that is under way.
//!
//! What has been said is told to the Director, which answers with a [`Line`] for
//! each thing that follows. What it says can be taken back may begin while they
//! still talk. Everything else waits until they have finished, and that is
//! decided in one place: [`List::has_finished`].
//!
//! The rules are those of the [`List`], which waits for nobody. A session has one
//! [`Keeper`] of it, where everybody waits.

mod entry;
mod event;
mod keeper;
mod line;
mod list;
mod quest;
mod shown;
mod work;

pub use entry::{By, Entry, Hand, Hold, Id, State, What};
pub use event::Event;
pub use keeper::{Keeper, Question};
pub use line::{Line, Part, Step};
#[cfg(any(test, feature = "testing"))]
pub use list::testing;
pub use list::{Asked, Helpers, List, Told, Which};
pub use quest::{Finding, Material, NoScouts, Place, Quest, Scouts, Within};
pub use shown::{How, Shown, Standing, is_named};
pub use work::{Did, Ended, Given, Turn, Work};
