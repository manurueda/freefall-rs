//! One list for the whole session. Whoever works from it waits here, whoever
//! changes it wakes them, and those who count, look things up or show it hear of
//! each change. What follows from one is for the list to say, and not for this.

mod beside;
mod noted;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::rc::Rc;
use std::time::Duration;

use dardo_gate::early::Early;
use dardo_kernel::job::{unless, wait_until};
use dardo_kernel::noted::{Noted, Notes};
use dardo_kernel::{Job, Sentence};
use dardo_lines::LineId;
use dardo_text::tongue::Tongue;
use futures_util::future::LocalBoxFuture;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until};

use crate::entry::{By, Entry, Hand, Id, What};
use crate::event::Event;
use crate::line::Line;
use crate::list::{Helpers, List, Told, Which};
use crate::quest::{Quest, Scouts};
use crate::shown::{Shown, Standing};
use crate::work::{Did, Ended, Given, Turn, Work};

/// The list of one session, for all who write on it and all who work from it.
pub struct Keeper {
    list: RefCell<List>,
    allows: fn(&str, &str) -> Early,
    notes: Rc<dyn Notes>,
    scouts: Rc<dyn Scouts>,
    /// What the scouts were told last.
    quests: RefCell<Vec<Quest>>,
    followers: RefCell<Vec<UnboundedSender<Event>>>,
    /// So often they have begun to talk.
    voices: Cell<u64>,
    /// Since when they are silent. `None`: they talk.
    silent: Cell<Option<Instant>>,
    /// Something is not as it was.
    news: Notify,
    _beside: Job<Infallible>,
}

/// What the Director is asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// All that is on the list, also what is over: they may want it back.
    pub entries: Vec<Entry>,
    /// Those of this order.
    pub sentences: Vec<Sentence>,
    /// Its lines that were not taken, and why.
    pub refused: Vec<String>,
    /// They say no more.
    pub finished: bool,
}

impl Keeper {
    /// `allows`: what the gate says to a step of what they said
    /// (`dardo_gate::early::of_words`). Only inside a `LocalSet`, like each [`Job`].
    pub fn new(
        helpers: Helpers,
        scouts: Rc<dyn Scouts>,
        notes: Rc<dyn Notes>,
        allows: fn(&str, &str) -> Early,
    ) -> Rc<Keeper> {
        let (told, events) = unbounded_channel();
        Rc::new_cyclic(|me| Keeper {
            list: RefCell::new(List::new(helpers)),
            allows,
            notes,
            _beside: Job::spawn(beside::goes_on(me.clone(), scouts.clone(), events)),
            scouts,
            quests: RefCell::default(),
            followers: RefCell::new(vec![told]),
            voices: Cell::default(),
            silent: Cell::new(Some(Instant::now())),
            news: Notify::new(),
        })
    }

    /// Every change of the list. The others hear of it when nobody holds the list
    /// any more, so each of them may ask or change it at once.
    fn change(&self, change: impl FnOnce(&mut List) -> Vec<Event>) {
        let events = change(&mut self.list.borrow_mut());
        self.tell(&events);
    }

    /// To whoever follows it, counts, looks things up or waits. Also when there is no
    /// event: one more sentence is none, and the Director has to be asked.
    fn tell(&self, events: &[Event]) {
        let talks = self.list.borrow().is_talking();
        let was_silent = self.silent.get().is_some();
        if talks == was_silent {
            self.voices.set(self.voices.get() + u64::from(talks));
            self.silent.set((!talks).then(Instant::now));
        }
        self.followers
            .borrow_mut()
            .retain(|follower| events.iter().all(|event| follower.send(event.clone()).is_ok()));
        let noted = noted::events(&self.list.borrow(), events);
        noted.into_iter().for_each(|what| self.notes.note(what));
        let quests = self.list.borrow().quests();
        if self.quests.replace(quests.clone()) != quests {
            self.scouts.wants(&quests);
            // For what they know already nobody goes out, and nobody comes back.
            self.looks_up();
        }
        self.news.notify_waiters();
    }

    /// Of all that somebody still wants to know, what the scouts know.
    fn looks_up(&self) {
        let quests = self.list.borrow().quests();
        let found = |quest: Quest| Some((self.scouts.found(&quest)?, quest));
        let found: Vec<_> = quests.into_iter().filter_map(found).collect();
        if found.is_empty() {
            return;
        }
        self.change(|list| {
            let finds = found.into_iter().map(|(finding, quest)| list.finds(&quest, finding));
            finds.flatten().collect()
        });
    }

    fn forgets(&self, order: u32) {
        self.change(|list| list.forgets(order));
    }
}

/// What they say. Each does what [`List`] says of its function of that name.
impl Keeper {
    pub fn speaks(&self, tongue: Tongue) {
        self.list.borrow_mut().speaks(tongue);
    }

    pub fn knows(&self, names: Vec<String>) {
        self.list.borrow_mut().knows(names);
    }

    pub fn talks(&self) {
        self.change(List::talks);
    }

    pub fn hears(&self, sentence: Sentence) {
        self.notes.note(noted::sentence(&sentence));
        self.change(|list| list.hears(sentence));
    }

    pub fn stands(&self, number: u64) {
        self.notes.note(Noted::Stands(number));
        self.change(|list| {
            list.stands(number);
            vec![]
        });
    }

    pub fn leaves_out(&self, number: u64) {
        self.change(|list| list.leaves_out(number));
    }

    pub fn finishes(&self) {
        self.change(List::finishes);
    }

    pub fn misses_the_end(&self) {
        self.change(List::misses_the_end);
    }

    pub fn goes_whole(&self, words: String) -> Given {
        let (given, events) = self.list.borrow_mut().goes_whole(words, Instant::now());
        self.tell(&events);
        given
    }

    pub fn may_go_whole(&self) -> bool {
        self.list.borrow().may_go_whole()
    }

    pub fn has_heard(&self) -> bool {
        self.list.borrow().has_heard()
    }

    pub fn goes_on(&self) -> bool {
        self.list.borrow().goes_on()
    }

    /// Nothing has come of that question yet, so it can still be [`Keeper::not_yet`].
    pub fn is_on_trial(&self, id: Id) -> bool {
        self.list.borrow().is_on_trial(id)
    }

    pub fn came_of(&self, id: Id) {
        self.change(|list| {
            list.came_of(id);
            vec![]
        });
    }

    pub fn not_yet(&self, id: Id) {
        self.change(|list| list.not_yet(id));
    }

    pub fn leaves(&self) {
        self.change(List::leaves);
    }

    /// Waits until they have finished and there is something that they have not seen.
    pub async fn untold(&self) -> Vec<(Id, Told)> {
        let untold = || Some(self.list.borrow_mut().untold()).filter(|untold| !untold.is_empty());
        wait_until(&self.news, untold).await
    }

    pub fn stops(&self) {
        self.change(List::stops);
    }

    pub fn takes_back(&self, which: Which) {
        self.change(|list| list.takes_back(which));
    }
}

/// For whoever asks the Director.
impl Keeper {
    /// Waits until it has to be asked. From then on it is, until it has `answered`
    /// or is `lost`.
    pub async fn question(&self) -> Question {
        wait_until(&self.news, || self.asks()).await
    }

    fn asks(&self) -> Option<Question> {
        let mut list = self.list.borrow_mut();
        let asked = list.asks()?;
        let (entries, sentences) = list.told();
        Some(Question {
            entries,
            sentences,
            refused: asked.refused,
            finished: asked.finished,
        })
    }

    pub fn tells(&self, line: Line) {
        self.change(|list| list.tells(line, self.allows));
    }

    pub fn answered(&self) {
        self.change(List::answered);
    }

    pub fn lost(&self) {
        self.change(List::lost);
    }

    /// Waits until nobody waits for the answer to the last question any more: it is over,
    /// or they have stopped everything, or said more.
    pub async fn needs_no_answer(&self) {
        let last = self.list.borrow().is_asked();
        let is_over = || last.is_none() || self.list.borrow().is_asked() != last;
        wait_until(&self.news, || is_over().then_some(())).await;
    }

    /// Waits until they begin to talk the next time.
    pub async fn voice(&self) {
        let until_now = self.voices.get();
        wait_until(&self.news, || (self.voices.get() > until_now).then_some(())).await;
    }

    /// Waits until they have finished and been silent for so long since, counted
    /// from now at the earliest. When they talk again it begins anew.
    pub async fn silent_for(&self, time: Duration) {
        let now = Instant::now();
        loop {
            let since = wait_until(&self.news, || self.silent.get()).await;
            let is_over = sleep_until(since.max(now) + time);
            if unless(self.voice(), is_over).await.is_ok() {
                return;
            }
        }
    }
}

/// What comes from elsewhere: typed, or from another program.
impl Keeper {
    pub fn adds(&self, by: By, what: What) -> Id {
        let (id, events) = self.list.borrow_mut().adds(by, what);
        self.tell(&events);
        id
    }

    pub fn takes(&self, id: Id, hand: Hand) {
        self.change(|list| list.takes(id, hand, Instant::now()));
    }
}

/// For whoever shows it, and whoever keeps it.
impl Keeper {
    pub fn shown(&self) -> Vec<Shown> {
        self.list.borrow().shown()
    }

    pub fn standing(&self) -> Standing {
        self.list.borrow().standing()
    }

    /// The user's own words for all that is not over yet, for after a restart.
    pub fn left(&self) -> Vec<String> {
        self.list.borrow().left()
    }

    pub fn restores(&self, left: Vec<String>) {
        self.change(|list| list.restores(left));
    }

    pub fn takes_up(&self) {
        self.change(List::takes_up);
    }

    /// Something of what they said or typed goes on by itself, or they talk.
    pub fn is_open(&self) -> bool {
        self.list.borrow().has_open()
    }

    /// Waits until nothing of that is left to do.
    pub async fn over(&self) {
        wait_until(&self.news, || (!self.is_open()).then_some(())).await;
    }

    /// All that happens from now on, one after the other.
    pub fn follow(&self) -> UnboundedReceiver<Event> {
        let (told, events) = unbounded_channel();
        self.followers.borrow_mut().push(told);
        events
    }
}

impl Work for Keeper {
    fn next(&self, hand: Hand) -> LocalBoxFuture<'_, Vec<Given>> {
        if self.list.borrow_mut().lets_go(hand) {
            self.news.notify_waiters();
        }
        Box::pin(wait_until(&self.news, move || {
            let (given, events) = self.list.borrow_mut().next(hand, Instant::now());
            // Whoever tells that nothing has happened wakes himself.
            if given.is_empty() {
                return None;
            }
            self.tell(&events);
            Some(given)
        }))
    }

    fn news(&self, id: Id) -> LocalBoxFuture<'_, Turn> {
        Box::pin(wait_until(&self.news, move || self.list.borrow_mut().turn(id)))
    }

    fn did(&self, id: Id, did: Did) {
        self.change(|list| list.did(id, did.line));
    }

    fn ends(&self, id: Id, how: Ended) {
        self.change(|list| list.ends(id, how));
    }

    fn has_finished(&self, id: Id) -> bool {
        self.list.borrow().has_finished(id)
    }

    fn order(&self, id: Id) -> u32 {
        self.list.borrow().get(id).map_or(0, |entry| entry.order)
    }

    fn ran(&self, id: Id) -> Vec<LineId> {
        self.list.borrow().get(id).map_or(vec![], |entry| entry.ran.clone())
    }

    fn goes_out(&self, id: Id) -> bool {
        self.list.borrow().goes_out(id)
    }
}
