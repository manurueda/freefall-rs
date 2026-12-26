//! What the tests of Live share with those of its desk.

use std::rc::Rc;
use std::time::Duration;

use dardo_kernel::testing::ScriptedModel;
use dardo_kernel::{Config, Sentence};
use dardo_list::Keeper;
use dardo_live::Desk;
use serde_json::Value;
use tokio::time::{Instant, sleep};

use super::LiveMode;
use crate::session::testing::World;

pub const CLAUDE: &str = "claude-code:opus";

/// The user chose both.
pub fn config() -> Config {
    Config {
        live_provider: CLAUDE.into(),
        stt: "parakeet:v3".into(),
        named: ["live_provider", "stt"].map(String::from).into(),
        risk_threshold: 1.1,
        ..Config::default()
    }
}

/// The same, and it works while they talk.
pub fn while_they_talk() -> Config {
    Config {
        works_while_talking: true,
        ..config()
    }
}

pub fn world(asked: Value, config: Config) -> (World, Rc<LiveMode>) {
    let world = World::with(asked, ScriptedModel::new(["press tab\ndone \"did it\"\n"]), config);
    let live = world.session.live.clone();
    (world, live)
}

/// Turned on, and what the model may use.
pub async fn desk(world: &World, live: &Rc<LiveMode>) -> Rc<dyn Desk> {
    live.start(None, false);
    sleep(Duration::from_secs(1)).await;
    let finder = world.services.finder.borrow();
    finder.as_ref().unwrap().desk.clone()
}

/// The list that the last conversation works from.
pub fn list(world: &World) -> Rc<Keeper> {
    let lists = world.services.lists.borrow();
    lists.last().unwrap().as_ref().unwrap().keeper.clone()
}

/// The first thing that they say. They may go on.
pub fn they_say(words: &str, list: &Keeper) {
    let now = Instant::now();
    list.hears(Sentence {
        number: 1,
        words: words.into(),
        goes_on: None,
        replaces: vec![],
        began: now,
        ended: now,
        may_change: true,
    });
}
