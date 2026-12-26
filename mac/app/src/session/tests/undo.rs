//! A line says how much of what it changes is kept, and a command puts back what lines did.

use dardo_hands::Opening;

use super::*;

/// All that comes of a line.
#[derive(Debug, PartialEq)]
struct Came {
    sent: Vec<(Input, To)>,
    opened: Vec<(Opening, bool)>,
    /// By the window of the app.
    heard: Vec<String>,
    /// By the brain, but for when it was.
    answer: Value,
}

impl World {
    async fn answer(&mut self) -> Value {
        let mut results = self
            .until(|message| {
                let Message::Text(text) = message else { return None };
                let mut event: Value = serde_json::from_str(&text).unwrap();
                let is_it = event["type"] == ev::COMMAND_RESULTS;
                is_it.then(|| event["data"]["results"].take())
            })
            .await;
        let [answer] = &mut results.as_array_mut().unwrap()[..] else {
            panic!("one line at a time")
        };
        let at = answer.as_object_mut().unwrap().remove("at");
        assert!(at.is_some_and(|at| at.is_number()), "on the clock of the app");
        answer.take()
    }

    /// What the window has heard since the last time somebody asked, in words.
    fn heard(&mut self) -> Vec<String> {
        let told = std::iter::from_fn(|| self.told.try_recv().ok());
        told.map(in_words).collect()
    }

    /// With a picture there.
    async fn comes_of(&mut self, line: &str) -> Came {
        self.seen().await;
        self.heard();
        self.line("c_1", line);
        let answer = self.answer().await;
        Came {
            sent: self.sent.sent(),
            opened: self.workspace.opened(),
            heard: self.heard(),
            answer,
        }
    }

    /// Whatever opens next brings that app to the front.
    fn brings(&self, app: i32) {
        let desk = self.desk.clone();
        self.workspace.then(move || desk.bring_forward(app));
    }

    /// It runs behind the editor, with a window beside it.
    fn has_chat(&self) {
        let area = Rect::new(200.0, 0.0, 200.0, 200.0);
        let window = FakeElement::new("AXWindow").of(CHAT).titled("Ana").placed(area);
        let chat = FakeElement::new("AXApplication")
            .of(CHAT)
            .around(std::slice::from_ref(&window));
        self.desk
            .describe(CHAT, chat.with("AXMainWindow", Attribute::Element(window)));
        self.desk.open_window(2, CHAT, area);
        self.workspace
            .knows("chat", Place::App("/Applications/Chat.app".into()));
        self.workspace.opens_in(CHAT, "Chat");
        self.brings(CHAT);
    }

    /// The editor was in front before it.
    async fn opens_chat(&mut self) {
        self.has_chat();
        self.lines(json!([{"cmd_id": "c_1", "line": "open \"Chat\"", "keeps": "everything"}]));
        let done = json!({"cmd_id": "c_1", "ok": true, "observed": {"opened_app": "Chat"}});
        assert_eq!(self.answer().await, done);
        assert_eq!(self.front(), Some(CHAT));
        self.heard();
    }

    fn front(&self) -> Option<i32> {
        self.desk.active().map(|app| app.pid)
    }
}

fn in_words(told: Told) -> String {
    match told {
        Told::Acts(at) => format!("acts at {} {}", at.x, at.y),
        Told::Types(text) => format!("types {text}"),
        Told::Ran(line) => format!("ran {line}"),
        Told::Blocked(why) => why,
        Told::Reports => "reports".into(),
        Told::ShowsWhatIsNew => "shows what is new".into(),
        Told::ShowsToDo => "shows what there is to do".into(),
        _ => "something else".into(),
    }
}

/// What `c_2` is told of that.
fn put_back(observed: Value) -> Value {
    json!({"cmd_id": "c_2", "ok": true, "observed": observed})
}

fn refused(id: &str, error: &str) -> Value {
    json!({"cmd_id": id, "ok": false, "error": error})
}

#[tokio::test(flavor = "local")]
async fn the_brain_hears_that_lines_can_be_put_back() {
    let mut world = World::new(|_| {});
    let ClientEvent::SessionCreate(asked) = world.event().await else {
        panic!("the session first")
    };
    assert!(asked.capabilities.unwrap().contains(&"undo".to_owned()));
}

/// It has no line that anybody could read, and has its turn like any other.
#[tokio::test(flavor = "local")]
async fn when_lines_had_changed_nothing_the_brain_hears_an_empty_list() {
    let mut world = World::new(|_| {});
    world.lines(json!([
        {"cmd_id": "c_1", "line": "say \"Hello\"", "keeps": "everything"},
        {"cmd_id": "c_2", "line": "", "undoes": ["c_1"]},
    ]));
    assert_eq!(world.answer().await, json!({"cmd_id": "c_1", "ok": true}));
    assert_eq!(world.answer().await, put_back(json!({"taken": []})));
    assert_eq!(world.heard(), ["ran say \"Hello\""], "and the window only of the line");
}

#[tokio::test(flavor = "local")]
async fn lines_are_put_back_in_no_mode_that_they_did_not_choose() {
    let nothing = || put_back(json!({"taken": []}));
    let unavailable = || refused("c_2", "mode_unavailable");
    for (chosen, asked, answer) in [
        // They left the other one while the brain wrote it.
        (Mode::Background, "drive", nothing()),
        (Mode::Drive, "dry-run", nothing()),
        (Mode::DryRun, "dry-run", nothing()),
        (Mode::Guide, "guide", nothing()),
        (Mode::Guide, "background", unavailable()),
        (Mode::DryRun, "drive", unavailable()),
    ] {
        let mut world = World::new(|settings| settings.mode = chosen);
        world.lines(json!([{"cmd_id": "c_2", "line": "", "mode": asked, "undoes": ["c_1"]}]));
        assert_eq!(world.answer().await, answer, "{asked} in {chosen:?}");
        assert_eq!(world.heard(), [""; 0], "{asked} in {chosen:?}");
    }
}

/// It would only say what goes back.
#[tokio::test(flavor = "local")]
async fn a_dry_run_leaves_what_lines_did() {
    let mut world = World::new(|_| {});
    world.opens_chat().await;
    world.brings(EDITOR);
    world.lines(json!([{"cmd_id": "c_2", "line": "", "mode": "dry-run", "undoes": ["c_1"]}]));
    assert_eq!(world.answer().await, put_back(json!({"taken": []})));
    assert_eq!(world.front(), Some(CHAT));
}

#[tokio::test(flavor = "local")]
async fn what_was_stopped_puts_nothing_back_until_somebody_asks_once_more() {
    let mut world = World::new(|_| {});
    world.knows(Label::Working).await;
    world.session.stop(NackScope::UserInput);
    let undoes = json!([{"cmd_id": "c_2", "line": "", "undoes": ["c_1"]}]);
    world.lines(undoes.clone());
    assert_eq!(world.answer().await, refused("c_2", "interrupted"));
    world.knows(Label::Paused).await;
    world.lines(undoes);
    assert_eq!(world.answer().await, put_back(json!({"taken": []})));
}

/// The brain judges the next line by that.
#[tokio::test(flavor = "local")]
async fn the_next_report_says_what_has_the_keys_after_lines_were_put_back() {
    let mut world = World::new(|_| {});
    world.describe_editor();
    world.lines(json!([{"cmd_id": "c_2", "line": "", "undoes": ["c_1"]}]));
    let is_after = |focus: &AxFocus| focus.after_cmd.as_deref() == Some("c_2");
    let state = world.state(|state| state.ax_focus.as_ref().is_some_and(is_after)).await;
    assert_eq!(state.ax_focus.unwrap().title, "Title");
}

#[tokio::test(flavor = "local")]
async fn after_a_no_the_app_from_before_is_in_front_again() {
    let mut world = World::new(|_| {});
    world.opens_chat().await;
    world.brings(EDITOR);
    world.lines(json!([{"cmd_id": "c_2", "line": "", "undoes": ["c_1"]}]));
    let front = json!({"lines": ["c_1"], "what": "front", "became": "back"});
    assert_eq!(world.answer().await, put_back(json!({"taken": [front]})));
    assert_eq!(world.front(), Some(EDITOR));
    assert_eq!(world.heard(), [""; 0], "they see it");
}

#[tokio::test(flavor = "local")]
async fn once_they_have_pressed_something_it_all_stays_if_the_command_says_so() {
    let mut world = World::new(|_| {});
    world.opens_chat().await;
    world.brings(EDITOR);
    world.desk.touch();
    let front = json!({"lines": ["c_1"], "what": "front", "became": "back"});
    for (untouched, observed, in_front) in [
        (true, json!({"touched": true}), CHAT),
        (false, json!({"taken": [front]}), EDITOR),
    ] {
        world.lines(json!([{"cmd_id": "c_2", "line": "", "undoes": ["c_1"], "untouched": untouched}]));
        assert_eq!(world.answer().await, put_back(observed), "{untouched}");
        assert_eq!(world.front(), Some(in_front), "{untouched}");
    }
}

/// Its first line has the name of the first one before it.
#[tokio::test(flavor = "local")]
async fn a_new_session_knows_nothing_of_the_lines_before_it() {
    let mut before = World::new(|_| {});
    before.opens_chat().await;
    soon(before.session.close()).await;
    let drives = Settings {
        mode: Mode::Drive,
        drive: true,
        ..Settings::default()
    };
    let mut world = World::open(&drives, before.desk, before.hands, before.sent, before.workspace);
    world.brings(EDITOR);
    world.lines(json!([{"cmd_id": "c_2", "line": "", "undoes": ["c_1"]}]));
    assert_eq!(world.answer().await, put_back(json!({"taken": []})));
    assert_eq!(world.front(), Some(CHAT));
}

#[tokio::test(flavor = "local")]
async fn a_line_that_nobody_can_put_back_does_not_run_when_all_has_to_go_back() {
    let mut world = World::new(|_| {});
    world.lines(json!([{"cmd_id": "c_1", "line": "press cmd+s", "keeps": "everything"}]));
    assert_eq!(world.answer().await, refused("c_1", "only_after_the_end: unknown"));
    assert_eq!(world.sent.sent(), []);
    assert_eq!(world.heard(), [""; 0]);
}

#[tokio::test(flavor = "local")]
async fn a_line_that_keeps_what_it_can_runs_in_any_case() {
    let mut world = World::new(|_| {});
    world.lines(json!([{"cmd_id": "c_1", "line": "press cmd+s", "keeps": "what_it_can"}]));
    assert_eq!(world.answer().await, json!({"cmd_id": "c_1", "ok": true}));
    let keys = [
        Input::KeyDown("cmd"),
        Input::KeyDown("s"),
        Input::KeyUp("s"),
        Input::KeyUp("cmd"),
    ];
    assert_eq!(world.sent.sent(), keys.map(|key| (key, To::System)));
    assert_eq!(world.heard(), ["ran press cmd+s"]);
}

/// The hands do not open that, and nobody takes it away again.
#[tokio::test(flavor = "local")]
async fn what_dardo_opens_of_itself_comes_up_only_when_it_may_stay() {
    for (line, heard) in [
        ("report", "reports"),
        ("open \"Dardo news\"", "shows what is new"),
        ("open \"Dardo list\"", "shows what there is to do"),
    ] {
        let mut world = World::new(|_| {});
        world.lines(json!([{"cmd_id": "c_1", "line": line, "keeps": "everything"}]));
        assert_eq!(
            world.answer().await,
            refused("c_1", "only_after_the_end: unknown"),
            "{line}"
        );
        assert_eq!(world.heard(), [""; 0], "{line}");
        world.lines(json!([{"cmd_id": "c_1", "line": line, "keeps": "what_it_can"}]));
        assert_eq!(world.answer().await, json!({"cmd_id": "c_1", "ok": true}), "{line}");
        assert_eq!(world.heard(), [heard.to_owned(), format!("ran {line}")]);
    }
}

/// Every brain until now sends only such lines.
#[tokio::test(flavor = "local")]
async fn a_line_that_neither_keeps_nor_undoes_anything_is_as_before() {
    type Line = (&'static str, fn(&World), Came);
    let came = |heard: &[&str], answer: Value| Came {
        sent: vec![],
        opened: vec![],
        heard: heard.iter().map(|words| words.to_string()).collect(),
        answer,
    };
    let done = || json!({"cmd_id": "c_1", "ok": true});
    let lines: [Line; 5] = [
        (
            "click 10 10",
            |_| {},
            Came {
                sent: click(Point::new(21.0, 21.0)),
                ..came(&["acts at 21 21", "ran click 10 10"], done())
            },
        ),
        (
            "type \"Dear Ana\"",
            |_| {},
            Came {
                sent: vec![(Input::Text("Dear Ana".into()), To::System)],
                ..came(&["types Dear Ana"], done())
            },
        ),
        (
            "open \"Chat\"",
            World::has_chat,
            Came {
                opened: vec![(Opening::Place(Place::App("/Applications/Chat.app".into())), true)],
                ..came(
                    &["ran open \"Chat\""],
                    json!({"cmd_id": "c_1", "ok": true, "observed": {"opened_app": "Chat"}}),
                )
            },
        ),
        ("report", |_| {}, came(&["reports", "ran report"], done())),
        ("open \"Nowhere\"", |_| {}, came(&[], refused("c_1", "open_not_found"))),
    ];
    for (line, prepares, expected) in lines {
        let mut world = World::new(|_| {});
        prepares(&world);
        assert_eq!(world.comes_of(line).await, expected, "{line}");
    }
    // Why it was refused is for the user alone.
    let mut world = World::new(|settings| settings.only_app = Some("Editor".into()));
    world.desk.open_window(2, CHAT, SCREEN);
    let blocked = came(
        &["acts at 21 21", "Blocked by Chat"],
        refused("c_1", "off_target_window: blocked by another app's window"),
    );
    assert_eq!(world.comes_of("click 10 10").await, blocked);
}
