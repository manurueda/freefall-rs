//! Who thinks for the user: they look at everybody who could, and take one. The one
//! before goes on until somebody else has said a word.

use dardo_providers::{Pick, Provider, Trouble};
use futures_util::stream::once;

use super::{App, Errand, then};
use crate::notice::Notice;
use crate::view::Taken;

impl App {
    /// How each of them stands with the user now.
    pub(super) fn look_at_offers(&mut self) {
        let Some(thinker) = &self.thinker else { return };
        let offers = self.ports.brains.offers(thinker.config.clone());
        let news = async move {
            let offers = offers.await;
            then(move |app| app.view.offers = offers)
        };
        self.errands.start(Errand::Offers, once(news));
    }

    /// The models of one, with what they typed of it so far.
    pub(super) fn look_at_models_of(&mut self, pick: Pick) {
        let Some(thinker) = &self.thinker else { return };
        self.view.models = None;
        let models = self.ports.brains.models(pick, thinker.config.clone());
        let news = async move {
            let models = models.await;
            then(move |app| app.view.models = Some(models))
        };
        self.errands.start(Errand::ModelsOfOne, once(news));
    }

    pub(super) fn take(&mut self, pick: Pick) {
        let Some(thinker) = &self.thinker else { return };
        self.view.taken = Some(Taken {
            provider: pick.provider,
            end: None,
        });
        let take = self.ports.brains.take(pick, thinker.config.clone());
        let news = async move {
            let end = take.await;
            then(move |app| app.is_taken(end))
        };
        self.errands.start(Errand::Take, once(news));
    }

    fn is_taken(&mut self, end: Result<(), Trouble>) {
        if end.is_ok() {
            // Their settings file says from now on who it is, and what an older version
            // of the app wrote down would count before that.
            self.change(|settings| settings.model = None);
            self.mind.again();
        }
        if let Some(taken) = &mut self.view.taken {
            taken.end = Some(end);
        }
    }

    pub(super) fn forget_key(&mut self, provider: &'static Provider) {
        let forgotten = self.ports.brains.forget_key(provider);
        let news = async move {
            let forgotten = forgotten.await;
            then(move |app| match forgotten {
                Ok(()) => app.mind.again(),
                Err(why) => app.notify(&Notice::line(&why)),
            })
        };
        self.errands.start(Errand::ForgetKey, once(news));
    }
}
