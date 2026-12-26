//! What AI apps ask of the running app, through the real private line and the real `infinigram mcp`: the parts of
//! the TypeScript app's `test/mcp.mjs` that need the files, the pictures and the window.

mod shell_support;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command as Program, Stdio};
use std::time::Duration;
use std::{fs, thread};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use std::sync::mpsc;

use infinigram_app::shell::{Event, page};
use infinigram_app::ui::Ask;
use infinigram_desk::connect::Setup;
use infinigram_desk::link::{self, Answer};
use serde_json::{Value, json};
use shell_support::{Folder, Run};

/// The sample open, with the line to AI apps.
fn open(dir: &Folder) -> Run {
    let mut run = Run::start(dir);
    run.click("Sample shop Explore a finished example");
    run.app.start_services();
    run
}

/// Asks on another thread, as an AI app does from another program.
#[track_caller]
fn ask(run: &mut Run, dir: &Folder, tool: &'static str, args: Value) -> Answer {
    let data = dir.join("data");
    let asked = thread::spawn(move || link::ask(&data, tool, &args, "claude-code"));
    run.until(tool, |_| asked.is_finished());
    asked.join().expect("the asking thread ends")
}

#[test]
fn reads_sees_and_moves_the_view_without_changing_anything() {
    let dir = Folder::new();
    let mut run = open(&dir);
    let before = run.app.editor().store().real().to_json();

    let outline = ask(&mut run, &dir, "outline", json!({}));
    assert!(
        !outline.error && outline.text.contains("Orders service"),
        "{}",
        outline.text
    );
    let none = ask(&mut run, &dir, "read", json!({ "box": "Nowhere" }));
    assert!(
        none.error && none.text.contains("no box called"),
        "{}",
        none.text
    );
    let picture = ask(&mut run, &dir, "picture", json!({ "box": "#orders" }));
    let png = STANDARD
        .decode(picture.image.expect(&picture.text))
        .expect("the picture is Base64");
    assert_eq!(&png[1..4], b"PNG");

    let cam = run.app.editor().view().camera;
    let shown = ask(&mut run, &dir, "show", json!({ "box": "#pay" }));
    assert!(!shown.error, "{}", shown.text);
    assert_ne!(run.app.editor().view().camera, cam);
    assert_eq!(run.app.editor().store().real().to_json(), before);
    assert!(!run.app.files().document().is_dirty());
}

#[test]
fn exports_a_web_page_and_refuses_to_write_anything_else() {
    if page::PARTS.is_none() {
        return;
    }
    let dir = Folder::new();
    let mut run = open(&dir);
    let saved = ask(&mut run, &dir, "export_html", json!({}));
    let first = dir.join("Online shop.html");
    assert!(
        !saved.error
            && saved
                .text
                .contains(first.to_str().expect("the folder is UTF-8")),
        "{}",
        saved.text
    );
    assert!(
        run.has("Claude Code saved this diagram as"),
        "{:?}",
        run.names()
    );
    assert!(
        fs::read_to_string(&first)
            .expect("the page was saved")
            .starts_with("<!doctype html>")
    );

    let named = dir.join("named.html");
    let path = json!({ "path": named });
    assert!(!ask(&mut run, &dir, "export_html", path.clone()).error);
    let taken = ask(&mut run, &dir, "export_html", path);
    assert!(
        taken.error && taken.text.contains("already exists"),
        "{}",
        taken.text
    );
    let again = json!({ "path": named, "replace": true });
    assert!(!ask(&mut run, &dir, "export_html", again).error);
    let script = dir.join("run.bat");
    let refused = ask(&mut run, &dir, "export_html", json!({ "path": script }));
    assert!(refused.error && !script.exists(), "{}", refused.text);
}

#[test]
fn a_suggestion_waits_for_the_person_and_tells_what_they_chose() {
    let dir = Folder::new();
    let mut run = open(&dir);
    let before = run.app.editor().store().real().to_json();
    let changes = json!({
        "summary": "Caches prices.",
        "changes": [{ "do": "add", "in": "#orders", "name": "Price cache", "type": "Cache", "near": "#checkout" }],
    });
    let sent = ask(&mut run, &dir, "suggest_changes", changes.clone());
    assert!(
        !sent.error && sent.text.contains("has to accept"),
        "{}",
        sent.text
    );
    assert!(run.has("Claude Code suggests changes"), "{:?}", run.names());
    assert!(
        ask(&mut run, &dir, "suggestion_status", json!({}))
            .text
            .contains("waiting")
    );
    // Reading still gives the diagram as it is, and so does the recovery copy.
    let outline = ask(&mut run, &dir, "outline", json!({}));
    assert!(!outline.text.contains("Price cache"));
    assert_eq!(run.app.editor().store().real().to_json(), before);

    let data = dir.join("data");
    let waiting = thread::spawn(move || {
        link::ask(
            &data,
            "suggestion_status",
            &json!({ "wait_seconds": 20 }),
            "claude-code",
        )
    });
    for _ in 0..5 {
        run.wait(50.0);
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!waiting.is_finished(), "it did not wait");
    run.click("Accept");
    run.until("told", |_| waiting.is_finished());
    let answer = waiting.join().expect("the asking thread ends");
    assert!(answer.text.contains("was accepted"), "{}", answer.text);
    assert!(
        run.app
            .editor()
            .store()
            .real()
            .to_json()
            .contains("Price cache")
    );
    assert!(run.app.files().document().is_dirty());

    let sent = ask(&mut run, &dir, "suggest_changes", changes);
    assert!(!sent.error, "{}", sent.text);
    run.click("Reject");
    let told = ask(&mut run, &dir, "suggestion_status", json!({}));
    assert!(told.text.contains("was rejected"), "{}", told.text);
}

#[test]
fn ai_apps_get_nothing_while_they_are_not_let_in() {
    let dir = Folder::new();
    let mut run = open(&dir);
    assert!(run.app.facts().claude.allowed);
    run.app.ask(Ask::AllowAi(false), run.now);
    assert!(!run.app.facts().claude.allowed);
    let data = dir.join("data");
    let no = link::ask(&data, "outline", &json!({}), "claude-code");
    assert!(no.error && !no.text.contains("Orders"), "{}", no.text);
    run.app.ask(Ask::AllowAi(true), run.now);
    assert!(!ask(&mut run, &dir, "outline", json!({})).error);
}

#[test]
fn a_mac_app_without_its_window_has_no_diagram_open() {
    let dir = Folder::new();
    let mut config = shell_support::config(&dir);
    config.mac = true;
    let mut run = Run::with(config);
    run.click("Sample shop Explore a finished example");
    run.app.start_services();
    run.tell(Event::CloseRequested);
    assert!(!run.app.window_open());
    let no = ask(&mut run, &dir, "outline", json!({}));
    assert!(no.error && no.text == link::NO_DIAGRAM, "{}", no.text);
}

#[test]
fn the_extension_is_handed_to_claude_desktop_or_shown() {
    let dir = Folder::new();
    let mut run = open(&dir);
    run.app.ask(Ask::Extension { show: false }, run.now);
    run.settle();
    assert!(run.has("not ready yet"), "{:?}", run.names());
    let extension = dir.join("infinigram.mcpb");
    run.tell(Event::Connected(Setup {
        program: dir.join("infinigram"),
        command: "claude mcp add infinigram".into(),
        config: String::new(),
        extension: extension.clone(),
    }));
    assert_eq!(run.app.facts().claude.command, "claude mcp add infinigram");
    run.app.ask(Ask::Extension { show: false }, run.now);
    run.app.ask(Ask::Extension { show: true }, run.now);
    assert_eq!(run.host().opened, [extension.as_path()]);
    assert_eq!(run.host().shown, [extension.as_path()]);
    run.tell(Event::NotOpened(extension));
    assert!(run.has("Claude Desktop did not open."), "{:?}", run.names());
}

/// The program itself, as an AI app starts it.
struct Server {
    child: Child,
    said: mpsc::Receiver<Value>,
}

impl Server {
    fn start(data: &Path) -> Self {
        let mut child = Program::new(env!("CARGO_BIN_EXE_infinigram"))
            .arg("mcp")
            .arg(format!("--user-data-dir={}", data.display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the server starts");
        let out = BufReader::new(child.stdout.take().expect("the output is piped"));
        let (send, said) = mpsc::channel();
        thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = send.send(serde_json::from_str(&line).unwrap_or(Value::Null));
            }
        });
        Self { child, said }
    }

    fn send(&mut self, message: &Value) {
        let input = self.child.stdin.as_mut().expect("the input is piped");
        writeln!(input, "{message}").expect("the server reads its input");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn the_programs_mcp_server_reaches_the_app() {
    let dir = Folder::new();
    let mut run = open(&dir);
    let mut server = Server::start(&dir.join("data"));
    server.send(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-code", "version": "1" } },
    }));
    server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    server.send(&json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "outline", "arguments": {} },
    }));
    let mut answer = None;
    run.until("an answer", |_| {
        answer = answer
            .take()
            .or_else(|| server.said.try_iter().find(|v| v["id"] == 2));
        answer.is_some()
    });
    let text = answer.expect("the server answered")["result"]["content"][0]["text"].to_string();
    assert!(text.contains("Orders service"), "{text}");
}
