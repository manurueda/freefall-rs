//! What a test needs of the list that no caller has.

use tokio::time::Instant;

use super::{Asked, List};
use crate::entry::{Entry, State, What};

/// The Director is asked. It hears of nothing before something of what they say has
/// begun, so here is something that has, for this one moment.
pub fn asks(list: &mut List) -> Option<Asked> {
    list.entries.push(Entry {
        from: list.heard.iter().map(|sentence| sentence.number).collect(),
        state: State::Done(String::new()),
        began: Some(Instant::now()),
        order: list.order,
        ..Entry::new(0, What::Do("look at the screen".into()))
    });
    let asked = list.asks();
    list.entries.pop();
    asked
}
