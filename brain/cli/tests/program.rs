//! The program as whoever starts it meets it.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use dardo_http::testing::{Answer, StubServer};
use tempfile::TempDir;

/// The program in a home of its own, with no settings and no keys.
fn dardo(home: &TempDir, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dardo"));
    command
        .args(args)
        .env_clear()
        .env("HOME", home.path())
        .current_dir(home.path());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn ran(args: &[&str]) -> (i32, String, String) {
    let home = tempfile::tempdir().unwrap();
    let Output { status, stdout, stderr } = dardo(&home, args).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.code().unwrap(), text(stdout), text(stderr))
}

/// It listens; also what it said first.
fn started(command: &mut Command) -> (Child, String) {
    let mut brain = command.spawn().unwrap();
    let mut output = BufReader::new(brain.stdout.take().unwrap());
    let mut said = String::new();
    while !said.contains("brain listening on ws://127.0.0.1:") {
        assert_ne!(output.read_line(&mut said).unwrap(), 0, "it ended: {said}");
    }
    (brain, said)
}

/// However long that takes on a busy computer. Cargo names a test that waits
/// for what never comes.
fn ended(brain: &mut Child) -> Option<i32> {
    brain.wait().unwrap().code()
}

#[test]
fn a_mistake_in_the_command_is_not_a_failure_of_the_program() {
    assert_eq!(ran(&["--version"]).1, format!("dardo {}\n", env!("CARGO_PKG_VERSION")));
    let (code, _, why) = ran(&["serve", "--pointer", "x"]);
    assert_eq!(
        (code, &why[..]),
        (2, "error: there is no option --pointer: see dardo --help\n")
    );
    let (code, _, why) = ran(&["serve", "--port", "0", "--stt-language", "klingon"]);
    assert_eq!(code, 2);
    assert!(why.starts_with("error: unknown language \"klingon\""), "{why}");
}

#[cfg(feature = "speech-models")]
#[test]
fn it_says_which_speech_models_are_here() {
    let (code, models, _) = ran(&["speech-model"]);
    assert_eq!(code, 0);
    let first = "cohere:transcribe-2-nano   481 MB  not here  understands best, in 14 languages\n";
    assert!(models.starts_with(first), "{models}");
    assert!(
        models.lines().count() > 1 && models.lines().all(|line| line.contains("  not here  ")),
        "{models}"
    );
}

#[test]
fn a_taken_port_is_said() {
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let (code, _, why) = ran(&["serve", "--port", &port, "--provider", "openai:m"]);
    assert_eq!(code, 2);
    assert!(why.contains("is already in use"), "{why}");
}

const SERVE: [&str; 5] = ["serve", "--port", "0", "--provider", "openai:m"];

fn goes_on(brain: &mut Child) -> bool {
    std::thread::sleep(Duration::from_millis(50));
    brain.try_wait().unwrap().is_none()
}

fn tell(brain: &Child, signal: &str) {
    let told = Command::new("kill").args([signal, &brain.id().to_string()]).status();
    assert!(told.unwrap().success());
}

/// By another program, or with the terminal that it runs in.
#[test]
fn a_brain_goes_on_until_it_is_told_to_end() {
    for signal in ["-TERM", "-HUP"] {
        let home = tempfile::tempdir().unwrap();
        let (mut brain, said) = started(&mut dardo(&home, &SERVE));
        assert!(said.contains("(provider=openai:m decider=local)"), "{said}");
        assert!(goes_on(&mut brain));
        tell(&brain, signal);
        assert_eq!(ended(&mut brain), Some(0), "{signal}");
        let mut why = String::new();
        brain.stderr.take().unwrap().read_to_string(&mut why).unwrap();
        assert_eq!(why, "");
        let left = home.path().join(".dardo").read_dir().unwrap();
        assert_eq!(left.count(), 0, "nothing says that a brain is there");
    }
}

/// It starts a program as `nohup` does.
#[test]
fn a_brain_that_is_to_outlive_its_terminal_goes_on_without_it() {
    let home = tempfile::tempdir().unwrap();
    let deaf = r#"trap "" HUP; exec "$0" "$@""#;
    let mut command = Command::new("/bin/sh");
    let command = command.args(["-c", deaf, env!("CARGO_BIN_EXE_dardo")]).args(SERVE);
    let command = command.env_clear().env("HOME", home.path()).stdin(Stdio::null());
    let (mut brain, _) = started(command.stdout(Stdio::piped()).stderr(Stdio::null()));
    tell(&brain, "-HUP");
    assert!(goes_on(&mut brain));
    tell(&brain, "-TERM");
    assert_eq!(ended(&mut brain), Some(0));
}

#[test]
fn whoever_was_chosen_in_the_terminal_thinks_for_every_brain_after_that() {
    let home = tempfile::tempdir().unwrap();
    let mut choose = dardo(&home, &["use", "openai:m"]);
    let said = String::from_utf8(choose.env("OPENAI_API_KEY", "x").output().unwrap().stdout).unwrap();
    assert!(said.starts_with("From now on openai:m thinks for Dardo.\n"), "{said}");
    let (mut brain, said) = started(&mut dardo(&home, &["serve", "--port", "0"]));
    assert!(said.contains("(provider=openai:m decider=local)"), "{said}");
    tell(&brain, "-TERM");
    assert_eq!(ended(&mut brain), Some(0));
}

#[test]
fn a_key_that_nobody_takes_is_not_said_again() {
    let home = tempfile::tempdir().unwrap();
    let refuses = StubServer::start([Answer::status(401, r#"{"error": "gsk-typed-1234 is no key"}"#)]);
    let mut command = dardo(&home, &["key", "groq"]);
    command
        .env("DARDO_GROQ_BASE_URL", refuses.url("/v1"))
        .stdin(Stdio::piped());
    let mut program = command.spawn().unwrap();
    writeln!(program.stdin.take().unwrap(), "gsk-typed-1234").unwrap();
    let Output { status, stderr, .. } = program.wait_with_output().unwrap();
    let why = String::from_utf8(stderr).unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(
        why.starts_with("error: Groq does not take this key, so it is not saved ("),
        "{why}"
    );
    assert!(!why.contains("gsk-typed"), "{why}");
}

/// Letters alone, so nobody could know by its shape what it is.
#[test]
fn a_key_of_the_environment_is_not_said_again_either() {
    let key = "nightferrytotheislands";
    let home = tempfile::tempdir().unwrap();
    let body = format!(r#"{{"error": "{key} is no key"}}"#);
    let refuses = StubServer::start([Answer::status(401, body)]);
    let mut command = dardo(&home, &["models", "groq"]);
    command
        .env("GROQ_API_KEY", key)
        .env("DARDO_GROQ_BASE_URL", refuses.url("/v1"));
    let Output { status, stderr, .. } = command.output().unwrap();
    assert_eq!(status.code(), Some(1));
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "error: Groq wants a key, or another one than it got: dardo key groq (HTTP 401 from 127.0.0.1: [redacted] is \
         no key)\n"
    );
}

#[test]
fn another_agent_gets_its_answers_over_stdio() {
    let home = tempfile::tempdir().unwrap();
    let mut mcp = dardo(&home, &["mcp"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut input = mcp.stdin.take().unwrap();
    writeln!(input, r#"{{"jsonrpc": "2.0", "id": 1, "method": "ping"}}"#).unwrap();
    let mut answer = String::new();
    BufReader::new(mcp.stdout.take().unwrap())
        .read_line(&mut answer)
        .unwrap();
    assert_eq!(answer, "{\"id\":1,\"jsonrpc\":\"2.0\",\"result\":{}}\n");
    drop(input);
    assert_eq!(ended(&mut mcp), Some(0));
}
