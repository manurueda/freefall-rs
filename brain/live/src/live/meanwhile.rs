//! The conversation with a list of what they want. The hand works while they talk: what they say changes the list, and
//! only what is for the hand itself breaks that off.
//!
//! What they say goes one of two ways. All their words are one question to the model, exactly as without a list, as long
//! as nothing has begun: [`Next::Whole`]. From then on the Director makes entries of their sentences, and the hand does
//! those one after another: [`Next::Works`]. Which way it is says the [`Keeper`](dardo_list::Keeper), and for whom the
//! words are says [`Meant`](crate::meant::Meant). Here is only who waits for whom.

mod heeds;

use std::convert::Infallible;
use std::future::pending;
use std::mem::take;
use std::pin::pin;
use std::time::Duration;

use dardo_kernel::job::unless;
use dardo_kernel::{Job, SpeechError};
use dardo_list::{Given, Hand, Id, Told};
use futures_util::FutureExt;
use tokio::sync::{SetOnce, oneshot};
use tokio::time::{sleep, sleep_until};

use self::heeds::{Heeds, Trial};
use super::{Event, Meanwhile, SOON, Talk, Task, is_noise};
use crate::desk::News;
use crate::directed::directs;
use crate::ears::Heard;
use crate::meant::{Are, Asks, End, Goes, Then};
use crate::operator::{Operator, Whole};
use crate::thinking::BLINK;

/// What the model hears of the lines that did not run any more.
const THEY_STOPPED: &str = "not run: the user said stop";
const THEY_PRESSED: &str = "not run: the user stopped it";
const IT_WAITED: &str = "not run: it waited, and comes again";
const IT_ENDED: &str = "not run: the conversation ended";

/// `talk` is the conversation without a list, and what is the same there is done there.
pub(super) struct Alongside {
    talk: Talk,
    operator: Operator,
    heeds: Heeds,
    /// Something was at work when they said stop.
    was_busy: bool,
    /// Nobody hears them any more: whoever waits until all is done and told.
    leaves: Option<oneshot::Sender<()>>,
    /// Who works beside the hand for as long as the conversation lives.
    _others: Vec<Job<Infallible>>,
}

/// What there is to do.
enum Next {
    /// Nothing, and nobody talks.
    Rests,
    /// What nobody has asked for just now: a job has ended, an app asks, or "cancel" is for what an app shows.
    AtOnce(Task),
    /// What stands on the list. As long as there is nothing, the model gets ready.
    Works,
    /// All their words, as one question. `counts`: they have finished.
    Whole { task: Task, counts: bool },
    /// Nothing before they have finished or go on: "stop" can become "stop the music".
    Stands,
}

/// Why the hand has let go of what it did.
enum Left {
    /// This came while nothing was under way, so it goes the way of a conversation without a list.
    Free(Event),
    /// Nothing is left to do.
    Rests,
    /// All their words, as one question, came to this end.
    Came(Whole),
    /// They go on, and all their words had gone out as if they had finished.
    TheyGoOn,
    /// All their words go to the model, and they may go on.
    Asks,
    /// They have finished, and that is what it means.
    Ends(End),
    /// It had asked them something or given them time, and this is no answer to that. `asked`: a line waited for their yes
    /// or no.
    Listens {
        said: Result<String, SpeechError>,
        asked: bool,
    },
    Stops,
    /// They have taken the mouse.
    TheirHands,
}

/// What comes first of all that is waited for.
enum Came {
    Event(Event),
    /// They were silent for long enough.
    IsQuiet,
    /// The order does no harm, and nobody has to know whether they go on.
    SaysItAll,
    Untold(Vec<(Id, Told)>),
    IsThrough,
    Worked(Whole),
}

impl Drop for Alongside {
    /// They muted it, or whoever answered is gone. The rest of it is as without a list: see the drop of [`Talk`].
    fn drop(&mut self) {
        self.operator.breaks_off(&mut self.talk.mind, IT_ENDED);
        self.heeds.keeper.leaves();
    }
}

impl Alongside {
    pub fn new(talk: Talk, meanwhile: Meanwhile) -> Alongside {
        let Meanwhile { list, director } = meanwhile;
        let (keeper, desk) = (list.keeper, talk.desk.clone());
        Alongside {
            operator: Operator::new(Hand::Operator(0), keeper.clone(), list.back, desk.clone()),
            _others: vec![Job::spawn(directs(director, keeper.clone(), desk.clone()))],
            heeds: Heeds::new(keeper, desk),
            was_busy: false,
            leaves: None,
            talk,
        }
    }

    pub async fn go_on(mut self) {
        let mut next = Next::Rests;
        loop {
            next = match next {
                Next::Rests => self.rests().await,
                Next::AtOnce(task) => self.does_at_once(task).await,
                next => self.works(next).await,
            };
        }
    }

    async fn rests(&mut self) -> Next {
        while let Some(untold) = self.heeds.keeper.untold().now_or_never() {
            self.heeds.tells_them(untold);
        }
        if let Some(leaves) = self.leaves.take() {
            // Nobody may wait for it any more.
            let _ = leaves.send(());
        }
        self.heeds.rests();
        let talk = &mut self.talk;
        // The hand was at something else since, and they were told the question only now.
        talk.mind.history.asks |= self.heeds.is_asked();
        talk.is_at_work.set(talk.goes_on() || self.heeds.keeper.is_open());
        let event = talk.rest().await;
        self.reacts(event).await
    }

    /// As without a list: their first sound breaks it off.
    async fn does_at_once(&mut self, task: Task) -> Next {
        self.talk.is_at_work.set(true);
        let event = self.talk.answer(task).await;
        // It hears them itself while a line waits for them, and the list has to know what they said.
        let missed = take(&mut self.talk.missed);
        let began = matches!(event, Some(Event::Heard(Heard::Talking)));
        if self.talk.user.talking && !began {
            self.heeds.they_talk();
        }
        for heard in missed {
            let then = self.heeds.hears(heard, self.talk.user.asked.is_some());
            self.heeds.tells(then.list);
        }
        match event {
            Some(event) => self.reacts(event).await,
            None => Next::Works,
        }
    }

    /// Nothing is under way, so all is as without a list, and the list hears of it.
    async fn reacts(&mut self, event: Event) -> Next {
        let (talk, heeds) = (&mut self.talk, &mut self.heeds);
        talk.mind.tongue = talk.desk.tongue();
        match event {
            Event::Heard(Heard::Talking) => {
                talk.user.talks(talk.goes_on());
                heeds.they_talk();
                heeds.is_theirs = false;
                (self.leaves, self.was_busy) = (None, false);
                Next::Works
            }
            Event::Heard(heard @ (Heard::Sentence(_) | Heard::Stands(_))) => {
                let then = heeds.hears(heard, talk.user.asked.is_some());
                self.follows(then)
            }
            Event::Heard(Heard::Paused(said)) => self.they_pause(said, false),
            Event::Heard(Heard::Done) => {
                let end = heeds.they_finish();
                self.ends(end).await
            }
            Event::Finishes(leaves) => {
                self.leaves = Some(leaves);
                talk.sounds.ears.forget();
                let goes_on = talk.goes_on();
                let is_talking = talk.user.talking;
                match is_talking.then(|| heeds.nobody_hears_them(&mut talk.user, goes_on)) {
                    None | Some(End::Counts) => Next::Works,
                    Some(end) => self.ends(end).await,
                }
            }
            // Nothing is under way that could make room.
            Event::TheirHands if talk.user.talking => Next::Works,
            Event::TheirHands => Next::Rests,
            Event::Stop => {
                heeds.forgets();
                heeds.keeper.stops();
                self.was_busy = false;
                self.talk.react(Event::Stop).await;
                Next::Rests
            }
            Event::Note(_) | Event::AppAsks(_) => {
                let task = self.talk.react(event).await;
                task.map_or(Next::Rests, Next::AtOnce)
            }
        }
    }

    /// `is_for_the_hand`: it had asked them something or given them time, and has let go of its work for these words.
    fn they_pause(&mut self, said: Result<String, SpeechError>, is_for_the_hand: bool) -> Next {
        let (talk, heeds) = (&mut self.talk, &mut self.heeds);
        let is_for_the_model = talk.takes(said, heeds.trial.is_some());
        let request = talk.user.request();
        // A noise can be a reason to go on with what was broken off.
        let is_nothing = request.words.is_empty() && request.interrupted.is_none() && !talk.mind.waits();
        let are = match is_for_the_model && !is_nothing {
            true => heeds::are(&talk.user).unwrap_or(Are::Words),
            false => Are::Nothing,
        };
        let then = heeds.they_pause(are, is_for_the_hand, &talk.user, talk.sounds.ears.quiet_since);
        self.follows(then)
    }

    /// The same as [`Heeds::follows`], when nothing is under way.
    fn follows(&mut self, then: Then) -> Next {
        self.heeds.tells(then.list);
        match (then.hand, then.asks) {
            (Goes::Stops, _) => Next::Stands,
            (_, Asks::Now) => self.asks(false),
            (_, Asks::At(at)) => {
                self.heeds.asks_at = Some(at);
                Next::Works
            }
            (_, Asks::Not) => Next::Works,
        }
    }

    /// All that they said goes to the model as it is.
    fn asks(&mut self, counts: bool) -> Next {
        self.takes_back();
        self.heeds.asks_at = None;
        match self.talk.words() {
            Some(task) => Next::Whole { task, counts },
            None => Next::Works,
        }
    }

    /// Nothing has come of the last question, so it is a part of what they say next. False: there is none like that.
    fn takes_back(&mut self) -> bool {
        let Some(Trial { id, request }) = self.heeds.trial.take() else {
            return false;
        };
        self.operator.takes_back(&mut self.talk.mind);
        self.heeds.keeper.not_yet(id);
        self.talk.user.unanswered = request;
        true
    }

    /// They have finished, and nothing is under way.
    async fn ends(&mut self, end: End) -> Next {
        let was_busy = take(&mut self.was_busy);
        let talk = &mut self.talk;
        // "… and then open the mail. No, stop."
        talk.user.stops |= end == End::Stops;
        let (was_asked, was_busy) = (talk.user.asked.is_some(), was_busy || talk.goes_on());
        talk.user.finishes();
        match end {
            End::Asks => return self.asks(true),
            End::Stops => self.heeds.keeper.stops(),
            End::Counts => self.heeds.counts(&self.talk.user),
        }
        match self.talk.nothing_for_the_model(was_asked, was_busy).await {
            Some(task) => Next::AtOnce(task),
            None => Next::Works,
        }
    }

    /// The hand lets go of all that it has. The list hears of it when they have finished: they may still go on.
    fn stops(&mut self) {
        if !self.takes_back() {
            self.operator.breaks_off(&mut self.talk.mind, THEY_STOPPED);
        }
        self.was_busy = true;
    }

    /// The hand works, and hears nothing of what they say but what is for it.
    async fn works(&mut self, next: Next) -> Next {
        let (is_whole, stands) = (matches!(next, Next::Whole { .. }), matches!(next, Next::Stands));
        let (mut order, mut request, mut look, mut counts) = (None, None, false, false);
        if let Next::Whole { task, counts: finished } = next {
            (order, request, look, counts) = (task.order, task.request, task.look, finished);
        }
        let words = request.as_ref().map_or(String::new(), |request| request.words.clone());
        let given = SetOnce::<Given>::new();
        let left = {
            let was_open = self.talk.goes_on();
            let is_elsewhere = self.talk.is_elsewhere();
            let Alongside {
                talk,
                operator,
                heeds,
                leaves,
                ..
            } = &mut *self;
            let Talk {
                sounds,
                user,
                mind,
                desk,
                is_at_work,
                ..
            } = talk;
            let (thinking, gives_time) = (mind.thinking.clone(), mind.gives_time.clone());
            let has_begun = operator.has_begun();
            // They may be set when the last work was dropped.
            gives_time.set(false);
            thinking.waits(false);
            if is_whole {
                // It was about the question before this one, and the hand has not begun with this one yet.
                has_begun.set(false);
            }
            let is_harmless = order.as_ref().is_some_and(|order| order.is_harmless);
            let soon = if desk.is_ultra_fast() { Duration::ZERO } else { SOON };
            let mut soon = pin!(sleep(soon));
            // They have finished: from now on it counts, and stands on the list as one entry.
            let gives = |heeds: &mut Heeds| {
                let entry = heeds.keeper.goes_whole(words.clone());
                heeds.trial = Some(Trial {
                    id: entry.id,
                    request: None,
                });
                let _ = given.set(entry);
                thinking.begins(BLINK);
            };
            if counts {
                gives(heeds);
            }
            let mut hand = pin!(async {
                if is_whole {
                    operator.whole(mind, order, request.as_ref(), look, &given).await
                } else if stands {
                    pending().await
                } else {
                    match operator.works(mind).await {}
                }
            });
            // They began to talk while they had time to look, or about what only they can do. Nothing goes on until it is
            // known whether that was only a noise, or what they say.
            let mut holds = false;
            loop {
                is_at_work.set(is_whole || was_open || heeds.keeper.is_open());
                let is_out = is_whole && !given.initialized();
                let came = {
                    let event = async { Came::Event(sounds.next().await) };
                    let is_quiet = async {
                        match heeds.asks_at {
                            Some(at) => sleep_until(at).await,
                            None => pending().await,
                        }
                        Came::IsQuiet
                    };
                    let says_it_all = async {
                        match is_harmless && is_out {
                            true => soon.as_mut().await,
                            false => pending().await,
                        }
                        Came::SaysItAll
                    };
                    let untold = async { Came::Untold(heeds.keeper.untold().await) };
                    let is_through = async {
                        match is_whole || stands || user.talking {
                            true => pending().await,
                            // Somebody else can be the last one who does something for them.
                            false => heeds.keeper.over().await,
                        }
                        Came::IsThrough
                    };
                    let worked = async {
                        if holds {
                            pending::<()>().await;
                        }
                        Came::Worked(hand.as_mut().await)
                    };
                    let hears = first(event, first(is_quiet, says_it_all));
                    first(hears, first(untold, first(is_through, worked))).await
                };
                // Before anything else is told to the list.
                if has_begun.get() {
                    heeds.came_of();
                }
                // The list is open from their first sentence on. So that does not say whether anything is under way.
                let is_free = stands || !is_whole && heeds.trial.is_none() && heeds.keeper.may_go_whole();
                let event = match came {
                    Came::Event(event) => event,
                    Came::IsQuiet => {
                        heeds.asks_at = None;
                        let may_go_whole = heeds.may_go_whole(user);
                        let then = heeds.meant.is_quiet(may_go_whole);
                        match heeds.follows(then, is_out) {
                            Some(left) => break left,
                            None => continue,
                        }
                    }
                    Came::SaysItAll => {
                        if let Some(last) = sounds.ears.finish() {
                            let then = heeds.hears(Heard::Sentence(last), user.asked.is_some());
                            heeds.tells(then.list);
                        }
                        Event::Heard(Heard::Done)
                    }
                    Came::Untold(untold) => {
                        heeds.tells_them(untold);
                        continue;
                    }
                    Came::IsThrough => break Left::Rests,
                    Came::Worked(whole) => break Left::Came(whole),
                };
                let left = match event {
                    Event::Heard(heard @ (Heard::Sentence(_) | Heard::Stands(_))) => {
                        let then = heeds.hears(heard, heeds.is_theirs || user.asked.is_some());
                        heeds.follows(then, is_out)
                    }
                    event if is_free => Some(Left::Free(event)),
                    Event::Heard(Heard::Talking) if is_out => Some(Left::TheyGoOn),
                    Event::Heard(Heard::Talking) => {
                        user.talks(true);
                        thinking.ends();
                        heeds.they_talk();
                        *leaves = None;
                        sounds.ears.is_patient = gives_time.get();
                        heeds.is_theirs = user.asked.is_some() || gives_time.get() && heeds.is_about_that();
                        holds = gives_time.get() || user.is_at_theirs();
                        None
                    }
                    Event::Heard(Heard::Paused(said)) => {
                        let was_noise = holds && said.as_ref().is_ok_and(|words| is_noise(words));
                        holds &= user.is_at_theirs();
                        let is_nothing = user.answers_at_work(&said) || was_noise;
                        // Before anything has come of the question, the line that waits is one of a job.
                        if !is_nothing && heeds.is_theirs && heeds.trial.is_none() {
                            let asked = desk.question().is_some();
                            break Left::Listens { said, asked };
                        }
                        let quiet_since = sounds.ears.quiet_since;
                        let are = match is_nothing {
                            true => Are::Nothing,
                            false => {
                                let may_say_for_whom = heeds.trial.is_some() && !is_elsewhere && user.asked.is_none();
                                heeds.takes(user, said, quiet_since, may_say_for_whom)
                            }
                        };
                        let then = heeds.they_pause(are, false, user, quiet_since);
                        heeds.follows(then, is_out)
                    }
                    Event::Heard(Heard::Done) => {
                        holds = false;
                        match heeds.they_finish() {
                            End::Counts => {
                                user.finishes();
                                match is_out {
                                    true => gives(heeds),
                                    false => heeds.counts(user),
                                }
                                thinking.begins(BLINK);
                                if heeds::are(user) == Some(Are::Mute) {
                                    desk.tell(News::Muted);
                                }
                                None
                            }
                            end => Some(Left::Ends(end)),
                        }
                    }
                    Event::Finishes(over) => {
                        *leaves = Some(over);
                        sounds.ears.forget();
                        if is_out && !desk.is_unfinished(&words) {
                            // Whether they would have gone on nobody will know.
                            heeds.they_finish();
                            user.finishes();
                            gives(heeds);
                            None
                        } else {
                            // What has gone out ends in the middle of a sentence, and that is for nobody.
                            let goes_on = !is_out || request.as_ref().is_some_and(|request| request.goes_on);
                            let end = user.talking.then(|| heeds.nobody_hears_them(user, goes_on));
                            end.filter(|end| is_out || *end != End::Counts).map(Left::Ends)
                        }
                    }
                    // Their words have gone out, and nobody has done anything for them yet.
                    Event::TheirHands if is_out => None,
                    Event::TheirHands => Some(Left::TheirHands),
                    Event::Stop => Some(Left::Free(Event::Stop)),
                    // Nobody looks for these while something is under way.
                    Event::Note(_) | Event::AppAsks(_) => None,
                };
                if let Some(left) = left {
                    break left;
                }
            }
        };
        let is_out = is_whole && !given.initialized();
        if is_whole && !is_out {
            // It has the words of the question before it as well, when nothing had come of that one.
            self.talk.user.unanswered = None;
        }
        if let Some(trial) = &mut self.heeds.trial
            && is_whole
        {
            trial.request = request;
        }
        self.has_let_go(left, is_out).await
    }

    /// The mind is free again. `is_out`: all their words were a question, and nobody knew yet whether they had finished.
    async fn has_let_go(&mut self, left: Left, is_out: bool) -> Next {
        let (talk, operator, heeds) = (&mut self.talk, &mut self.operator, &mut self.heeds);
        talk.mind.thinking.ends();
        talk.sounds.ears.is_patient = false;
        // They may have chosen another one in the settings meanwhile.
        talk.mind.tongue = talk.desk.tongue();
        match left {
            Left::Rests => Next::Rests,
            Left::Free(event) => {
                if matches!(event, Event::Stop) {
                    match is_out {
                        true => talk.mind.take_back(),
                        // With nothing in hand this does nothing.
                        false => operator.breaks_off(&mut talk.mind, THEY_PRESSED),
                    }
                }
                self.reacts(event).await
            }
            Left::Came(whole) => {
                talk.user.unanswered = None;
                match whole {
                    // Something else could begin, or it waits on the list itself: then they may still go on with it.
                    Whole::Overtaken => heeds.asks_the_list(),
                    Whole::Ended(news) => {
                        if !talk.user.talking {
                            // They have seen how it ended, and what they say next is something new.
                            heeds.came_of();
                        }
                        news.into_iter().for_each(|news| talk.desk.tell(news));
                    }
                }
                Next::Works
            }
            Left::TheyGoOn => {
                talk.mind.take_back();
                self.reacts(Event::Heard(Heard::Talking)).await
            }
            Left::Asks => self.asks(false),
            Left::Ends(end) => {
                match end {
                    End::Stops => self.stops(),
                    _ if is_out => talk.mind.take_back(),
                    _ => {}
                }
                match is_out && end == End::Counts {
                    // Nothing that they said counts, and the list knows that already.
                    true => Next::Works,
                    false => self.ends(end).await,
                }
            }
            // It only waited for the model itself, so they do not speak of that. Asked now, the model would do these words
            // before what stands on the list already.
            Left::Listens { said, .. } if talk.mind.waits() && heeds.on_the_list => {
                operator.breaks_off(&mut talk.mind, IT_WAITED);
                self.they_pause(said, false)
            }
            Left::Listens { said, asked } => {
                talk.user.interrupted = operator.listens(&mut talk.mind, asked);
                self.they_pause(said, true)
            }
            Left::Stops => {
                self.stops();
                Next::Stands
            }
            Left::TheirHands => {
                // What they had asked for stays on the list, also when nothing had come of it yet.
                heeds.came_of();
                operator.their_hands(&mut talk.mind);
                Next::Works
            }
        }
    }
}

/// What comes first. When both are there it is `one`.
async fn first<T>(one: impl Future<Output = T>, other: impl Future<Output = T>) -> T {
    match unless(one, other).await {
        Ok(came) | Err(came) => came,
    }
}
