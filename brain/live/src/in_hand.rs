//! What a hand has of the list: what is under way, what comes after that, and the command that it holds. The hand, its
//! tools and its commands share it, and all that they say to the list goes through here.

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::future::pending;
use std::iter::{once, repeat};
use std::rc::Rc;

use dardo_gate::early::Why;
use dardo_kernel::job::wait_until;
use dardo_list::{Ended, Given, Hand, Hold, Id, Turn, What, Work};
use futures_util::future::select_all;
use tokio::sync::Notify;
use tokio::sync::futures::Notified;

use crate::desk::Desk;

pub struct InHand {
    hand: Hand,
    work: Rc<dyn Work>,
    desk: Rc<dyn Desk>,
    /// Under way in one go. The lines are for the first one.
    given: RefCell<Vec<Given>>,
    /// The last of them is crossed off. It ends so once the reply is over, for more lines may come.
    crossed_off: RefCell<Option<Ended>>,
    /// The model has crossed off some of them.
    has_ticks: Cell<bool>,
    /// A command of the first one waits until they have finished. The list has all of them back meanwhile.
    holds: Cell<bool>,
    /// Somebody else needs the turn that it keeps for that command.
    is_wanted: Cell<bool>,
    /// It has these, too, and has not begun with them.
    later: RefCell<Vec<Given>>,
    /// Any of that is another one, or they have finished.
    changed: Notify,
}

impl InHand {
    pub fn new(hand: Hand, work: Rc<dyn Work>, desk: Rc<dyn Desk>) -> InHand {
        InHand {
            hand,
            work,
            desk,
            given: RefCell::default(),
            crossed_off: RefCell::default(),
            has_ticks: Cell::default(),
            holds: Cell::default(),
            is_wanted: Cell::default(),
            later: RefCell::default(),
            changed: Notify::new(),
        }
    }

    /// All that it may do now. From then on it has that, so whoever gets it lets it be kept or taken at once.
    pub async fn next(&self) -> Vec<Given> {
        self.work.next(self.hand).await
    }

    /// See [`Work::order`].
    pub fn order(&self, id: Id) -> u32 {
        self.work.order(id)
    }

    /// Whether what cannot be taken back may go out for that one.
    pub fn may_go_out(&self, id: Id) -> bool {
        self.work.has_finished(id)
    }

    /// Neither under way nor to do after that.
    pub fn is_empty(&self) -> bool {
        self.given.borrow().is_empty() && self.later.borrow().is_empty()
    }

    /// Nothing else is to do after what is under way.
    pub fn is_alone(&self) -> bool {
        self.later.borrow().is_empty()
    }

    /// It does these after what is under way.
    pub fn keeps(&self, given: Vec<Given>) {
        self.later.borrow_mut().extend(given);
        self.changed.notify_waiters();
    }

    /// Those that it has not begun with and that have to wait end so.
    pub fn puts_off(&self, how: &Ended, has_to_wait: impl Fn(&Given) -> bool) {
        let (wait, stay) = self.later.take().into_iter().partition(has_to_wait);
        self.later.replace(stay);
        for Given { id, .. } in wait {
            self.work.ends(id, how.clone());
        }
        self.changed.notify_waiters();
    }

    /// It begins with what comes first of all that it has. Parts that follow each other are done in one go, and alone
    /// what has to go back, and what is all of their words.
    pub fn begins(&self) -> Vec<Given> {
        let mut now = self.later.take();
        let later = now.split_off(in_one_go(&now));
        self.later.replace(later);
        self.takes(now.clone());
        now
    }

    /// These are under way from now on.
    pub fn takes(&self, given: Vec<Given>) {
        self.given.replace(given);
        self.has_ticks.set(false);
        self.goes_on();
    }

    /// What the lines are for now.
    pub fn now(&self) -> Option<Id> {
        self.given.borrow().first().map(|given| given.id)
    }

    /// The number of one that is under way, as the model writes it.
    pub fn named(&self, which: &str) -> Option<Id> {
        let id = which.parse().ok()?;
        self.ids().contains(&id).then_some(id)
    }

    /// Those under way that have not ended, each with its words.
    pub fn left(&self) -> Vec<(Id, String)> {
        // Then it is the only one.
        if self.crossed_off.borrow().is_some() {
            return vec![];
        }
        let given = self.given.borrow();
        given.iter().map(|given| (given.id, words(&given.what))).collect()
    }

    /// What the model hears when it ends its work and some of several have no tick.
    pub fn unticked(&self) -> Option<String> {
        let left = self.left();
        let were_several = left.len() > 1 || self.has_ticks.get() && !left.is_empty();
        were_several.then(|| {
            format!(
                "Still on the list: {}. Cross off by its number what is done, do what is not, and end once more.",
                numbered(&left)
            )
        })
    }

    /// They have, for all that is under way. With nothing in hand nobody works for the list, and all is as without one.
    pub fn has_finished(&self) -> bool {
        self.now().is_none_or(|id| self.may_go_out(id))
    }

    /// Ends as soon as that is so.
    pub async fn finishes(&self) {
        wait_until(&self.changed, || self.has_finished().then_some(())).await;
    }

    /// The model says how that one ended. The last one stays until the reply is over: no line runs that is for nobody.
    pub fn crosses_off(&self, id: Id, how: Ended) {
        self.has_ticks.set(true);
        let is_last = self.given.borrow().len() == 1;
        match is_last {
            true => drop(self.crossed_off.replace(Some(how))),
            false => self.ends(id, how),
        }
    }

    /// The lines from now on are for the one after it.
    pub fn ends(&self, id: Id, how: Ended) {
        self.given.borrow_mut().retain(|given| given.id != id);
        self.work.ends(id, how);
        self.goes_on();
    }

    /// All that is under way is done. `words`: for them, when nobody has shown them.
    pub fn is_done(&self, words: String) {
        let crossed_off = self.crossed_off.take();
        let ids = self.ids();
        let last = ids.last().copied();
        for id in ids {
            self.ends(
                id,
                match &crossed_off {
                    Some(Ended::Failed(why)) => Ended::Failed(why.clone()),
                    _ if Some(id) == last => Ended::Done(words.clone()),
                    _ => Ended::Done(String::new()),
                },
            );
        }
    }

    /// The question is over before all of it is done: this became of the first one that is left, and that of the
    /// `others`.
    pub fn is_over(&self, first: Ended, others: Ended) {
        self.crossed_off.take();
        for (id, how) in self.ids().into_iter().zip(once(first).chain(repeat(others))) {
            self.ends(id, how);
        }
    }

    /// The work was dropped, and all that is not done goes back.
    pub fn gives_back(&self) {
        let how = self.crossed_off.take().unwrap_or(Ended::GivesBack);
        let given = self.given.take();
        // The list knows already of what waits.
        if !self.holds.take() {
            given.iter().for_each(|given| self.work.ends(given.id, how.clone()));
        }
        self.puts_off(&Ended::GivesBack, |_| true);
        self.goes_on();
    }

    /// The first one was a question to them, and they say something to it. All others go back, and so does one with a
    /// command that waits: nobody has asked them about that.
    pub fn asks(&self) {
        match self.holds.get() {
            true => self.lets_go_of_what_waits(),
            false => self.is_over(Ended::Asks(String::new()), Ended::GivesBack),
        }
        self.gives_back();
    }

    /// It is as if nobody had given it what is under way, and the list hears nothing of that. What it has not begun with
    /// goes back: nobody else would do it.
    pub fn forgets(&self) {
        self.given.take();
        self.gives_back();
    }

    /// The command under way has to wait, for this reason, and all behind it. This ends once it may be tried again. What
    /// may begin before that is for the list to say, so all others go back.
    pub async fn holds(&self, why: Why) {
        let waits = Ended::Waits(Hold::Gate(why));
        for (id, how) in self.ids().into_iter().zip(once(waits).chain(repeat(Ended::GivesBack))) {
            self.work.ends(id, how);
        }
        self.is_wanted.set(false);
        self.holds.set(true);
        self.puts_off(&Ended::GivesBack, |_| true);
        wait_until(&self.changed, || (!self.holds.get()).then_some(())).await;
    }

    pub fn is_holding(&self) -> bool {
        self.holds.get()
    }

    /// Somebody else needs the turn while a command only waits. The hand drops its work for that, so this never ends.
    pub async fn gives_way(&self) -> Infallible {
        self.is_wanted.set(true);
        self.changed.notify_waiters();
        pending().await
    }

    /// Its work has to be dropped, for somebody else to act.
    pub fn is_in_the_way(&self) -> bool {
        self.holds.get() && self.is_wanted.get()
    }

    /// The command that waits is dropped by the hand itself. The list has its entry already and hears that nobody holds
    /// it any more. When the list is why it is dropped, it knows that.
    pub fn lets_go_of_what_waits(&self) {
        if self.holds.get()
            && let Some(id) = self.now()
        {
            self.work.ends(id, Ended::GivesBack);
        }
    }

    /// The list gives out the `next` ones while a command waits. When they begin with all that its reply is for, and
    /// that is as it was, the command goes out, and the others are done after it. If not they come back as an error, and
    /// the command does not go: what they changed or left out is behind it in the same reply.
    pub fn lets_go(&self, mut next: Vec<Given>) -> Result<(), Vec<Given>> {
        let goes_on = {
            let given = self.given.borrow();
            let is_same =
                |(was, is): (&Given, &Given)| (was.id, &was.what) == (is.id, &is.what) && is.undoes.is_empty();
            next.len() >= given.len() && given.iter().zip(&next).all(is_same)
        };
        if !goes_on {
            return Err(next);
        }
        let more = next.split_off(self.ids().len());
        self.given.replace(next);
        self.holds.set(false);
        self.keeps(more);
        Ok(())
    }

    /// They want one that it has in another way, or no longer. When they have finished, whoever waits for that here
    /// hears of it, and nobody else has to.
    pub async fn news(&self) -> (Id, Turn) {
        loop {
            let has = if self.holds.get() { 1 } else { usize::MAX };
            let later = self.later.borrow().iter().map(|given| given.id).collect::<Vec<_>>();
            let ids: Vec<Id> = self.ids().into_iter().take(has).chain(later).collect();
            if ids.is_empty() {
                return pending().await;
            }
            let each = ids
                .into_iter()
                .map(|id| Box::pin(async move { (id, self.work.news(id).await) }));
            let ((id, turn), ..) = select_all(each).await;
            if turn != Turn::Finished {
                return (id, turn);
            }
            self.changed.notify_waiters();
        }
    }

    /// It has not begun with that one, so only that goes back. False: it is under way.
    pub fn leaves(&self, id: Id) -> bool {
        let is_later = self.later.borrow().iter().any(|given| given.id == id);
        if is_later {
            self.puts_off(&Ended::GivesBack, |given| given.id == id);
        }
        is_later
    }

    /// Ends when it has others, or holds a command, or no longer does.
    pub fn changes(&self) -> Notified<'_> {
        self.changed.notified()
    }

    fn ids(&self) -> Vec<Id> {
        self.given.borrow().iter().map(|given| given.id).collect()
    }

    fn goes_on(&self) {
        self.desk.works_for(self.now());
        self.changed.notify_waiters();
    }
}

/// So many of them, from the first one.
fn in_one_go(given: &[Given]) -> usize {
    let is_alone = |given: &Given| !given.undoes.is_empty() || matches!(given.what, What::Whole(_));
    match given.iter().position(is_alone) {
        Some(at) => at.max(1),
        None => given.len(),
    }
}

/// What there is to do, as the model reads it.
pub fn words(what: &What) -> String {
    match what {
        What::Whole(words) | What::Do(words) => words.clone(),
        What::Answer(words) => format!("answer them: {words}"),
        What::Find(quest) => format!("find out: {}", quest.asks),
        What::Text { to, text } => format!("write to {to}: {}", text.whole()),
        What::Send(_) => "send it".into(),
    }
}

/// The parts with their numbers: `3. "open the mail" 4. "find the bill"`.
pub fn numbered(parts: &[(Id, String)]) -> String {
    let each: Vec<String> = parts.iter().map(|(id, words)| format!("{id}. \"{words}\"")).collect();
    each.join(" ")
}

#[cfg(test)]
mod tests;
