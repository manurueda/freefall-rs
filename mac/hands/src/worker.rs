//! The hands on a thread of their own: they rest between events, and an app
//! can take its time to answer.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dardo_protocol::Mode;
use dardo_system::{Process, tidy_after};
use dardo_undo::Taken;
use tokio::sync::oneshot;

use crate::brake::{Brake, Ticket};
use crate::order::{Done, Order, Refusal, Scope};
use crate::runner::{Keeping, Runner};
use crate::touched::Touched;
use crate::unread::Sent;

/// How long an event of the hands may take to come back as input of the Mac.
const GRACE: Duration = Duration::from_millis(300);

/// Between two looks for what may still come up. Seldom: each can ask an app some fifty
/// questions.
const LOOK: Duration = Duration::from_millis(100);

/// One order at a time. When this is dropped, whatever is down goes up.
pub struct Hands {
    jobs: Option<Sender<Job>>,
    brake: Brake,
    touched: Touched,
    work: Work,
    thread: Option<JoinHandle<()>>,
}

/// What came of taking lines back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TookBack {
    /// The user has pressed something since, and nothing was done.
    Touched,
    /// What became of each thing that they had changed.
    Things(Vec<Taken<String>>),
}

type Job = Box<dyn FnOnce(&mut Runner) + Send>;

impl Hands {
    /// `make`: on the thread where the hands stay.
    pub fn start(make: impl FnOnce() -> Runner + Send + 'static) -> std::io::Result<Hands> {
        let (jobs, todo) = channel::<Job>();
        let touched = Touched::default();
        let its = touched.clone();
        let thread = thread::Builder::new().name("hands".into()).spawn(move || {
            #[cfg(target_os = "macos")]
            // SAFETY: it changes this thread only.
            unsafe {
                libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
            }
            let mut runner = make();
            runner.touched = its;
            work_through(&todo, &mut runner);
            runner.let_go();
        })?;
        Ok(Hands {
            jobs: Some(jobs),
            brake: Brake::default(),
            touched,
            work: Work::default(),
            thread: Some(thread),
        })
    }

    /// Whoever stops waiting for it stops it.
    pub async fn run(&self, order: Order, scope: Scope) -> Result<Done, Refusal> {
        self.begin(move |runner, ticket| runner.run(&order, &scope, ticket))
            .await
    }

    /// The same for an order that is there to send what is written.
    pub async fn run_to_send(&self, order: Order, scope: Scope) -> Result<Done, Refusal> {
        self.begin(move |runner, ticket| runner.run_to_send(&order, &scope, ticket))
            .await
    }

    async fn begin<T: Send + 'static>(
        &self,
        does: impl FnOnce(&mut Runner, &Ticket) -> Result<T, Refusal> + Send + 'static,
    ) -> Result<T, Refusal> {
        let ticket = self.brake.ticket();
        let mut unless_done = PullOnDrop(Some(&self.brake));
        let done = self.act(move |runner| does(runner, &ticket)).await;
        unless_done.0 = None;
        done.unwrap_or_else(|| Err(Refusal::told("the hands have stopped")))
    }

    /// How things are before the line that goes out right after this.
    pub fn keeps(&self, keeping: Keeping) {
        self.give(move |runner| runner.keeps(keeping));
    }

    /// What these lines did goes back. `untouched`: only if the user has pressed nothing since they ended. Whoever
    /// stops waiting for it stops it.
    pub async fn take_back(&self, lines: Vec<String>, untouched: bool, mode: Mode) -> Result<TookBack, Refusal> {
        self.begin(move |runner, ticket| {
            Ok(match untouched && runner.was_touched_since(&lines) {
                true => TookBack::Touched,
                false => TookBack::Things(runner.take_back(&lines, mode, ticket)),
            })
        })
        .await
    }

    /// Another session begins, and its lines have the names of others.
    pub fn keeps_nothing(&self) {
        self.give(Runner::keeps_nothing);
    }

    /// Stops what goes on. The names of what went up.
    pub async fn let_go(&self) -> Vec<String> {
        self.brake.pull();
        self.act(Runner::let_go).await.unwrap_or_default()
    }

    /// The lines from now on do not go on from the ones until now: they are for
    /// the app in front, unless they say where. It stops nothing.
    pub fn forget(&self) {
        self.next_keys(Runner::forget);
    }

    /// The lines from now on go on behind the user's windows in the app that is in
    /// `front` now, unless they say where.
    pub fn stay(&self, front: Option<Process>) {
        let now = Instant::now();
        self.next_keys(move |runner| runner.stay(front, now));
    }

    /// Another app gets them.
    fn next_keys(&self, go: impl FnOnce(&mut Runner) + Send + 'static) {
        let work = self.work.clone();
        self.give(move |runner| {
            go(runner);
            work.now(|now| now.app = runner.app());
        });
    }

    /// The app that a line would open by this name, once the hands have time to
    /// say so.
    pub async fn finds(&self, name: String, scope: Scope) -> Option<String> {
        let (told, found) = oneshot::channel();
        self.give(move |runner| {
            let _ = told.send(runner.finds(&name, &scope));
        });
        found.await.ok()?
    }

    pub fn brake(&self) -> Brake {
        self.brake.clone()
    }

    pub fn touched(&self) -> Touched {
        self.touched.clone()
    }

    pub fn work(&self) -> Work {
        self.work.clone()
    }

    async fn act<T: Send + 'static>(&self, act: impl FnOnce(&mut Runner) -> T + Send + 'static) -> Option<T> {
        let (told, done) = oneshot::channel();
        let work = self.work.clone();
        self.give(move |runner| {
            work.now(|now| now.is_acting = true);
            let done = act(runner);
            work.now(|now| {
                now.is_acting = false;
                now.ended = Some(Instant::now());
                now.held = runner.held();
                now.app = runner.app();
                now.sent = runner.sent();
            });
            let _ = told.send(done);
        });
        done.await.ok()
    }

    /// Whoever waits for it hears nothing when the hands have stopped.
    fn give(&self, job: impl FnOnce(&mut Runner) + Send + 'static) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Box::new(job));
        }
    }
}

impl Drop for Hands {
    fn drop(&mut self) {
        self.brake.pull();
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// One job after another, until nobody can ask for one any more. What a line opened can
/// come up a moment after it: as long as something may, the runner looks again while
/// nobody asks for anything. That is no work of the hands: [`Work`] says nothing of it.
fn work_through(todo: &Receiver<Job>, runner: &mut Runner) {
    for job in todo {
        tidy_after(|| job(runner));
        while tidy_after(|| runner.settles()) {
            match todo.recv_timeout(LOOK) {
                Ok(job) => tidy_after(|| job(runner)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

struct PullOnDrop<'a>(Option<&'a Brake>);

impl Drop for PullOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(brake) = self.0 {
            brake.pull();
        }
    }
}

/// What the hands are at, for any thread.
#[derive(Clone, Default)]
pub struct Work(Arc<Mutex<Now>>);

#[derive(Default)]
struct Now {
    is_acting: bool,
    ended: Option<Instant>,
    held: Vec<String>,
    app: Option<Process>,
    sent: Option<Sent>,
}

impl Work {
    /// When the hands were last at it: now, while they are. `None`: never.
    pub fn last(&self) -> Option<Instant> {
        self.now(|now| if now.is_acting { Some(Instant::now()) } else { now.ended })
    }

    /// Input that comes now may be the hands' own, and is no answer of the
    /// user.
    pub fn is_acting(&self) -> bool {
        self.last().is_some_and(|last| last.elapsed() < GRACE)
    }

    /// The keys and buttons that are down, as the brain is told of them.
    pub fn held(&self) -> Vec<String> {
        self.now(|now| now.held.clone())
    }

    /// The app behind the others that the last line went to.
    pub fn app(&self) -> Option<Process> {
        self.now(|now| now.app)
    }

    /// What a line sent last to a program in a terminal.
    pub fn sent(&self) -> Option<Sent> {
        self.now(|now| now.sent.clone())
    }

    fn now<T>(&self, look: impl FnOnce(&mut Now) -> T) -> T {
        look(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::slice;
    use std::sync::Arc;

    use dardo_lines::Button;
    use dardo_protocol::Mode;
    use dardo_system::testing::{FakeDesk, FakeElement};
    use dardo_system::{Attribute, Desk as _, Handle, OwnWindows, Point, Rect};
    use dardo_undo::{Became, Stays, Thing};

    use super::*;
    use crate::order::Action;
    use crate::places::Place;
    use crate::plan::{Input, To};
    use crate::testing::{FakePoster, FakeWorkspace};
    use crate::touched::Did;

    const NOTES: i32 = 500;
    const BROWSER: i32 = 700;

    const DRIVE: Scope = Scope {
        mode: Mode::Drive,
        app: None,
        own: false,
    };

    /// There a text goes into its field without a key.
    const BEHIND: Scope = Scope {
        mode: Mode::Background,
        app: None,
        own: false,
    };

    /// What was done last to a field that is empty again.
    const EMPTIED: &str = "AXSelectedText = \"\"";

    fn hands() -> (Hands, FakePoster) {
        let sent = FakePoster::default();
        let poster = sent.clone();
        let make = move || {
            Runner::new(
                Arc::new(FakeDesk::new()),
                OwnWindows::default(),
                Box::new(poster),
                Box::new(FakeWorkspace::default()),
            )
        };
        (Hands::start(make).unwrap(), sent)
    }

    fn hands_on(desk: &Arc<FakeDesk>, workspace: &FakeWorkspace) -> Hands {
        let (desk, workspace) = (desk.clone(), Box::new(workspace.clone()));
        let make = move || Runner::new(desk, OwnWindows::default(), Box::new(FakePoster::default()), workspace);
        Hands::start(make).unwrap()
    }

    fn drag() -> Order {
        let (from, to) = (Point::new(1.0, 1.0), Point::new(9.0, 9.0));
        Order::Act(Action::Drag { from, to })
    }

    /// The hands stand still in the middle of the next drag. Told once they are
    /// there, and they go on when the other end is dropped.
    fn halfway(sent: &FakePoster) -> (oneshot::Receiver<()>, Sender<()>) {
        let (told, are_there) = oneshot::channel();
        let (go_on, wait) = channel();
        let mut told = Some(told);
        sent.after(3, move || {
            let _ = told.take().map(|told| told.send(()));
            let _ = wait.recv();
        });
        (are_there, go_on)
    }

    fn is_up(sent: &[(Input, To)]) -> bool {
        matches!(sent.last(), Some((Input::Up { at, .. }, _)) if *at == Point::new(1.0, 1.0))
    }

    #[tokio::test]
    async fn an_order_is_done_and_everybody_knows_what_is_down() {
        let (hands, sent) = hands();
        assert!(!hands.work().is_acting());
        let done = hands.run(Order::Act(Action::Hold("shift")), DRIVE).await;
        assert!(done.unwrap().at.elapsed() < Duration::from_secs(5));
        assert_eq!(hands.work().held(), ["shift"]);
        assert!(hands.work().is_acting(), "its own events may still be on their way");
        assert_eq!(hands.let_go().await, ["shift"]);
        assert!(hands.work().held().is_empty());
        assert_eq!(sent.sent().len(), 2);
        assert!(hands.let_go().await.is_empty());
    }

    #[tokio::test]
    async fn everybody_knows_when_the_hands_were_last_at_it() {
        let (hands, sent) = hands();
        let work = hands.work();
        assert_eq!(work.last(), None);
        let (are_there, go_on) = halfway(&sent);
        let meanwhile = async {
            are_there.await.unwrap();
            let now = Instant::now();
            assert!(work.last().unwrap() >= now, "they still are");
            drop(go_on);
        };
        let (done, ()) = tokio::join!(hands.run(drag(), DRIVE), meanwhile);
        done.unwrap();
        let ended = work.last();
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert_eq!(work.last(), ended);
    }

    #[tokio::test]
    async fn the_hands_know_what_the_tap_hears_of_the_user() {
        let ((hands, _), at) = (hands(), Instant::now());
        hands.touched().note(Did::Key, at);
        let known = hands.act(|runner| runner.touched.last()).await;
        assert_eq!(known, Some(Some(at)));
    }

    #[tokio::test]
    async fn everybody_knows_which_app_behind_the_others_gets_the_next_keys() {
        let desk = Arc::new(FakeDesk::new());
        desk.open_app(500, "Notes", "org.example.notes");
        desk.open_app(600, "Chat", "org.example.chat");
        desk.open_window(1, 500, Rect::new(0.0, 0.0, 100.0, 100.0));
        let hands = hands_on(&desk, &FakeWorkspace::default());
        assert_eq!(hands.work().app(), None);
        let behind = Scope {
            mode: Mode::Background,
            app: None,
            own: false,
        };
        let there = Order::Act(Action::Move(Point::new(5.0, 5.0)));
        hands.run(there, behind.clone()).await.unwrap();
        hands.let_go().await;
        assert_eq!(hands.work().app().unwrap().pid, 500, "also after a rest");
        hands.forget();
        let key = Order::Act(Action::Press(vec!["tab"]));
        hands.run(key, behind).await.unwrap();
        assert_eq!(hands.work().app().unwrap().pid, 600, "the one in front");
        hands.forget();
        let forgets = async {
            while hands.work().app().is_some() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), forgets).await.unwrap();
    }

    #[tokio::test]
    async fn what_goes_on_behind_the_others_stays_in_the_app_that_was_in_front() {
        let desk = Arc::new(FakeDesk::new());
        let ours = std::process::id() as i32;
        desk.open_app(500, "Notes", "org.example.notes");
        desk.open_app(600, "Chat", "org.example.chat");
        desk.open_app(ours, "Dardo", "org.example.dardo");
        let hands = hands_on(&desk, &FakeWorkspace::default());
        for (front, stays_in) in [(500, Some(500)), (ours, None)] {
            hands.stay(desk.process(front));
            // They are there before the hands get to it.
            desk.bring_forward(600);
            hands.finds(String::new(), DRIVE).await;
            assert_eq!(hands.work().app().map(|app| app.pid), stays_in);
        }
    }

    #[tokio::test]
    async fn a_line_that_opens_an_app_meanwhile_goes_on_there() {
        let desk = Arc::new(FakeDesk::new());
        desk.open_app(500, "Notes", "org.example.notes");
        desk.open_app(600, "Chat", "org.example.chat");
        let workspace = FakeWorkspace::default();
        workspace.knows("chat", Place::App("/Applications/Chat.app".into()));
        workspace.opens_in(600, "Chat");
        let (begins, has_begun) = oneshot::channel();
        let (goes_on, may_go_on) = channel::<()>();
        let (its, mut begins) = (desk.clone(), Some(begins));
        workspace.then(move || {
            let _ = begins.take().map(|begins| begins.send(()));
            let _ = may_go_on.recv();
            its.bring_forward(600);
        });
        let hands = hands_on(&desk, &workspace);
        desk.bring_forward(500);
        let meanwhile = async {
            has_begun.await.unwrap();
            hands.stay(desk.process(500));
            drop(goes_on);
        };
        let (opened, ()) = tokio::join!(hands.run(Order::Open("chat".into()), DRIVE), meanwhile);
        opened.unwrap();
        hands.finds(String::new(), DRIVE).await;
        assert_eq!(hands.work().app().map(|app| app.pid), Some(600));
    }

    #[tokio::test]
    async fn orders_run_one_after_another() {
        let (hands, sent) = hands();
        let (dragged, held) = tokio::join!(
            hands.run(drag(), DRIVE),
            hands.run(Order::Act(Action::Hold("shift")), DRIVE)
        );
        assert!(dragged.is_ok() && held.is_ok(), "the end of one stops no other");
        assert_eq!(sent.sent().last(), Some(&(Input::KeyDown("shift"), To::System)));
    }

    #[tokio::test]
    async fn letting_go_does_not_wait_for_the_line_to_end() {
        let (hands, sent) = hands();
        let (are_there, go_on) = halfway(&sent);
        let (dragged, _) = tokio::join!(hands.run(drag(), DRIVE), async {
            are_there.await.unwrap();
            tokio::join!(biased; hands.let_go(), async { drop(go_on) })
        });
        assert_eq!(dragged.unwrap_err().error, "interrupted");
        assert!(is_up(&sent.sent()), "where the button went down");
    }

    #[tokio::test]
    async fn an_order_nobody_waits_for_stops() {
        let (hands, sent) = hands();
        let (are_there, go_on) = halfway(&sent);
        tokio::select! {
            _ = hands.run(drag(), DRIVE) => unreachable!("they stand still"),
            there = are_there => there.unwrap(),
        }
        drop(go_on);
        let click = Action::Click {
            at: Point::new(5.0, 5.0),
            button: Button::Left,
            count: 1,
        };
        assert!(hands.run(Order::Act(click), DRIVE).await.is_ok(), "the next one runs");
        let sent = sent.sent();
        assert!(sent.len() < 9 && is_up(&sent[..sent.len() - 3]));
    }

    #[tokio::test]
    async fn an_order_from_before_a_stop_never_starts() {
        let (hands, sent) = hands();
        let click = Action::Move(Point::new(5.0, 5.0));
        let first = hands.run(drag(), DRIVE);
        let second = hands.run(Order::Act(click), DRIVE);
        let (first, second, ()) = tokio::join!(first, second, async {
            hands.brake().pull();
        });
        assert!(first.is_err() && second.is_err());
        assert!(
            sent.sent()
                .iter()
                .all(|(input, _)| *input != Input::Move(Point::new(5.0, 5.0)))
        );
    }

    #[test]
    fn whatever_is_down_goes_up_at_the_end() {
        let (hands, sent) = hands();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime
            .block_on(hands.run(Order::Act(Action::Hold("cmd")), DRIVE))
            .unwrap();
        drop(hands);
        assert_eq!(sent.sent().last(), Some(&(Input::KeyUp("cmd"), To::System)));
    }

    #[tokio::test]
    async fn hands_that_have_stopped_say_so() {
        let hands = Hands::start(|| panic!("nobody has hands here")).unwrap();
        let moved = hands.run(Order::Act(Action::ReleaseAll), DRIVE).await;
        let back = hands.take_back(vec!["1".into()], false, Mode::Drive).await;
        assert_eq!(moved.unwrap_err().error, "the hands have stopped");
        assert_eq!(back.unwrap_err().error, "the hands have stopped");
    }

    #[tokio::test]
    async fn a_take_back_comes_behind_the_line_that_runs() {
        let (hands, sent) = hands();
        let (are_there, go_on) = halfway(&sent);
        let (dragged, back) = tokio::join!(hands.run(drag(), DRIVE), async {
            are_there.await.unwrap();
            let mut back = pin!(hands.take_back(vec!["1".into()], false, Mode::Drive));
            tokio::select! {
                biased;
                _ = &mut back => unreachable!("they stand still"),
                () = tokio::task::yield_now() => {}
            }
            drop(go_on);
            let back = back.await;
            let is_through =
                matches!(sent.sent().last(), Some((Input::Up { at, .. }, _)) if *at == Point::new(9.0, 9.0));
            assert!(is_through, "all of the line went out before");
            back
        });
        assert!(dragged.is_ok());
        assert_eq!(back, Ok(TookBack::Things(vec![])), "nobody knows such a line");
    }

    #[tokio::test]
    async fn whoever_drops_a_take_back_stops_the_hands() {
        let (hands, sent) = hands();
        let (are_there, go_on) = halfway(&sent);
        let (dragged, ()) = tokio::join!(hands.run(drag(), DRIVE), async {
            are_there.await.unwrap();
            tokio::select! {
                biased;
                _ = hands.take_back(vec!["1".into()], false, Mode::Drive) => unreachable!("they stand still"),
                () = tokio::task::yield_now() => {}
            }
            drop(go_on);
        });
        assert_eq!(dragged.unwrap_err().error, "interrupted");
        assert!(is_up(&sent.sent()), "where the button went down");
    }

    #[tokio::test]
    async fn to_take_back_is_work_of_the_hands() {
        let (hands, _) = hands();
        let back = hands.take_back(vec!["1".into()], true, Mode::Drive).await;
        assert_eq!(
            back,
            Ok(TookBack::Things(vec![])),
            "nobody has touched what nobody knows"
        );
        assert!(hands.work().is_acting(), "its own events may still be on their way");
    }

    #[tokio::test]
    async fn hands_that_keep_nothing_ask_no_app_anything_between_two_lines() {
        let desk = Arc::new(FakeDesk::new());
        let app = FakeElement::new("AXApplication").of(NOTES);
        desk.open_app(NOTES, "Notes", "org.example.notes");
        desk.describe(NOTES, app.clone());
        let hands = hands_on(&desk, &FakeWorkspace::default());
        let key = Order::Act(Action::Press(vec!["tab"]));
        hands.run(key, DRIVE).await.unwrap();
        // It asks nobody either, and the thread looks again after each.
        let another_job = || hands.finds(String::new(), DRIVE);
        another_job().await;
        let asked = (app.reads(), desk.looks());
        another_job().await;
        another_job().await;
        assert_eq!((app.reads(), desk.looks()), asked);
    }

    /// Notes is in front, with nothing in it yet.
    fn notes() -> (Arc<FakeDesk>, Hands) {
        let desk = Arc::new(FakeDesk::new());
        desk.open_app(NOTES, "Notes", "org.example.notes");
        let hands = hands_on(&desk, &FakeWorkspace::default());
        (desk, hands)
    }

    /// Of Notes. It has the keys from now on.
    fn empty_field(desk: &FakeDesk) -> Arc<FakeElement> {
        let field = FakeElement::new("AXTextField").of(NOTES).holding("").writing();
        let app = FakeElement::new("AXApplication").of(NOTES);
        desk.describe(NOTES, app.with("AXFocusedUIElement", Attribute::Element(field.clone())));
        field
    }

    fn holds(field: &Arc<FakeElement>) -> String {
        (field.clone() as Handle).value().unwrap()
    }

    fn keeps(hands: &Hands, line: &str) {
        hands.keeps(Keeping {
            line: line.into(),
            all: false,
        });
    }

    /// A line of that name writes this where the keys are.
    async fn writes(hands: &Hands, line: &str, text: &str) {
        keeps(hands, line);
        let written = hands.run(Order::Act(Action::Type(text.into())), BEHIND).await;
        written.unwrap();
    }

    /// Lines 1 and 2 have written, each in a field of its own.
    async fn two_texts(desk: &FakeDesk, hands: &Hands) -> [Arc<FakeElement>; 2] {
        let milk = empty_field(desk);
        writes(hands, "1", "milk").await;
        let bread = empty_field(desk);
        writes(hands, "2", "bread").await;
        [milk, bread]
    }

    /// What became of the text of each of these lines.
    fn texts(became: &[(&str, Became)]) -> Result<TookBack, Refusal> {
        let taken = became.iter().map(|(line, became)| Taken {
            lines: vec![(*line).to_owned()],
            what: Thing::Field,
            became: *became,
        });
        Ok(TookBack::Things(taken.collect()))
    }

    /// The hands stand still once this was done to the field, as with `halfway`.
    fn once_done(field: &Arc<FakeElement>, what: &'static str) -> (oneshot::Receiver<()>, Sender<()>) {
        let (told, are_there) = oneshot::channel();
        let (go_on, wait) = channel();
        let (me, once) = (Arc::downgrade(field), Mutex::new(Some((told, wait))));
        let _ = field.clone().meanwhile(move || {
            let is_done = me
                .upgrade()
                .is_some_and(|field| field.done().iter().any(|done| done == what));
            let now = is_done.then(|| once.lock().unwrap().take()).flatten();
            if let Some((told, wait)) = now {
                let _ = told.send(());
                let _ = wait.recv();
            }
        });
        (are_there, go_on)
    }

    #[tokio::test]
    async fn a_line_that_runs_while_they_say_no_goes_back_once_it_is_through() {
        let (desk, hands) = notes();
        let field = empty_field(&desk);
        let (are_there, go_on) = once_done(&field, "AXSelectedText = \"milk\"");
        let ((), back) = tokio::join!(writes(&hands, "1", "milk"), async {
            are_there.await.unwrap();
            let back = hands.take_back(vec!["1".into()], true, Mode::Background);
            tokio::join!(biased; back, async { drop(go_on) }).0
        });
        assert_eq!(back, texts(&[("1", Became::Back)]));
        assert_eq!(holds(&field), "");
    }

    #[tokio::test]
    async fn what_is_left_of_a_take_back_that_nobody_waits_for_can_be_asked_for_again() {
        let (desk, hands) = notes();
        let [milk, bread] = two_texts(&desk, &hands).await;
        let both = || vec!["1".to_owned(), "2".to_owned()];
        let (are_there, go_on) = once_done(&bread, EMPTIED);
        tokio::select! {
            _ = hands.take_back(both(), false, Mode::Background) => unreachable!("they stand still"),
            there = are_there => there.unwrap(),
        }
        drop(go_on);
        // Behind it, so it is over by then.
        hands.finds(String::new(), DRIVE).await;
        assert_eq!(
            [&milk, &bread].map(holds),
            ["milk", ""],
            "the last line goes back first"
        );
        let back = hands.take_back(both(), false, Mode::Background).await;
        assert_eq!(back, texts(&[("1", Became::Back)]));
        assert_eq!(holds(&milk), "");
    }

    #[tokio::test]
    async fn after_a_stop_what_is_left_of_a_take_back_says_so() {
        let (desk, hands) = notes();
        let [milk, bread] = two_texts(&desk, &hands).await;
        let (are_there, go_on) = once_done(&bread, EMPTIED);
        let both = vec!["1".to_owned(), "2".to_owned()];
        let mut back = pin!(hands.take_back(both, false, Mode::Background));
        tokio::select! {
            _ = &mut back => unreachable!("they stand still"),
            there = are_there => there.unwrap(),
        }
        hands.brake().pull();
        drop(go_on);
        let told = texts(&[("2", Became::Back), ("1", Became::Stuck(Stays::Stopped))]);
        assert_eq!(back.await, told);
        assert_eq!([&milk, &bread].map(holds), ["milk", ""]);
    }

    #[tokio::test]
    async fn what_was_to_be_untouched_stays_once_they_have_pressed_a_key() {
        let (desk, hands) = notes();
        let field = empty_field(&desk);
        writes(&hands, "1", "milk").await;
        let done = field.done();
        desk.touch();
        let line = || vec!["1".to_owned()];
        let back = hands.take_back(line(), true, Mode::Background).await;
        assert_eq!(back, Ok(TookBack::Touched));
        assert_eq!(holds(&field), "milk");
        assert_eq!(field.done(), done, "nothing was changed");
        // They pressed it somewhere else, and may want it back all the same.
        let back = hands.take_back(line(), false, Mode::Background).await;
        assert_eq!(back, texts(&[("1", Became::Back)]));
        assert_eq!(holds(&field), "");
    }

    /// The last of them is on.
    fn has_tabs(window: &Arc<FakeElement>, tabs: &[Arc<FakeElement>]) {
        for (i, tab) in tabs.iter().enumerate() {
            let _ = tab.clone().with("AXValue", Attribute::Flag(i + 1 == tabs.len()));
        }
        let bar = FakeElement::new("AXTabGroup").around(tabs);
        let _ = window.clone().around(&[bar]);
    }

    /// Line 1 has opened a link in a browser that ran behind Notes. So long after that its
    /// tab comes up.
    async fn opens_a_link(desk: &Arc<FakeDesk>, comes_after: Option<Duration>) -> Hands {
        let area = Rect::new(0.0, 0.0, 800.0, 600.0);
        let tab = |name: &str| {
            let tab = FakeElement::new("AXRadioButton").of(BROWSER).titled(name);
            tab.doing(&["AXPress"])
        };
        let window = FakeElement::new("AXWindow").of(BROWSER).placed(area);
        let [inbox, news] = ["Inbox", "News"].map(tab);
        has_tabs(&window, slice::from_ref(&inbox));
        let app = FakeElement::new("AXApplication")
            .of(BROWSER)
            .around(slice::from_ref(&window));
        let app = app.with("AXWindows", Attribute::Elements(vec![window.clone()]));
        desk.open_app(BROWSER, "Browser", "org.example.browser");
        desk.open_window(5, BROWSER, area);
        desk.describe(BROWSER, app.with("AXMainWindow", Attribute::Element(window.clone())));
        desk.open_app(NOTES, "Notes", "org.example.notes");
        let workspace = FakeWorkspace::default();
        workspace.browses_with("/Applications/Browser.app");
        workspace.opens_in(BROWSER, "Browser");
        let its = desk.clone();
        workspace.then(move || its.bring_forward(BROWSER));
        workspace.loads(move |_| {
            let (window, tabs) = (window.clone(), [inbox.clone(), news.clone()]);
            if let Some(after) = comes_after {
                thread::spawn(move || {
                    thread::sleep(after);
                    has_tabs(&window, &tabs);
                });
            }
        });
        let hands = hands_on(desk, &workspace);
        keeps(&hands, "1");
        let link = Order::Open("https://news.example.com/today".into());
        hands.run(link, DRIVE).await.unwrap();
        hands
    }

    #[tokio::test]
    async fn a_tab_that_comes_up_a_second_after_its_line_is_known_without_another_job() {
        let desk = Arc::new(FakeDesk::new());
        let hands = opens_a_link(&desk, Some(Duration::from_secs(1))).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        // What nobody has seen until then could be theirs, and is not looked for any more.
        desk.touch();
        let back = hands.take_back(vec!["1".into()], false, Mode::Drive).await;
        let tab = Taken {
            lines: vec!["1".to_owned()],
            what: Thing::Opened,
            became: Became::Yours,
        };
        let knows_it = |things: &[Taken<String>]| things.contains(&tab);
        assert!(
            matches!(&back, Ok(TookBack::Things(things)) if knows_it(things)),
            "{back:?}"
        );
    }

    #[tokio::test]
    async fn no_job_waits_while_something_may_still_come_up() {
        let desk = Arc::new(FakeDesk::new());
        let hands = opens_a_link(&desk, None).await;
        let (began, ended) = (Instant::now(), hands.work().last());
        for _ in 0..20 {
            hands.finds(String::new(), DRIVE).await;
        }
        assert!(began.elapsed() < Duration::from_secs(1), "each of them ran at once");
        assert_eq!(hands.work().last(), ended, "to look again is no work of the hands");
        let began = Instant::now();
        drop(hands);
        assert!(began.elapsed() < Duration::from_secs(1), "nobody looks for it any more");
    }
}
