//! The hand of the conversation. It does what stands in the list of what the user wants, one thing after another, with
//! the same model and the same tools as ever. What they say meanwhile changes the list and stops nothing here.

mod beside;
mod ending;
#[cfg(test)]
pub mod stage;
mod told;

use std::cell::Cell;
use std::convert::Infallible;
use std::future::pending;
use std::pin::pin;
use std::rc::Rc;
use std::time::Duration;

use dardo_kernel::job::unless;
use dardo_list::{Ended, Given, Hand, Hold, Id, What, Work};
use dardo_undo::{Became, TakesBack};
use tokio::sync::SetOnce;
use tokio::time::sleep;

use self::beside::{Dropped, waits_no_longer};
use self::ending::{Ending, of_answer, of_order};
use self::told::{ALL_OF_IT, NOT_WANTED, Told, WAITS, is_back};
use crate::desk::{Desk, News, Order, Ordered};
use crate::in_hand::{InHand, words};
use crate::mind::{Answer, Carried, Mind};
use crate::request::needs_screen;
use crate::user::Request;

/// How often it looks whether whoever acts has let go.
const A_MOMENT: Duration = Duration::from_millis(100);

/// Works from the list for as long as somebody waits for it. It never breaks off by itself.
pub struct Operator {
    in_hand: Rc<InHand>,
    back: Rc<dyn TakesBack>,
    desk: Rc<dyn Desk>,
    told: Told,
    /// See [`Operator::has_begun`]. The mind says it here while it is at work.
    begun: Rc<Cell<bool>>,
    /// All their words were a question that may still be taken back.
    on_trial: Option<Trial>,
    /// They have taken the mouse, and nobody has seen that they have finished since.
    is_theirs: bool,
    /// All their words were an order that the gate held back before anything of it ran.
    untouched: Option<Id>,
    /// Something waited for a yes of theirs when the work was dropped.
    was_asked: Cell<bool>,
}

/// How it was before that question. When they only go on, it is so again.
struct Trial {
    told: Told,
    /// The model had asked them something.
    asks: bool,
}

/// What became of all their words as one question.
pub enum Whole {
    /// It is done. The answer is for the user, as that of [`Mind::carry_out`].
    Ended(Option<News>),
    /// Something of the list could begin before they had finished, or they changed this one in the middle of it, or
    /// somebody else had to act while a line of it only waited. The question is dropped, and [`Operator::works`] goes on
    /// with what there is to do now.
    Overtaken,
}

impl Operator {
    pub fn new(hand: Hand, work: Rc<dyn Work>, back: Rc<dyn TakesBack>, desk: Rc<dyn Desk>) -> Operator {
        Operator {
            in_hand: Rc::new(InHand::new(hand, work, desk.clone())),
            back,
            desk,
            told: Told::default(),
            begun: Rc::default(),
            on_trial: None,
            is_theirs: false,
            untouched: None,
            was_asked: Cell::default(),
        }
    }

    /// Dropping it stops the line under way. If it had anything in hand, one of the calls below has to follow that says
    /// why. With nothing in hand they do nothing.
    pub async fn works(&mut self, mind: &mut Mind) -> Infallible {
        self.works_with(mind);
        loop {
            if self.in_hand.is_empty() {
                // Meanwhile the model gets ready and sees the screen, so the next question needs no picture.
                let Err(given) = unless(self.in_hand.next(), mind.rest(true)).await;
                self.in_hand.keeps(given);
            }
            // Not before that: as long as there is nothing else to do, they may still only go on.
            self.settles(mind);
            let knew = self.told.clone();
            mind.history.suppose();
            match self.does_the_next(mind).await {
                Ok(()) => mind.history.settle(),
                // The model has not even answered. Told nothing of it, it could still do what it was asked.
                Err(Dropped { why: NOT_WANTED, .. }) if mind.wrote_nothing() => {
                    self.told = knew;
                    mind.take_back();
                    self.drops(mind, NOT_WANTED, vec![]);
                }
                Err(Dropped { why, next }) => self.drops(mind, why, next),
            }
        }
    }

    /// All their words are one question, which goes out before anybody knows whether they have finished. Nothing of it runs
    /// or shows before it is `given`: then they have, and it stands in the list as that. Until then dropping it is as if
    /// the model had not been asked, after [`Mind::take_back`]. After that it is so with [`Operator::takes_back`], as long
    /// as nothing `has_begun`, also when it has ended by then.
    pub async fn whole(
        &mut self,
        mind: &mut Mind,
        order: Option<Order>,
        request: Option<&Request>,
        look: bool,
        given: &SetOnce<Given>,
    ) -> Whole {
        self.works_with(mind);
        // Whoever asks this has supposed these words in place of those before them, which count by that.
        self.on_trial = Some(Trial {
            told: self.told.clone(),
            asks: mind.history.asks,
        });
        let sure = SetOnce::new();
        let came = {
            let mut work = pin!(async {
                let carried = mind.carries_out(order, request, look, &sure).await;
                sure.wait().await;
                carried
            });
            let goes_on = async {
                // It does not end before it is `sure`.
                work.as_mut().await;
                pending::<Infallible>().await
            };
            // When both are there at once, it is given.
            let begins = unless(given.wait(), self.in_hand.next());
            let Err(begins) = {
                let _counts = Counts(&self.in_hand, given);
                unless(begins, goes_on).await
            };
            match begins {
                Ok(next) => Err(next),
                Err(given) => {
                    self.is_theirs = false;
                    self.turns_to(given);
                    // They are in the history already.
                    self.told.hears(&given.said);
                    self.told.did(given.id, &words(&given.what));
                    self.in_hand.takes(vec![given.clone()]);
                    let _ = sure.set(());
                    Ok(self.beside(work).await)
                }
            }
        };
        let whole = match came {
            Err(next) => {
                self.in_hand.keeps(next);
                mind.take_back();
                self.on_trial = None;
                Whole::Overtaken
            }
            Ok(Err(Dropped { why, next })) => {
                self.drops(mind, why, next);
                Whole::Overtaken
            }
            Ok(Ok(carried)) => {
                let tells = self.in_hand.has_finished();
                let news = self.is_carried_out(mind, carried, tells);
                // Whoever runs this shows them that.
                self.begun.set(self.begun.get() || news.is_some());
                match self.untouched {
                    Some(_) => Whole::Overtaken,
                    None => Whole::Ended(news),
                }
            }
        };
        if self.begun.get() {
            self.settles(mind);
        }
        whole
    }

    /// Everything was stopped, for this reason. The reply is closed, and what it still had goes back to the list.
    pub fn breaks_off(&mut self, mind: &mut Mind, why: &str) {
        if !self.in_hand.is_empty() {
            self.in_hand.lets_go_of_what_waits();
            self.drops(mind, why, vec![]);
        }
    }

    /// They said something that is for the model, which had asked them something, given them time or left them what only
    /// they can do. The reply is closed. What it was at ends as asked about, and what was behind that goes back to the
    /// list. `asked`: a line waited for their yes or no at that moment. The answer is what the model has to hear with
    /// their words: see [`Request::interrupted`].
    pub fn listens(&mut self, mind: &mut Mind, asked: bool) -> Option<&'static str> {
        self.settles(mind);
        if self.in_hand.is_empty() {
            return None;
        }
        waits_no_longer(mind);
        let note = mind.break_off_to_listen(asked, &*self.desk);
        self.in_hand.asks();
        note
    }

    /// [`Operator::whole`] was dropped, or it has ended by itself. Nothing had come of it, and they only go on: it is as if
    /// the model had not been asked. The list hears nothing of that. Once something of it `has_begun`, [`Operator::works`]
    /// has something else to do, or the hand `listens` or was stopped, it counts and this does nothing.
    pub fn takes_back(&mut self, mind: &mut Mind) {
        let Some(Trial { told, asks }) = self.on_trial.take_if(|_| !self.begun.get()) else {
            return;
        };
        waits_no_longer(mind);
        mind.take_back();
        // They are of its answer, when it had one already.
        (mind.done, mind.history.asks) = (None, asks);
        (self.told, self.untouched) = (told, None);
        self.in_hand.forgets();
    }

    /// Whether anything came of the question under way: a line that began, or a word that they saw. It can be read while
    /// the model is at work. A line that was only tried, and waits until they have finished, is nothing yet.
    pub fn has_begun(&self) -> Rc<Cell<bool>> {
        self.begun.clone()
    }

    /// The user has taken the mouse while they talk. What was under way goes back to the list, and nothing begins in front
    /// of them until they have finished.
    pub fn their_hands(&mut self, mind: &mut Mind) {
        self.is_theirs = true;
        self.breaks_off(mind, WAITS);
    }

    /// The model has heard so much of what they said in this order already.
    pub fn has_told(&mut self, said: &str) {
        self.told.knows(said);
    }

    /// All that the mind does from now on is for this hand.
    fn works_with(&self, mind: &mut Mind) {
        mind.tools.works_from(Some(self.in_hand.clone()));
        mind.begun = self.begun.clone();
    }

    /// What was on trial counts, and the model goes on from there.
    fn settles(&mut self, mind: &mut Mind) {
        self.on_trial = None;
        mind.history.settle();
    }

    /// What comes first of all that it was given.
    async fn does_the_next(&mut self, mind: &mut Mind) -> Result<(), Dropped> {
        self.puts_off();
        let given = self.in_hand.begins();
        let Some(first) = given.first() else {
            return Ok(());
        };
        mind.tools.serves_the_user(true);
        if !first.undoes.is_empty() {
            self.puts_back(mind, first).await;
            return Ok(());
        }
        mind.turns_to_this();
        self.turns_to(first);
        if let What::Whole(words) = &first.what {
            return self.does_whole(mind, first, words).await;
        }
        for part in &given {
            if !self.does_by_itself(mind, part).await? {
                return self.asks(mind, &part.said).await;
            }
        }
        Ok(())
    }

    /// Nothing begins in front of them while they talk that they have not named, and nothing at all while their hand is
    /// on the mouse. What goes back does, whatever they do.
    fn puts_off(&mut self) {
        let have_finished = Cell::new(false);
        self.in_hand.puts_off(&Ended::Waits(Hold::Front), |given| {
            let may_go_out = self.in_hand.may_go_out(given.id);
            have_finished.set(may_go_out || have_finished.get());
            !may_go_out && given.undoes.is_empty() && (self.is_theirs || !given.is_named)
        });
        self.is_theirs &= !have_finished.get();
    }

    fn turns_to(&mut self, given: &Given) {
        let in_hand = &self.in_hand;
        self.told.turns_to(in_hand.order(given.id), |id| in_hand.order(id) > 0);
    }

    /// Whoever acts stops for it, and it waits until they have.
    async fn puts_back(&self, mind: &mut Mind, given: &Given) {
        let taken = {
            let _turn = loop {
                mind.tools.make_room().await;
                match mind.tools.take_turn() {
                    Ok(turn) => break turn,
                    Err(_) => sleep(A_MOMENT).await,
                }
            };
            self.back.take_back(&given.undoes).await
        };
        let is_all = taken.iter().all(|thing| thing.became == Became::Back);
        // It may stand for something else by now, which comes after this.
        let part = self.told.words_of(given.id).map(str::to_owned);
        let part = part.unwrap_or_else(|| words(&given.what));
        mind.history.note(is_back(&part, is_all));
        self.in_hand.ends(given.id, Ended::Undone(taken));
    }

    /// `words`: all that they said, or all that they said about one thing. Without a list they would be the same
    /// question, unless the model has heard some of them already: then a part of it may be done.
    async fn does_whole(&mut self, mind: &mut Mind, given: &Given, words: &str) -> Result<(), Dropped> {
        let new = match self.untouched.take() == Some(given.id) {
            true => self.told.hears(&given.said),
            false => match self.told.hears_whole(given.id, words, &given.said) {
                Some(new) => {
                    self.tells(mind, &new);
                    let have_finished = self.in_hand.has_finished();
                    // Else it would do the others with it, and those have a question of their own.
                    let is_all = have_finished && self.in_hand.is_alone();
                    mind.history.note(match is_all {
                        true => ALL_OF_IT.to_owned(),
                        false => self.told.note(&self.in_hand.left(), have_finished),
                    });
                    return self.is_asked(mind, words, None).await;
                }
                None => words.to_owned(),
            },
        };
        let order = self.desk.order(words);
        self.tells(mind, &new);
        mind.tells_what_is_left(words);
        let look = order.is_some() || needs_screen(words);
        let request = Request {
            words: words.to_owned(),
            goes_on: false,
            interrupted: None,
        };
        let sure = SetOnce::new_with(Some(()));
        let work = mind.carries_out(order, Some(&request), look, &sure);
        let carried = self.beside(work).await?;
        self.is_carried_out(mind, carried, false);
        Ok(())
    }

    /// What needs no model. False: this does.
    async fn does_by_itself(&mut self, mind: &mut Mind, given: &Given) -> Result<bool, Dropped> {
        let What::Do(step) = &given.what else {
            return Ok(false);
        };
        let order = match self.desk.order(step) {
            Some(order) => Some(order),
            None => self.beside(mind.named(step)).await?,
        };
        let Some(order) = order else {
            return Ok(false);
        };
        self.told.did(given.id, step);
        let new = self.told.hears(&given.said);
        self.tells(mind, &new);
        let came = self.beside(mind.runs(order)).await?;
        let Some(how) = of_order(&came, false) else {
            return Ok(false);
        };
        self.in_hand.ends(given.id, how);
        Ok(true)
    }

    /// All parts that are left are one question.
    async fn asks(&mut self, mind: &mut Mind, said: &str) -> Result<(), Dropped> {
        let new = self.told.hears(said);
        self.tells(mind, &new);
        let parts = self.in_hand.left();
        mind.history.note(self.told.note(&parts, self.in_hand.has_finished()));
        let first = match parts.first() {
            Some((_, words)) => self.beside(mind.tools.first_step(words)).await?,
            None => None,
        };
        let asked: Vec<String> = parts.into_iter().map(|(_, words)| words).collect();
        self.is_asked(mind, &asked.join(" "), first).await
    }

    /// The model does what it has just been told to do.
    async fn is_asked(&mut self, mind: &mut Mind, asked: &str, first: Option<String>) -> Result<(), Dropped> {
        let sure = SetOnce::new_with(Some(()));
        let answer = self.beside(mind.does(asked, first, &sure)).await?;
        self.is_answered(mind, answer, false);
        Ok(())
    }

    /// The model hears these words of theirs.
    fn tells(&self, mind: &mut Mind, new: &str) {
        if !self.in_hand.has_finished() {
            mind.history.is_not_all();
        }
        if !new.is_empty() {
            mind.tongue.hears(new);
            mind.history.hears(new, mind.tongue);
            mind.tools.hears(new);
        }
    }

    /// What it was for is over. `tells`: whoever runs this tells them the answer, so the list has no words for them.
    fn is_carried_out(&mut self, mind: &Mind, carried: Carried, tells: bool) -> Option<News> {
        self.untouched = None;
        let came = match carried {
            Carried::Answered(answer) => return self.is_answered(mind, answer, tells),
            Carried::Ordered(came) => came,
        };
        if let Ordered::AfterTheEnd(_) = came {
            self.untouched = self.in_hand.now();
        }
        let first = of_order(&came, tells).unwrap_or(Ended::GivesBack);
        self.in_hand.is_over(first, Ended::GivesBack);
        came.told().filter(|_| tells).map(|told| News::Says(told.into()))
    }

    /// The same, when the model did it. What it told them itself they have seen, unless they talked at that moment.
    fn is_answered(&self, mind: &Mind, answer: Answer, tells: bool) -> Option<News> {
        let problem = mind.problem(&answer);
        match of_answer(answer, mind.is_seen, problem.as_ref().filter(|_| !tells)) {
            Ending::Done(words) => self.in_hand.is_done(words),
            Ending::Not { first, others } => self.in_hand.is_over(first, others),
        }
        problem.filter(|_| tells).map(News::Failed)
    }
}

/// All their words can count at the very moment when the work is dropped, before it had another turn: they stopped it
/// just then. The list thinks that the hand has them, so it has, and what follows is as at any other moment.
struct Counts<'a>(&'a InHand, &'a SetOnce<Given>);

impl Drop for Counts<'_> {
    fn drop(&mut self) {
        if let Some(given) = self.1.get() {
            self.0.takes(vec![given.clone()]);
        }
    }
}

#[cfg(test)]
mod tests;
