//! Random lives of a list. However they talk, stop it and want things back,
//! whatever the Director makes of that and however the hands end: nothing has two
//! hands, nothing is done twice, nothing goes out before its time, nothing begins
//! that nobody wants, and nothing hangs.

mod hands;
mod they;
mod trial;

use dardo_lines::LineId;

use self::hands::Has;
use self::they::Question;
use self::trial::OnTrial;
use super::*;

const LIVES: u64 = 4000;
/// The first ones are short, so whoever breaks a rule reads a short story.
const LONGEST: u64 = 80;

/// It falls the same way each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % below
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())]
    }
}

/// A list, and what somebody who looks on knows of all that are around it.
struct Life {
    dice: Dice,
    list: List,
    now: Instant,
    talks: bool,
    /// The number of the last sentence, and of the last one before this round.
    said: u64,
    finished: u64,
    /// The ears change nothing any more up to this one.
    stands: u64,
    on_trial: Option<OnTrial>,
    asked: Option<Question>,
    /// The Director has answered to all of them up to this one.
    answered: u64,
    /// It was asked about these, and nobody has taken its answer away.
    has_answered: BTreeSet<u64>,
    /// They asked to wait, and said no more.
    is_held: bool,
    hands: [(Hand, Vec<Has>); 2],
    last_line: LineId,
    /// What each line was for. Those of `None` hold for other words, too: after them
    /// their hand asked something.
    ran_for: BTreeMap<LineId, Option<What>>,
    unwanted: BTreeSet<Id>,
    story: Vec<String>,
}

/// The error: which rule is broken, and how it came to that.
type Holds = Result<(), (&'static str, String)>;

impl Life {
    fn new(seed: u64) -> Life {
        let mut dice = Dice(seed);
        let helpers = Helpers {
            writer: dice.roll(2) == 0,
            scouts: dice.roll(2) == 0,
        };
        let second = match helpers.writer {
            true => Hand::Writer,
            false => Hand::Operator(1),
        };
        Life {
            dice,
            list: List::new(helpers),
            now: Instant::now(),
            talks: false,
            said: 0,
            finished: 0,
            stands: 0,
            on_trial: None,
            asked: None,
            answered: 0,
            has_answered: BTreeSet::new(),
            is_held: false,
            hands: [(FIRST, vec![]), (second, vec![])],
            last_line: 0,
            ran_for: BTreeMap::new(),
            unwanted: BTreeSet::new(),
            story: vec![format!("{helpers:?}")],
        }
    }

    fn live(mut self, steps: u64) -> Holds {
        for _ in 0..steps {
            self.now += Duration::from_millis(100);
            match self.dice.roll(100) {
                0..5 => self.make_a_sound(),
                5..23 => self.say(),
                23..35 => self.finish()?,
                35..58 => self.directs()?,
                58..86 => {
                    let at = self.dice.roll(2);
                    self.works(at)?;
                }
                86..88 => self.begins_a_line(),
                88..90 => {
                    // Mostly that is not on trial, or they are silent and it counts.
                    let id = self.any();
                    if self.talks || !self.is_on_trial(id) {
                        self.not_yet(id)?;
                    }
                }
                90..92 => self.stop(),
                92 => self.leave(),
                93..96 => self.take_back(),
                _ => self.others(),
            }
            self.looks()?;
            let untold = self.list.untold();
            self.holds(untold.is_empty() || !self.talks, "it is told while they talk")?;
        }
        self.comes_to_its_end()
    }

    /// They say only what they have to, and everybody does what there is to do.
    fn comes_to_its_end(mut self) -> Holds {
        for _ in 0..100 {
            if !self.list.has_open() && !self.list.entries().iter().any(|entry| entry.state.is_open()) {
                return Ok(());
            }
            let before = self.story.len();
            self.finish()?;
            self.director_answers()?;
            self.hands_do_all()?;
            self.looks()?;
            self.list.untold();
            if self.story.len() == before {
                self.waits_for_them()?;
            }
        }
        self.holds(false, "it never ends")
    }

    /// Nobody has anything to do, so it has to be their turn.
    fn waits_for_them(&mut self) -> Holds {
        let is_their_turn = self.is_held || self.list.entries().iter().any(has_asked);
        self.holds(is_their_turn, "it hangs")?;
        self.holds(!self.list.has_open(), "it says that something goes on")?;
        self.say();
        Ok(())
    }

    fn notes(&mut self, what: String) {
        self.story.push(what);
    }

    /// What happened last stands first, for whoever sees only the beginning.
    fn holds(&self, is_so: bool, rule: &'static str) -> Holds {
        if is_so {
            return Ok(());
        }
        let story: Vec<&str> = self.story.iter().rev().map(String::as_str).collect();
        let lines: Vec<String> = story.chunks(12).map(|some| some.join(" < ")).collect();
        Err((rule, lines.join("\n")))
    }

    /// What is true at any time.
    fn looks(&self) -> Holds {
        for entry in self.list.entries() {
            let is_let_out = entry.by == By::Voice && self.list.has_finished(entry.id);
            self.holds(!is_let_out || self.may_go_out(), "it may go out before its time")?;
            if let State::Taken(hand) = entry.state {
                let mut has = self.hands.iter().filter(|(it, _)| *it == hand).flat_map(|(_, has)| has);
                let is_there = has.any(|has| has.id == entry.id || entry.what == What::Send(has.id));
                self.holds(is_there, "nobody has it")?;
            }
            let is_whole = matches!(entry.what, What::Whole(_) | What::Text { .. });
            if matches!(entry.state, State::Done(_)) && !is_whole {
                let mut all = entry.ran.iter().filter_map(|line| self.ran_for[line].as_ref());
                self.holds(all.all(|what| *what == entry.what), "it was done in other words")?;
            }
            self.holds(!self.is_done_twice(entry), "one hand has these words already")?;
        }
        let on_trial = self.list.trial.as_ref().map(|trial| trial.id);
        let is_agreed = on_trial == self.on_trial.as_ref().map(|trial| trial.id);
        self.holds(is_agreed, "something else is on trial")
    }

    /// The Director has made an entry of what one hand does with all that they said.
    fn is_done_twice(&self, entry: &Entry) -> bool {
        let is_new = entry.by == By::Voice && entry.state.is_open() && entry.began.is_none();
        let is_a_part = is_new && !entry.from.is_empty() && !matches!(entry.what, What::Whole(_));
        let has_them = |whole: &Entry| entry.from.iter().all(|number| whole.from.contains(number));
        let is_wanted = |whole: &Entry| self.list.is_left(whole) || matches!(whole.state, State::Done(_));
        is_a_part && self.wholes().any(|whole| has_them(whole) && is_wanted(whole))
    }

    /// They have finished, all of it is answered or one hand has it, and they did not
    /// ask to wait.
    fn may_go_out(&self) -> bool {
        let has_it = |number: &u64| self.wholes().any(|whole| whole.from.contains(number));
        let mut heard = self.list.heard().iter().map(|sentence| sentence.number);
        let is_answered = heard.all(|number| number <= self.answered || has_it(&number));
        let is_asked = self.asked.as_ref().is_some_and(|question| !question.is_moot);
        !self.talks && is_answered && !is_asked && !self.is_held
    }

    fn any(&mut self) -> Id {
        let ids: Vec<Id> = self.list.entries().iter().map(|entry| entry.id).collect();
        match ids.is_empty() {
            true => 1,
            false => self.dice.one_of(&ids),
        }
    }

    /// Something else can begin because of that.
    fn nobody_wants(&mut self, events: &[Event]) {
        let is_new = |event: &&Event| matches!(event, Event::Added(_));
        let gone = events.iter().filter(|event| !is_new(event));
        self.unwanted.extend(gone.filter_map(speaks_of));
    }

    /// What one hand does as they said it.
    fn wholes(&self) -> impl Iterator<Item = &Entry> {
        let is_whole = |entry: &&Entry| entry.by == By::Voice && matches!(entry.what, What::Whole(_));
        self.list.entries().iter().filter(is_whole)
    }

    /// When all that they said goes to one hand, nobody wants the rest of the order.
    /// Then, and when they hear how it ended, nothing is on trial any more.
    fn settles(&mut self, events: &[Event]) {
        let added = events.iter().find(|event| matches!(event, Event::Added(_)));
        if let Some(whole) = added.and_then(speaks_of) {
            self.on_trial = None;
            let from = self.list.get(whole).map_or(vec![], |entry| entry.from.clone());
            if self.list.heard().iter().all(|it| from.contains(&it.number)) {
                let is_other = |entry: &&Entry| entry.id != whole && self.list.is_of_this_order(entry);
                let all = self.list.entries().iter().filter(is_other).map(|entry| entry.id);
                self.unwanted.extend(all);
            }
        }
        let has_ended = |trial: &mut OnTrial| {
            let entry = self.list.get(trial.id).map(|entry| &entry.state);
            !matches!(entry, Some(State::Taken(_)))
        };
        if events.contains(&Event::Finished) {
            self.on_trial.take_if(has_ended);
        }
    }

    /// They want something else of these, or no longer.
    fn are_other_ones(&mut self, events: &[Event]) {
        events.iter().filter_map(speaks_of).for_each(|id| self.comes_of(id));
        if let Some(trial) = &mut self.on_trial {
            trial.is_changed |= !events.is_empty();
        }
    }
}

fn speaks_of(event: &Event) -> Option<Id> {
    match event {
        Event::Added(id) | Event::Changed(id) | Event::Is(id) => Some(*id),
        _ => None,
    }
}

#[test]
fn whatever_happens_nothing_goes_out_too_early_and_nothing_hangs() {
    let mut broken = BTreeMap::new();
    for seed in 0..LIVES {
        if let Err((rule, story)) = Life::new(seed).live(3 + seed * LONGEST / LIVES) {
            broken.entry(rule).or_insert(format!("life {seed}\n{story}"));
        }
    }
    let rules: Vec<&str> = broken.keys().copied().collect();
    let stories: Vec<String> = broken.iter().map(|(rule, story)| format!("{rule}: {story}")).collect();
    assert!(rules.is_empty(), "{}\n{}", rules.join("; "), stories.join("\n"));
}
