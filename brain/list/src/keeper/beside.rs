//! What goes on by itself for as long as somebody has the keeper. This has it only
//! weakly, and never while it waits, so nobody's list lives on because of it.

use std::convert::Infallible;
use std::rc::{Rc, Weak};
use std::time::Duration;

use dardo_kernel::job::unless;
use futures_util::future::{join, pending};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::sleep;

use super::Keeper;
use crate::event::Event;
use crate::quest::Scouts;

/// So long after an order they can say "no, not that". Whoever has gone on for ten
/// minutes has left it as it is, and until then the app keeps for it what stood in
/// their fields.
const CAN_GO_BACK: Duration = Duration::from_secs(10 * 60);

/// `events`: all that happens to the list.
pub async fn goes_on(keeper: Weak<Keeper>, scouts: Rc<dyn Scouts>, events: UnboundedReceiver<Event>) -> Infallible {
    join(brings(&keeper, &*scouts), forgets(&keeper, events)).await.0
}

/// What the scouts are back with.
async fn brings(keeper: &Weak<Keeper>, scouts: &dyn Scouts) -> Infallible {
    loop {
        scouts.changed().await;
        if let Some(keeper) = keeper.upgrade() {
            keeper.looks_up();
        }
    }
}

/// The last order that is over. When the next one is over before its time has
/// passed, the list has forgotten it already.
async fn forgets(keeper: &Weak<Keeper>, mut events: UnboundedReceiver<Event>) -> Infallible {
    let mut last = over(&mut events).await;
    loop {
        last = match unless(over(&mut events), sleep(CAN_GO_BACK)).await {
            Err(next) => next,
            Ok(()) => {
                if let Some(keeper) = keeper.upgrade() {
                    keeper.forgets(last);
                }
                over(&mut events).await
            }
        };
    }
}

/// The number of the next order that is over.
async fn over(events: &mut UnboundedReceiver<Event>) -> u32 {
    loop {
        match events.recv().await {
            Some(Event::Over(order)) => return order,
            Some(_) => {}
            // The keeper is gone, and this goes with it.
            None => pending().await,
        }
    }
}
