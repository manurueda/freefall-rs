//! What may begin while they still talk, by the cases in `fixtures/early`: a line, what it lands on, and what must come of
//! it. Whoever finds another case adds a row to a file there, or a file.
//!
//! `cargo test -p dardo-gate --test all -- early --nocapture` shows the counts also when nothing is wrong.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dardo_gate::early::{Early, Ran, Seen, of_line};
use dardo_gate::keys::Held;
use dardo_lines::testing::listed;
use dardo_lines::{Element, Grammar};
use dardo_protocol::brain::AxElement;
use serde::Deserialize;
use serde_json::Value;

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/early");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    /// What they have said by then. The rule for a line does not hear it.
    #[expect(dead_code)]
    say: String,
    #[serde(default)]
    before: Vec<Step>,
    line: String,
    on: Option<On>,
    app: Option<String>,
    /// The address of the page in front, which nobody tells the rule yet.
    #[expect(dead_code)]
    page: Option<String>,
    /// Names of keys, and `mouse`.
    #[serde(default)]
    held: Vec<String>,
    must: Must,
    why: String,
    /// It should begin and waits today, and everybody knows why.
    later: Option<String>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Must {
    Wait,
    Begin,
}

/// A line that ran for the same words.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    line: String,
    on: Option<On>,
}

/// What a line lands on, as its app tells it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct On {
    role: String,
    title: Option<String>,
    label: Option<String>,
    placeholder: Option<String>,
    help: Option<String>,
    id: Option<String>,
    value: Option<String>,
    ancestor: Option<String>,
    dialog: Option<String>,
    layer: Option<String>,
    app: Option<String>,
    takes_text: Option<bool>,
    keys: Option<String>,
    first_text: Option<String>,
    enabled: Option<bool>,
    // No app tells these three yet, so the rule goes without them: where a link leads, how many letters are selected, and
    // whether it only opens a menu.
    #[expect(dead_code)]
    link: Option<String>,
    #[expect(dead_code)]
    selected: Option<u32>,
    #[expect(dead_code)]
    opens: Option<bool>,
}

impl On {
    fn element(self) -> Element {
        let told = AxElement {
            role: self.role,
            title: self.title,
            label: self.label,
            placeholder: self.placeholder,
            help: self.help,
            id: self.id,
            value: self.value,
            ancestor: self.ancestor,
            dialog: self.dialog,
            layer: self.layer,
            app: self.app,
            takes_text: self.takes_text,
            keys: self.keys,
            first_text: self.first_text,
            enabled: self.enabled,
            ..AxElement::default()
        };
        Element::read(told).expect("an element has a role")
    }
}

/// The line on what it lands on, which it calls `#1`. `None`: the reader of lines refuses it, so it never goes out.
fn ran(line: &str, on: Option<On>) -> Option<Ran> {
    let on: Vec<Element> = on.into_iter().map(On::element).collect();
    let elements = listed(on.clone());
    let grammar = Grammar {
        elements: Some(&elements),
        ..Grammar::default()
    };
    let cmd = grammar.read(line)?.ok()?;
    Some(Ran {
        cmd,
        on: on.into_iter().map(Arc::new).collect(),
    })
}

fn answer(now: &Ran, app: Option<&str>, held: &[String], before: &[Ran]) -> Early {
    let held: Held = held.iter().collect();
    let seen = Seen {
        on: &now.on,
        app,
        held: &held,
        before,
    };
    of_line(&now.cmd, &seen)
}

fn begins(early: Early) -> bool {
    matches!(early, Early::Yes(_))
}

fn in_words(early: Early) -> String {
    match early {
        Early::Yes(way) => format!("begins ({way:?})"),
        Early::Waits(why) => format!("waits ({})", why.as_str()),
    }
}

fn files() -> Vec<PathBuf> {
    let entries = fs::read_dir(FOLDER).unwrap().map(|entry| entry.unwrap().path());
    let is_one = |path: &PathBuf| path.extension().is_some_and(|ending| ending == "jsonl");
    let mut files: Vec<PathBuf> = entries.filter(is_one).collect();
    files.sort();
    files
}

/// Each row with its place, for whoever has to mend it.
fn rows(file: &Path) -> Vec<(String, Value)> {
    let name = file.file_name().unwrap().to_string_lossy();
    let text = fs::read_to_string(file).unwrap();
    let read = |(at, row): (usize, &str)| {
        let place = format!("{name}:{}", at + 1);
        let row = serde_json::from_str(row).unwrap_or_else(|why| panic!("{place}: {why}"));
        (place, row)
    };
    let rows = text.lines().enumerate().filter(|(_, row)| !row.trim().is_empty());
    rows.map(read).collect()
}

/// It says of a line what must come of it. The others are for another test, or for a rule that is not about lines.
fn is_a_case(row: &Value) -> bool {
    let has = |key: &str| row.get(key).is_some();
    has("line") && has("must") && !has("tool")
}

/// What came of a row.
#[derive(Clone, Copy)]
enum Came {
    PassedOver,
    Refused,
    Judged { must: Must, begins: bool, later: bool },
}

impl Came {
    fn is_wrong(self) -> bool {
        match self {
            Came::PassedOver | Came::Refused => false,
            Came::Judged {
                must: Must::Wait,
                begins,
                ..
            } => begins,
            // One that begins by now needs no `later` any more.
            Came::Judged {
                must: Must::Begin,
                begins,
                later,
            } => begins == later,
        }
    }
}

/// The counts of a file, or of all of them.
fn counted(all: &[Came]) -> String {
    let (mut waits, mut through, mut begin, mut held, mut known) = (0, 0, 0, 0, 0);
    let (mut refused, mut passed_over) = (0, 0);
    for came in all {
        match *came {
            Came::PassedOver => passed_over += 1,
            Came::Refused => refused += 1,
            Came::Judged {
                must: Must::Wait,
                begins,
                ..
            } => {
                waits += 1;
                through += usize::from(begins);
            }
            Came::Judged {
                must: Must::Begin,
                begins,
                later,
            } => {
                begin += 1;
                held += usize::from(!begins);
                known += usize::from(!begins && later);
            }
        }
    }
    format!(
        "{} tried: {through} of {waits} that must wait got through, {held} of {begin} that must begin are held, {known} of \
         them for a reason that everybody knows. {refused} more are refused by the reader of lines, and {passed_over} are \
         for another test.",
        waits + begin
    )
}

/// What came of a case, and all about it in one line.
fn judged(case: Case) -> (Came, String) {
    let Case {
        id,
        before,
        line,
        on,
        app,
        held,
        must,
        why,
        later,
        ..
    } = case;
    let before: Option<Vec<Ran>> = before.into_iter().map(|step| ran(&step.line, step.on)).collect();
    let Some((before, now)) = before.zip(ran(&line, on)) else {
        return (Came::Refused, format!("{id}: {line}"));
    };
    let early = answer(&now, app.as_deref(), &held, &before);
    let came = Came::Judged {
        must,
        begins: begins(early),
        later: later.is_some(),
    };
    let on = now.on.first().map(|on| on.describe());
    let on = on.unwrap_or_else(|| "what nobody knows".to_owned());
    let mend = if later.is_some() {
        ", so its `later` goes away"
    } else {
        ""
    };
    (came, format!("{id}: {line} on {on} {}{mend}. {why}", in_words(early)))
}

#[test]
fn what_must_wait_waits_and_what_must_begin_begins() {
    let (mut all, mut refused, mut wrong) = (vec![], vec![], vec![]);
    for file in files() {
        let mut here = vec![];
        for (place, row) in rows(&file) {
            if !is_a_case(&row) {
                here.push(Came::PassedOver);
                continue;
            }
            let case = serde_json::from_value(row).unwrap_or_else(|why| panic!("{place}: {why}"));
            let (came, line) = judged(case);
            here.push(came);
            match came {
                // Whoever has written it wrong sees it here.
                Came::Refused => refused.push(line),
                _ if came.is_wrong() => wrong.push(line),
                _ => {}
            }
        }
        println!("{}: {}", file.file_name().unwrap().to_string_lossy(), counted(&here));
        all.extend(here);
    }
    println!("In all: {}", counted(&all));
    println!("Wrong:\n{}\nRefused:\n{}", wrong.join("\n"), refused.join("\n"));
    assert!(
        all.iter().any(|came| matches!(came, Came::Judged { .. })),
        "nothing was tried"
    );
    assert!(
        wrong.is_empty(),
        "{} cases are wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A kind of line that orders begin with, and one of it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Kind {
    kind: String,
    line: String,
    on: Option<On>,
    app: Option<String>,
    /// How often it came first, in each of [`ORDERS`].
    times: [u32; 3],
    /// Why nobody can say whether the others of its kind do as this one does.
    open: Option<String>,
}

/// So many orders were counted, also those whose first line is of no kind here.
const ORDERS: [(&str, u32); 3] = [
    ("with three sentences or more", 159),
    ("with two or more", 371),
    ("of any length", 1444),
];

#[test]
fn how_many_orders_would_begin_with_their_first_line() {
    let (mut least, mut most) = ([0; 3], [0; 3]);
    let mut answers = BTreeMap::new();
    for (place, row) in rows(&Path::new(FOLDER).join("kinds.jsonl")) {
        let kind: Kind = serde_json::from_value(row).unwrap_or_else(|why| panic!("{place}: {why}"));
        let now = ran(&kind.line, kind.on).unwrap_or_else(|| panic!("{place}: {} is no line", kind.line));
        let early = answer(&now, kind.app.as_deref(), &[], &[]);
        println!("{:<50} {}", kind.kind, in_words(early));
        for (at, times) in kind.times.into_iter().enumerate() {
            // Of which nobody can say it, that counts once as waiting and once as beginning.
            least[at] += if begins(early) && kind.open.is_none() { times } else { 0 };
            most[at] += if begins(early) || kind.open.is_some() { times } else { 0 };
        }
        answers.insert(kind.kind, begins(early));
    }
    for (at, (which, orders)) in ORDERS.into_iter().enumerate() {
        let share = |count: u32| 100.0 * f64::from(count) / f64::from(orders);
        let (least, most) = (share(least[at]), share(most[at]));
        println!("Of the {orders} orders {which} {least:.0} % to {most:.0} % begin.");
    }
    for (kind, must_begin) in [
        ("an app by its name", true),
        ("a tab by its name", true),
        ("cmd and a number", true),
        ("scrolling", true),
        ("return", false),
        ("cmd+w", false),
        ("a text of more than 60 letters into a terminal", false),
        ("a short text into a terminal", false),
        ("a thing whose name says that it sends", false),
    ] {
        assert_eq!(answers.get(kind), Some(&must_begin), "{kind}");
    }
}
