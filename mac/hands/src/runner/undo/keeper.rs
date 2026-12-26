//! What is kept of the lines, for as long as somebody may want them back: how things
//! were before each of them, what may still come up for it, and which did something
//! that nobody can put back. It is in memory only.

use std::path::Path;
use std::time::{Duration, Instant};
use std::{mem, slice};

use dardo_protocol::{Mode, NotDone};
use dardo_system::{App, Desk, Process};
use dardo_undo::{Became, Computer, Kept, Look, Stays, Taken, Thing};

use super::opened::Had;
use super::text::Words;
use super::{OnMac, One, Same, State};
use crate::address::is_page;
use crate::brake::Ticket;
use crate::echo::letters;
use crate::open_now::Open;
use crate::order::{Done, Order, Refusal, Scope};
use crate::places::{Place, SETTINGS, is_same};
use crate::runner::early::unknown;
use crate::runner::{Keeping, Runner};
use crate::tabs::AppWindow;
use crate::workspace::Opening;

/// For so long after its end a line can go back, and so many of them.
const KEPT_FOR: Duration = Duration::from_secs(600);
const MOST: usize = 200;

/// What opens for a line may take that long to come up, and what it did to show.
const COMES_WITHIN: Duration = Duration::from_secs(5);

/// Seldom: each look asks an app some fifty questions.
const LOOK: Duration = Duration::from_millis(100);

const FINDER: &str = "com.apple.finder";

#[derive(Default)]
pub struct Keeper {
    kept: Kept<String, One, State>,
    /// Those that have ended, the last one at the end.
    lines: Vec<Line>,
    under_way: Option<UnderWay>,
    /// What may still come up, that of the first line first.
    coming: Vec<Coming>,
    /// What has, and for which line.
    came_up: Vec<(String, One)>,
}

/// A line that has ended.
struct Line {
    name: String,
    ended: Instant,
    /// How often the user had pressed something by then.
    presses: u32,
    /// The same, and how many lines had run that are not kept: see `touches` of `OnMac`.
    touches: u32,
    /// Why nobody can put back what it did, until somebody was told.
    stuck: Option<Stays>,
    draft: Option<Draft>,
}

/// What a field held before a line that pressed Return there.
struct Draft {
    field: One,
    held: Words,
}

/// The line that runs now.
struct UnderWay {
    name: String,
    mode: Mode,
    /// What may not go back is not done.
    all: bool,
    is_refused: bool,
    /// What is kept for it already.
    has: Vec<One>,
    touches: u32,
    stuck: Option<Stays>,
    draft: Option<Draft>,
    /// Those that run, once the line has looked for them.
    browsers: Vec<Process>,
}

/// Something may come up for a line: with it, or a moment later.
struct Coming {
    line: String,
    opener: Opener,
    had: Had,
    /// When the order went out.
    since: Instant,
    /// Of when the line began.
    touches: u32,
    until: Until,
}

/// The app that something opens in.
enum Opener {
    Is(Process),
    /// The Mac has not said it yet. It is one of these `apps`, or one that is not among
    /// all that `ran`.
    OneOf {
        apps: Vec<Process>,
        ran: Vec<Process>,
    },
}

/// How long something may come up after its line.
#[derive(Default)]
struct Until {
    /// Not at all: its app has a window, and opens no other one for that.
    has_a_window: bool,
    /// Until this page is another one: so was the link in it.
    page: Option<(One, Look<State>)>,
}

impl Keeper {
    /// Another line begins, and what it may change is kept. The error: some of that may
    /// not go back.
    fn begins(
        &mut self,
        keeping: &Keeping,
        order: &Order,
        scope: &Scope,
        sends: bool,
        mac: &mut OnMac<'_>,
    ) -> Result<(), Refusal> {
        let touches = mac.touches();
        // What came late is that of the lines before.
        self.looks_again(mac);
        self.forgets(Instant::now());
        self.kept.begins(keeping.line.clone(), mac);
        let Some(before) = mac.before(order, scope, sends) else {
            return Ok(());
        };
        let moves_the_caret = || before.things.iter().any(|one| matches!(one, One::Keys(_)));
        if keeping.all && (before.is_more || moves_the_caret() && mac.runner.they_may_be_writing()) {
            return Err(unknown());
        }
        let is_text = |one: &&One| before.can_send && matches!(one, One::Text { .. });
        let field = before.things.iter().find(is_text).cloned();
        let page = before
            .things
            .iter()
            .find(|one| matches!(one, One::Page { .. }))
            .cloned();
        self.under_way = Some(UnderWay {
            name: keeping.line.clone(),
            mode: scope.mode,
            all: keeping.all,
            is_refused: false,
            has: vec![],
            touches,
            stuck: match before.can_send {
                true => Some(Stays::WentOut),
                false => before.is_more.then_some(Stays::Unseen),
            },
            draft: field.and_then(|field| {
                Some(Draft {
                    held: written_in(&field, mac)?,
                    field,
                })
            }),
            browsers: vec![],
        });
        for one in before.things {
            self.changes(one, mac)?;
        }
        if let Some(app) = before.comes_up_in {
            let page = page.map(|page| (page.clone(), mac.look(&page)));
            let until = Until {
                page,
                ..Until::default()
            };
            self.awaits(Opener::Is(app), until, mac);
        }
        Ok(())
    }

    /// The line under way is about to change this one. The error: nobody can say how it
    /// is, and the line may not go on.
    fn changes(&mut self, one: One, mac: &mut OnMac<'_>) -> Result<(), Refusal> {
        let Some(line) = &mut self.under_way else {
            return Ok(());
        };
        if !line.is_refused && !line.has.contains(&one) {
            line.has.push(one.clone());
            line.is_refused = !self.kept.changes(one, mac) && line.all;
        }
        line.may_go_on()
    }

    /// Something is about to open for the line under way.
    fn awaits(&mut self, opener: Opener, until: Until, mac: &mut OnMac<'_>) {
        let Some(line) = &self.under_way else { return };
        let had = match &opener {
            Opener::Is(app) => mac.had(slice::from_ref(app)),
            Opener::OneOf { apps, .. } => mac.had(apps),
        };
        self.coming.push(Coming {
            line: line.name.clone(),
            opener,
            had,
            since: Instant::now(),
            touches: line.touches,
            until,
        });
    }

    /// The line under way is over, whatever came of it. `did`: some of it may be done.
    fn ends(&mut self, name: &str, did: bool, mac: &mut OnMac<'_>) {
        let (presses, touches) = (mac.runner.desk.touches(), mac.touches());
        let under_way = self.under_way.take().filter(|_| did);
        // The line can have waited for it until now.
        self.coming.retain(|coming| match coming.line == name {
            true => did,
            false => coming.may_come(),
        });
        self.looks_for_what_comes(mac);
        self.kept.ends(mac);
        let (stuck, draft) = under_way.map_or((None, None), |line| (line.stuck, line.draft));
        let mut line = Line {
            name: name.into(),
            ended: Instant::now(),
            presses,
            touches,
            stuck,
            draft,
        };
        line.looks_at_its_field(mac);
        self.lines.push(line);
        self.forgets(Instant::now());
    }

    /// That line is not done after all. `has_run`: what it has changed until then goes
    /// back.
    fn gives_up(&mut self, name: &str, has_run: bool, mac: &mut OnMac<'_>) {
        self.ends(name, false, mac);
        let line = [name.to_owned()];
        if has_run {
            self.takes_back(&line, mac);
        }
        // After a stop somebody can ask for the rest.
        if mac.ticket.holds() {
            self.lines.pop();
            self.lets_go_of(&line);
        }
    }

    /// What these did goes back. Of what nobody can put back it is told once.
    pub(in crate::runner) fn takes_back(&mut self, names: &[String], mac: &mut OnMac<'_>) -> Vec<Taken<String>> {
        self.forgets(Instant::now());
        self.looks_at_the_last_field(mac);
        let asked = self.lines.iter_mut().filter(|line| names.contains(&line.name));
        let asked: Vec<(String, Option<Stays>)> = asked
            .map(|line| {
                // From now on it says nothing of this line what is written there.
                line.draft = None;
                (line.name.clone(), line.stuck.take())
            })
            .collect();
        let those = |are_it: fn(Option<Stays>) -> bool| -> Vec<String> {
            let lines = asked.iter().filter(|(_, stuck)| are_it(*stuck));
            lines.map(|(name, _)| name.clone()).collect()
        };
        let went_out = those(|stuck| stuck == Some(Stays::WentOut));
        let unseen = those(|stuck| stuck == Some(Stays::Unseen));
        let rest = those(|stuck| stuck != Some(Stays::WentOut));
        self.lets_go_of(&went_out);
        self.waits_for(&rest, mac);
        mac.only_looks = false;
        let mut taken = self.kept.take_back(&rest, mac);
        let stuck = [(Stays::WentOut, went_out), (Stays::Unseen, unseen)].into_iter();
        let stuck = stuck.filter(|(_, lines)| !lines.is_empty());
        taken.extend(stuck.map(|(why, lines)| Taken {
            lines,
            what: Thing::Other,
            became: Became::Stuck(why),
        }));
        taken
    }

    /// Else a tab comes up a second after "no, not that", and stays.
    fn waits_for(&mut self, lines: &[String], mac: &mut OnMac<'_>) {
        let is_awaited = |keeper: &Keeper| keeper.coming.iter().any(|coming| lines.contains(&coming.line));
        self.coming.retain(Coming::may_come);
        while is_awaited(self) {
            self.looks_for_what_comes(mac);
            if is_awaited(self) && !mac.ticket.rest(LOOK) {
                return;
            }
            self.coming.retain(Coming::may_come);
        }
    }

    /// Whether something may still be on its way.
    pub(in crate::runner) fn settles(&mut self, mac: &mut OnMac<'_>) -> bool {
        self.forgets(Instant::now());
        let last = self.lines.last();
        let is_soon = last.is_some_and(|last| last.ended.elapsed() < COMES_WITHIN);
        if is_soon {
            self.looks_again(mac);
            self.kept.settles(mac);
        }
        is_soon
    }

    /// What the last lines did can have been on its way until now.
    fn looks_again(&mut self, mac: &mut OnMac<'_>) {
        self.coming.retain(Coming::may_come);
        self.looks_for_what_comes(mac);
        self.looks_at_the_last_field(mac);
    }

    fn looks_at_the_last_field(&mut self, mac: &mut OnMac<'_>) {
        let last = self.lines.last_mut().filter(|last| last.touches == mac.touches());
        if let Some(last) = last {
            last.looks_at_its_field(mac);
        }
    }

    fn looks_for_what_comes(&mut self, mac: &mut OnMac<'_>) {
        let touches = mac.touches();
        for coming in mem::take(&mut self.coming) {
            // It can be the user who opens something now.
            if coming.touches != touches {
                continue;
            }
            let known: Vec<One> = self.came_up.iter().map(|(_, one)| one.clone()).collect();
            if let Some(one) = coming.look(&known, mac) {
                self.kept.came_up(&coming.line, one.clone(), mac);
                self.came_up.push((coming.line, one));
            } else if !coming.until.is_over(mac) {
                self.coming.push(coming);
            }
        }
    }

    /// The old ones, and the first ones when there are too many.
    pub(in crate::runner) fn forgets(&mut self, now: Instant) {
        let old = self.lines.iter().take_while(|line| line.is_old(now)).count();
        let gone = old.max(self.lines.len().saturating_sub(MOST));
        let gone: Vec<String> = self.lines.drain(..gone).map(|line| line.name).collect();
        self.lets_go_of(&gone);
    }

    fn lets_go_of(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        self.kept.forget(lines);
        self.came_up.retain(|(line, _)| !lines.contains(line));
        self.coming.retain(|coming| !lines.contains(&coming.line));
    }

    /// How often the user had pressed something when the last of these ended. `None`: they
    /// are lines that nobody knows.
    pub(in crate::runner) fn presses_by(&self, names: &[String], now: Instant) -> Option<u32> {
        let mut known = self.lines.iter().filter(|line| !line.is_old(now));
        let last = known.rfind(|line| names.contains(&line.name))?;
        Some(last.presses)
    }

    fn is_refused(&self) -> bool {
        self.under_way.as_ref().is_some_and(|line| line.is_refused)
    }

    /// The line under way may not go on, and nothing of it stays.
    pub(in crate::runner) fn refuses(&mut self) {
        if let Some(line) = &mut self.under_way {
            line.is_refused = true;
        }
    }
}

impl Line {
    fn is_old(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.ended) > KEPT_FOR
    }

    /// Whether what is written there has gone out with its Return, as far as anybody can
    /// say by now. If not, that only made a new line.
    fn looks_at_its_field(&mut self, mac: &mut OnMac<'_>) {
        if let Some(Draft { field, held }) = &self.draft {
            let is_there = written_in(field, mac).is_some_and(|now| holds_more(&now.0, &held.0));
            self.stuck = (!is_there).then_some(Stays::WentOut);
        }
    }
}

impl UnderWay {
    fn may_go_on(&self) -> Result<(), Refusal> {
        match self.is_refused {
            true => Err(unknown()),
            false => Ok(()),
        }
    }
}

impl Coming {
    fn may_come(&self) -> bool {
        self.since.elapsed() < COMES_WITHIN
    }

    /// `known`: what came up for other lines.
    fn look(&self, known: &[One], mac: &mut OnMac<'_>) -> Option<One> {
        let apps = match &self.opener {
            Opener::Is(app) => vec![*app],
            Opener::OneOf { apps, ran } => {
                let new = in_the_dock(&*mac.runner.desk).into_iter();
                let new = new.filter(|app| !ran.contains(app));
                apps.iter().copied().chain(new).collect()
            }
        };
        apps.into_iter().find_map(|app| mac.came_up_in(app, &self.had, known))
    }
}

impl Until {
    fn is_over(&self, mac: &mut OnMac<'_>) -> bool {
        let is_another = |(page, before): &(One, Look<State>)| match (before, mac.look(page)) {
            (Look::Is(before), Look::Is(now)) => *before != now,
            _ => false,
        };
        self.has_a_window || self.page.as_ref().is_some_and(is_another)
    }
}

/// How the runner asks for it.
impl Runner {
    /// While the keeper is at work it is not in the runner: what puts something back is no
    /// line, and nothing of that is kept.
    pub(in crate::runner) fn with_keeper<T>(
        &mut self,
        mode: Mode,
        ticket: &Ticket,
        work: impl FnOnce(&mut Keeper, &mut OnMac<'_>) -> T,
    ) -> T {
        let mut keeper = self.keeper.take().unwrap_or_default();
        let mut mac = OnMac {
            runner: self,
            ticket,
            mode,
            only_looks: true,
        };
        let done = work(&mut keeper, &mut mac);
        self.keeper = Some(keeper);
        done
    }

    /// Does the order, and what it changes can go back.
    pub(in crate::runner) fn run_kept(
        &mut self,
        keeping: Keeping,
        order: &Order,
        scope: &Scope,
        sends: bool,
        ticket: &Ticket,
    ) -> Result<Done, Refusal> {
        let goes_on = self.app;
        let begun = self.with_keeper(scope.mode, ticket, |keeper, mac| {
            keeper.begins(&keeping, order, scope, sends, mac)
        });
        let has_run = begun.is_ok();
        self.is_early = keeping.all;
        let done = begun.and_then(|()| self.does(order, scope, sends, ticket));
        self.is_early = false;
        // It would need a click.
        let has_failed = |refused: &Refusal| refused.error == NotDone::AxFocusFailed.as_str();
        // Whoever was told so may have gone on by another way.
        let is_refused = !has_run
            || self.keeper.as_ref().is_some_and(Keeper::is_refused)
            || keeping.all && done.as_ref().is_err_and(has_failed);
        let did = done.as_ref().map_or_else(|refused| refused.at.is_some(), |_| true);
        self.with_keeper(scope.mode, ticket, |keeper, mac| match is_refused {
            true => keeper.gives_up(&keeping.line, has_run, mac),
            false => keeper.ends(&keeping.line, did, mac),
        });
        if !is_refused {
            return done;
        }
        self.app = goes_on;
        self.let_go();
        Err(unknown().unless_stopped(ticket))
    }

    /// The line that runs now, if it is kept.
    fn kept_line(&self) -> Option<&UnderWay> {
        self.keeper.as_ref()?.under_way.as_ref()
    }

    /// The line is about to change this. The error: it may not. Nothing happens here when
    /// the line is not kept, and so it is with all that follow.
    pub(in crate::runner) fn keep(&mut self, one: One, ticket: &Ticket) -> Result<(), Refusal> {
        match self.kept_line().map(|line| line.mode) {
            Some(mode) => self.with_keeper(mode, ticket, |keeper, mac| keeper.changes(one, mac)),
            None => Ok(()),
        }
    }

    /// The page that this window shows makes room for another one.
    pub(in crate::runner) fn keep_page(
        &mut self,
        app: &App,
        window: &AppWindow,
        ticket: &Ticket,
    ) -> Result<(), Refusal> {
        let app = self.kept_line().and_then(|_| self.desk.process(app.pid));
        let page = app.map(|app| One::Page {
            app,
            window: Same(window.window.clone()),
            tab: window.tab_on().map(|tab| Same(tab.button.clone())),
        });
        page.map_or(Ok(()), |page| self.keep(page, ticket))
    }

    /// These browsers run, and a link is for one of them. To find its page in there, a
    /// tab can be pressed.
    pub(in crate::runner) fn keep_browsers(&mut self, open: &[Open], ticket: &Ticket) -> Result<(), Refusal> {
        let Some(line) = self.keeper.as_mut().and_then(|keeper| keeper.under_way.as_mut()) else {
            return Ok(());
        };
        let browsers = open.iter().filter_map(|open| self.desk.process(open.app.pid));
        line.browsers = browsers.collect();
        let mut browsers = line.browsers.clone().into_iter();
        browsers.try_for_each(|app| self.keep(One::Shown(app), ticket))
    }

    /// This is about to open: what the apps show that may do it, and what there is by now.
    pub(in crate::runner) fn keep_before(&mut self, opening: &Opening, ticket: &Ticket) -> Result<(), Refusal> {
        let Some(line) = self.kept_line() else {
            return Ok(());
        };
        line.may_go_on()?;
        let mode = line.mode;
        let apps = self.may_open(opening, &line.browsers);
        for app in &apps {
            self.keep(One::Shown(*app), ticket)?;
        }
        let ran = in_the_dock(&*self.desk);
        let until = Until {
            has_a_window: self.has_its_window(opening),
            ..Until::default()
        };
        self.with_keeper(mode, ticket, |keeper, mac| {
            keeper.awaits(Opener::OneOf { apps, ran }, until, mac);
        });
        Ok(())
    }

    /// The Mac has said which app opens it.
    pub(in crate::runner) fn opens_in(&mut self, app: Option<Process>) {
        let (Some(app), Some(keeper)) = (app, &mut self.keeper) else {
            return;
        };
        let Some(line) = &keeper.under_way else { return };
        let its = keeper.coming.iter_mut().filter(|coming| coming.line == line.name);
        its.for_each(|coming| coming.opener = Opener::Is(app));
    }

    /// Those that run and may be the one that opens it. `browsers`: if they are known.
    fn may_open(&self, opening: &Opening, browsers: &[Process]) -> Vec<Process> {
        let is_browser = |app: &App| app.path.as_ref().is_some_and(|path| self.workspace.is_browser(path));
        let process = |app: App| self.desk.process(app.pid);
        match opening {
            Opening::Place(Place::App(path)) => self.running_from(path).into_iter().collect(),
            Opening::Place(Place::Folder(_)) => self.desk.app(FINDER).and_then(process).into_iter().collect(),
            Opening::Link { url, .. } if is_page(url) && !browsers.is_empty() => browsers.into(),
            // Who may use a single app asks no other.
            Opening::Link { url, with: Some(path) } if is_page(url) => self.running_from(path).into_iter().collect(),
            Opening::Link { url, with: None } if is_page(url) => {
                let apps = self.desk.apps().into_iter().filter(is_browser);
                apps.filter_map(process).collect()
            }
            _ => vec![],
        }
    }

    /// The app of that is open already, with a window, and that one comes up.
    fn has_its_window(&self, opening: &Opening) -> bool {
        let path: &Path = match opening {
            Opening::Place(Place::App(path)) => path,
            Opening::Place(Place::Page(_)) => Path::new(SETTINGS),
            _ => return false,
        };
        let app = self.running_from(path);
        let windows = self.desk.windows();
        app.is_some_and(|app| {
            let mut its_own = windows.iter().filter(|window| window.pid == app.pid);
            its_own.any(|window| window.is_ordinary())
        })
    }

    fn running_from(&self, path: &Path) -> Option<Process> {
        let mut apps = self.desk.apps().into_iter();
        let app = apps.find(|app| app.path.as_ref().is_some_and(|its| is_same(its, path)))?;
        self.desk.process(app.pid)
    }
}

fn in_the_dock(desk: &dyn Desk) -> Vec<Process> {
    let apps = desk.apps().into_iter().filter(|app| app.in_dock);
    apps.filter_map(|app| desk.process(app.pid)).collect()
}

fn written_in(field: &One, mac: &mut OnMac<'_>) -> Option<Words> {
    match mac.look(field) {
        Look::Is(State::Written(words)) => Some(words),
        _ => None,
    }
}

/// Whether nothing of a text has gone out: there are more letters in its field than
/// before it, or as many and a new line. An empty field can say that it holds a line.
fn holds_more(now: &str, before: &str) -> bool {
    let count = |text: &str| (letters(text).count(), text.chars().count());
    let (now, before) = (count(now), count(before));
    now.0 > 0 && now > before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(name: &str, ended: Instant) -> Line {
        Line {
            name: name.into(),
            ended,
            presses: 0,
            touches: 0,
            stuck: None,
            draft: None,
        }
    }

    fn names(keeper: &Keeper) -> Vec<&str> {
        keeper.lines.iter().map(|line| &*line.name).collect()
    }

    #[test]
    fn a_line_is_forgotten_after_ten_minutes() {
        let first = Instant::now();
        let second = first + Duration::from_secs(60);
        let mut keeper = Keeper {
            lines: vec![ended("1", first), ended("2", second)],
            ..Keeper::default()
        };
        keeper.forgets(first + KEPT_FOR);
        assert_eq!(names(&keeper), ["1", "2"]);
        let later = first + KEPT_FOR + Duration::from_secs(1);
        assert_eq!(
            keeper.presses_by(&["1".into()], later),
            None,
            "also before anybody looks"
        );
        assert_eq!(keeper.presses_by(&["1".into(), "2".into()], later), Some(0));
        keeper.forgets(later);
        assert_eq!(names(&keeper), ["2"]);
        keeper.forgets(second + 2 * KEPT_FOR);
        assert!(names(&keeper).is_empty());
    }

    #[test]
    fn of_too_many_lines_the_first_ones_are_forgotten() {
        let now = Instant::now();
        let lines = (0..MOST + 2).map(|nth| ended(&nth.to_string(), now)).collect();
        let mut keeper = Keeper {
            lines,
            ..Keeper::default()
        };
        keeper.forgets(now);
        assert_eq!((names(&keeper).len(), names(&keeper)[0]), (MOST, "2"));
    }

    #[test]
    fn a_return_has_only_made_a_new_line_when_all_of_the_text_is_there() {
        for (before, now, is_there) in [
            ("", "Milk\nBread\nEggs", true),
            ("Milk", "Milk\nBread\n", true),
            ("I'm late", "I'm late\n", true),
            // It has gone out.
            ("I'm late", "", false),
            ("I'm late", "\n", false),
            ("", "", false),
            // So says an empty one of a page.
            ("", "\n", false),
            ("", "\u{feff}\n", false),
            // A search keeps its words.
            ("Trains to Rome", "Trains to Rome", false),
            ("Trains to Rome", "Trains", false),
        ] {
            assert_eq!(holds_more(now, before), is_there, "{before:?}, then {now:?}");
        }
    }
}
