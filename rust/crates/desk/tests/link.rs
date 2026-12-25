//! The line between the app and the MCP server, both ends.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use infinigram_desk::link::{self, Answer, Link};
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zl-link-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn note(dir: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(dir.join("link.json")).expect("link.json");
    serde_json::from_str(&text).expect("json")
}

#[test]
fn a_request_is_answered_from_another_thread() {
    let dir = folder("ask");
    let (wake, woken) = std::sync::mpsc::channel();
    let (link, requests) = Link::start(&dir, move || {
        let _ = wake.send(());
    })
    .expect("starts");
    let app = thread::spawn(move || {
        woken.recv().expect("woken");
        let r = requests.recv().expect("request");
        assert_eq!(
            r.body,
            json!({ "tool": "read", "args": { "box": "#a" }, "client": "claude-code" })
        );
        assert_eq!(
            (r.tool(), r.client(), &r.args()["box"]),
            ("read", "claude-code", &json!("#a"))
        );
        thread::spawn(move || {
            r.reply.send(Answer {
                text: "a box\nof two lines".to_owned(),
                image: Some("aGk=".to_owned()),
                error: false,
            });
        });
        requests
    });
    let answer = link::ask(&dir, "read", &json!({ "box": "#a" }), "claude-code");
    assert_eq!(answer.text, "a box\nof two lines");
    assert_eq!(answer.image.as_deref(), Some("aGk="));
    assert!(!answer.error);

    // A request that is dropped unanswered, and then an app that stopped listening.
    let requests = app.join().expect("app");
    let dropper = thread::spawn(move || drop(requests.recv()));
    assert_eq!(
        link::ask(&dir, "read", &json!({}), ""),
        Answer::error(link::CLOSED)
    );
    dropper.join().expect("dropper");
    assert_eq!(
        link::ask(&dir, "read", &json!({}), ""),
        Answer::error(link::NO_DIAGRAM)
    );

    drop(link);
    assert!(!dir.join("link.json").exists());
    assert_eq!(
        link::ask(&dir, "read", &json!({}), ""),
        Answer::error(link::CLOSED)
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn a_broken_client_harms_nothing() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixStream;

    let dir = folder("broken");
    let (link, requests) = Link::start(&dir, || {}).expect("starts");
    let n = note(&dir);
    let (address, token) = (
        n["address"].as_str().expect("address"),
        n["token"].as_str().expect("token"),
    );
    assert_eq!(address, dir.join("link.sock").to_string_lossy());
    assert!(token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()));
    for file in ["link.json", "link.sock"] {
        let mode = std::fs::metadata(dir.join(file))
            .expect(file)
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file} is private");
    }

    // Each of these is closed without an answer, and none reaches the app.
    let closed = |sent: &[u8]| {
        let mut c = UnixStream::connect(address).expect("connects");
        c.set_read_timeout(Some(Duration::from_secs(20)))
            .expect("timeout");
        // The app may close before all of a long request is written.
        let _ = c.write_all(sent);
        let mut got = Vec::new();
        let _ = c.read_to_end(&mut got);
        assert!(got.is_empty(), "{}", String::from_utf8_lossy(&got));
    };
    closed(b"not json\n");
    closed(b"{\"token\":\"wrong\",\"tool\":\"read\"}\n");
    closed(b"{\"tool\":\"read\"}\n");
    closed(&vec![b'x'; 4_100_000]);
    drop(UnixStream::connect(address).expect("connects"));
    assert!(requests.try_recv().is_err());

    // A request that arrives in pieces still works, and missing parts are filled in.
    let mut c = UnixStream::connect(address).expect("connects");
    let line = format!("{{\"token\":\"{token}\",\"tool\":\"outline\"}}\n");
    let (a, b) = line.split_at(20);
    c.write_all(a.as_bytes()).expect("write");
    thread::sleep(Duration::from_millis(20));
    c.write_all(b.as_bytes()).expect("write");
    let r = requests
        .recv_timeout(Duration::from_secs(5))
        .expect("request");
    assert_eq!(
        r.body,
        json!({ "tool": "outline", "args": {}, "client": "" })
    );
    r.reply.send(Answer::error("no"));
    let mut got = String::new();
    c.read_to_string(&mut got).expect("read");
    assert_eq!(got, "{\"text\":\"no\",\"error\":true}\n");

    // Starting again takes over, and ending the first leaves the second alone.
    let (second, _requests) = Link::start(&dir, || {}).expect("starts again");
    drop(link);
    assert!(dir.join("link.json").exists() && dir.join("link.sock").exists());
    drop(second);
    assert!(!dir.join("link.json").exists() && !dir.join("link.sock").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Today's `server.cjs` against this end of the line. Skipped where it has not been built or there is no Node.js.
#[cfg(target_os = "linux")]
#[test]
fn the_typescript_server_can_talk_to_it() {
    use std::process::{Command, Stdio};

    let server = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../dist-electron/server.cjs"
    );
    let node = Command::new("node").arg("--version").output();
    if node.is_err() || !std::path::Path::new(server).is_file() {
        eprintln!("skipped: needs node and {server}");
        return;
    }
    let home = folder("node");
    let (_link, requests) = Link::start(&home.join("Infinigram"), || {}).expect("starts");
    let mut child = Command::new("node")
        .arg(server)
        .env("XDG_CONFIG_HOME", &home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("runs");
    let mut to = child.stdin.take().expect("stdin");
    writeln!(
        to,
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"picture","arguments":{{}}}}}}"#
    )
    .expect("write");
    let r = requests
        .recv_timeout(Duration::from_secs(20))
        .expect("request");
    assert_eq!(r.tool(), "picture");
    r.reply.send(Answer {
        text: "Orders 😀".to_owned(),
        image: Some("aGk=".to_owned()),
        error: false,
    });
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().expect("stdout")),
        &mut line,
    )
    .expect("read");
    let got: Value = serde_json::from_str(&line).expect("json");
    assert_eq!(got["result"]["content"][0]["text"], "Orders 😀");
    assert_eq!(got["result"]["content"][1]["data"], "aGk=");
    drop(to);
    child.wait().expect("ends");
    let _ = std::fs::remove_dir_all(home);
}
