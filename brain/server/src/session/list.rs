//! The list of a session. Only here somebody reads whether Dardo works while they talk: everybody else asks whether
//! there is a list.

use std::rc::Rc;
use std::thread;

use dardo_gate::early::{of_words, warm};
use dardo_kernel::noted::NoNotes;
use dardo_list::{Helpers, Keeper, NoScouts};
use dardo_live::Listed;

use super::undo::takes_back;
use super::workplace::Workplace;

/// Whether this session has one. An app that is not of this program never has.
pub fn is_there(place: &Workplace) -> bool {
    place.config.works_while_talking && place.terms.ours
}

/// The one list of this session. `None`: Dardo begins when they are silent, as it always does.
pub fn of_session(place: &Workplace) -> Option<Listed> {
    let config = &place.config;
    is_there(place).then(|| {
        // They will talk soon, and the first line that may begin early waits for no pattern then.
        thread::spawn(warm);
        let keeper = Keeper::new(Helpers::default(), Rc::new(NoScouts), Rc::new(NoNotes), of_words);
        keeper.knows(config.words.list());
        Listed {
            keeper,
            back: takes_back(place.client.clone(), place.terms.clone(), place.clock),
            sentences: Rc::default(),
        }
    })
}

#[cfg(test)]
mod tests {
    use dardo_kernel::Config;
    use dardo_kernel::testing::ScriptedModel;
    use serde_json::json;

    use super::*;
    use crate::session::live::testing::{config, while_they_talk};
    use crate::session::testing::World;

    fn ours(config: Config) -> World {
        World::with(json!({}), ScriptedModel::new([""; 0]), config)
    }

    #[tokio::test(flavor = "local", start_paused = true)]
    async fn only_the_app_of_this_program_has_a_list_and_only_where_they_want_that() {
        for (world, has_one) in [
            (ours(config()), false),
            (World::from_outside(json!({}), while_they_talk()), false),
            (ours(while_they_talk()), true),
        ] {
            let list = of_session(&world.place);
            assert_eq!(list.is_some(), has_one);
            let is_new = |list: Listed| !list.keeper.is_open() && list.sentences.get() == 0;
            assert!(list.is_none_or(is_new));
        }
    }
}
