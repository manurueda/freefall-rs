//! Everybody who can think for Dardo, as each stands with this user now.

use dardo_http::Http;
use dardo_kernel::Config;
use dardo_providers::{At, Is, Offer, Provider, all};
use futures_util::future::{join, join_all};

use crate::accounts::{Report, check};
use crate::offers::look_with;

pub struct Survey {
    pub accounts: Report,
    /// In the order of the table.
    pub offers: Vec<Offer>,
}

/// Asks the programs of the plans and the servers of the user's, all at once. No
/// service hears of it, and no server gets a key that is meant for another one.
pub async fn survey(config: &Config, http: &Http) -> Survey {
    let own = all().filter(|provider| provider.is_their_own());
    let servers = join_all(own.map(|server| look_with(config.key_for_a_look(server), server, config, http)));
    let (accounts, servers) = join(check(config), servers).await;
    let mut servers = servers.into_iter();
    let mut is = |provider: &Provider| match provider.at {
        At::Own { .. } => Is::Server(servers.next().expect("each of them was looked at")),
        At::Program(_) => Is::Plan(accounts.sign_in(provider)),
        _ => Is::Service {
            key: config.place_of_key(provider).map(|place| place.to_string()),
            address: config.address_of(provider),
        },
    };
    let offers = all().map(|provider| Offer {
        provider,
        is: is(provider),
    });
    Survey {
        offers: offers.collect(),
        accounts,
    }
}
