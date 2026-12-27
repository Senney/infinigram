//! The MCP server, with a pretend app behind the line. `mcp.mjs` beside this compares it with today's server.

use std::io::{BufRead, BufReader, PipeWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
use std::{env, fs, io, process, thread};

use infinigram_core::propose::{self, Edit};
use infinigram_desk::link::{self, Answer, Link, Request};
use infinigram_desk::{connect, mcp};
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("zl-mcp-{}-{name}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("folder");
    dir
}

/// The server on its own thread, spoken to line by line.
struct Client {
    to: PipeWriter,
    from: Receiver<Value>,
}

impl Client {
    fn new(settings: &Path) -> Self {
        let (input, to) = io::pipe().expect("pipe");
        let (out, output) = io::pipe().expect("pipe");
        let config = mcp::Config {
            settings: settings.to_owned(),
            version: "1.2.3".to_owned(),
        };
        thread::spawn(move || mcp::serve(config, BufReader::new(input), output));
        let (send, from) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = send.send(serde_json::from_str(&line).expect("one message to a line"));
            }
        });
        Self { to, from }
    }

    fn send(&mut self, line: &str) {
        writeln!(self.to, "{line}").expect("write");
    }

    fn next(&self) -> Value {
        self.from
            .recv_timeout(Duration::from_secs(10))
            .expect("an answer")
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the values are written where they are passed"
    )]
    fn call(&mut self, method: &str, params: Value) -> Value {
        self.send(
            &json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string(),
        );
        self.next()
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the values are written where they are passed"
    )]
    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let response = self.call("tools/call", json!({ "name": name, "arguments": args }));
        let result = &response["result"];
        (
            result["content"][0]["text"]
                .as_str()
                .expect("text")
                .to_owned(),
            result["isError"] == true,
        )
    }
}

/// Answers each request with its own words, and hands them on to be looked at.
fn pretend(dir: &Path) -> (Link, Receiver<Value>) {
    let (link, requests) = Link::start(dir, || {}).expect("starts");
    let (seen, bodies) = mpsc::channel();
    thread::spawn(move || {
        let mut held: Vec<Request> = Vec::new();
        for request in requests {
            let _ = seen.send(request.body.clone());
            match request.args()["box"].as_str() {
                Some("later") => held.push(request),
                Some("bad") => request
                    .reply
                    .send(Answer::error("There is no box called bad.")),
                _ => {
                    let image = (request.tool() == "picture").then(|| "aGk=".to_owned());
                    let text = format!("answer to {}", request.tool());
                    request.reply.send(Answer {
                        text,
                        image,
                        error: false,
                    });
                }
            }
        }
    });
    (link, bodies)
}

#[test]
fn an_older_app_connects_and_calls() {
    let dir = folder("legacy");
    let (link, bodies) = pretend(&dir);
    let mut client = Client::new(&dir);

    let hello = client.call(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-ai", "version": "1" } }),
    );
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(hello["result"]["serverInfo"]["version"], "1.2.3");
    assert_eq!(hello["result"]["instructions"], mcp::INSTRUCTIONS);
    client.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    client.send("not json");
    assert_eq!(client.call("ping", json!({}))["result"], json!({}));

    let list = client.call("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(
        names,
        [
            "outline",
            "find",
            "read",
            "picture",
            "show",
            "suggest_changes",
            "suggestion_status",
            "export_html"
        ]
    );

    let picture = client.call("tools/call", json!({ "name": "picture" }));
    assert_eq!(
        picture["result"]["content"],
        json!([{ "type": "text", "text": "answer to picture" }, { "type": "image", "data": "aGk=", "mimeType": "image/png" }])
    );
    assert_eq!(
        bodies.recv().expect("sent")["client"],
        json!("claude-ai"),
        "the name given at the start"
    );

    let (text, error) = client.tool("read", json!({ "box": "bad", "unknown": 1 }));
    assert!(error && text == "There is no box called bad.");
    assert_eq!(
        bodies.recv().expect("sent")["args"],
        json!({ "box": "bad" })
    );

    // Keys arrive in any order and go on in the order of the schema, which is what the app lists them in.
    let change = json!({ "color": "red", "icon": "x", "type": "Table", "extra": 1, "name": "n", "box": "#a", "do": "set" });
    let (_, error) = client.tool(
        "suggest_changes",
        json!({ "changes": [change], "summary": "s" }),
    );
    assert!(!error);
    let body = bodies.recv().expect("sent");
    assert_eq!(
        body["args"].to_string(),
        r##"{"summary":"s","changes":[{"do":"set","box":"#a","name":"n","type":"Table","icon":"x","color":"red"}]}"##
    );
    let edits = propose::parse_edits(&body["args"]["changes"]).expect("the app can read them");
    assert!(
        matches!(&edits[0], Edit::Set { given, .. } if given == &["name", "type", "icon", "color"])
    );

    for (name, args, why) in [
        (
            "outline",
            json!({ "depth": 7 }),
            "depth: Too big: expected number to be <=6",
        ),
        (
            "outline",
            json!({ "depth": 1.5 }),
            "depth: Invalid input: expected int, received number",
        ),
        (
            "find",
            json!({}),
            "text: Invalid input: expected string, received undefined",
        ),
        (
            "read",
            json!({ "box": "x".repeat(2001) }),
            "box: Too big: expected string to have <=2000 characters",
        ),
        (
            "suggest_changes",
            json!({ "summary": "s", "changes": [] }),
            "changes: Too small: expected array to have >=1 items",
        ),
        (
            "suggest_changes",
            json!({ "summary": "s", "changes": [{ "do": "add", "in": "a", "name": "" }] }),
            "changes.0.name: Too small: expected string to have >=1 characters",
        ),
        (
            "suggest_changes",
            json!({ "summary": "s", "changes": [{ "do": "connect", "from": "a", "to": "b", "path": [{ "x": 1 }] }] }),
            "changes.0.path.0: Invalid input",
        ),
    ] {
        let (text, error) = client.tool(name, args);
        assert!(error);
        assert_eq!(
            text,
            format!("Input validation error: Invalid arguments for tool {name}: {why}")
        );
    }
    // Lengths are counted in characters, not in bytes.
    assert!(
        !client
            .tool("read", json!({ "box": "\u{1f600}".repeat(1001) }))
            .1
    );
    bodies.recv().expect("sent");
    assert!(
        bodies.try_recv().is_err(),
        "nothing refused reached the app"
    );

    assert_eq!(
        client.call("tools/call", json!({ "name": "nope" }))["error"]["message"],
        "Tool nope not found"
    );
    assert_eq!(
        client.call("resources/list", json!({}))["error"]["code"],
        -32601
    );

    drop(link);
    let (text, error) = client.tool("outline", json!({}));
    assert!(error && text == link::CLOSED);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_newer_app_needs_no_start() {
    let dir = folder("modern");
    let (_link, bodies) = pretend(&dir);
    let mut client = Client::new(&dir);
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });

    let found = client.call("server/discover", json!({ "_meta": meta }));
    assert_eq!(found["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(found["result"]["instructions"], mcp::INSTRUCTIONS);
    let list = client.call("tools/list", json!({ "_meta": meta }));
    assert_eq!(
        (&list["result"]["resultType"], &list["result"]["ttlMs"]),
        (&json!("complete"), &json!(0))
    );
    let response = client.call("tools/call", json!({ "_meta": meta, "name": "outline" }));
    assert_eq!(
        response["result"]["content"][0]["text"], "answer to outline",
        "{response}"
    );
    assert_eq!(bodies.recv().expect("sent")["client"], "claude-code");
    assert_eq!(client.call("ping", json!({}))["error"]["code"], -32601);
    assert_eq!(
        client.call("tools/list", json!({}))["error"]["code"],
        -32602
    );

    // A call that is waiting does not hold up others, and once cancelled it is not answered.
    client.send(&json!({ "jsonrpc": "2.0", "id": "slow", "method": "tools/call", "params": { "_meta": meta, "name": "read", "arguments": { "box": "later" } } }).to_string());
    assert_eq!(
        bodies.recv().expect("sent")["args"],
        json!({ "box": "later" })
    );
    client.send(
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"slow"}}"#,
    );
    let response = client.call("tools/call", json!({ "_meta": meta, "name": "outline" }));
    assert_eq!(response["id"], 7);
    assert!(
        client
            .from
            .recv_timeout(Duration::from_millis(100))
            .is_err()
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_copy_in_the_settings_folder_talks_to_that_app() {
    let dir = folder("own");
    fs::create_dir_all(dir.join("mcp")).expect("folder");
    let program = dir.join("mcp").join("infinigram");
    assert_ne!(mcp::settings_for(&program), dir);
    fs::write(dir.join("session.json"), "{}").expect("write");
    assert_eq!(mcp::settings_for(&program), dir);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn what_the_setup_window_hands_over() {
    let dir = folder("setup");
    let setup = connect::prepare(&dir, "1.2.3").expect("prepares");
    // A test program is not installed, so a copy is named.
    assert!(setup.program.starts_with(dir.join("mcp")) && setup.program.is_file());
    assert_eq!(
        setup.command,
        format!(
            "claude mcp add --scope user {} -- \"{}\" mcp",
            connect::SERVER,
            setup.program.display()
        )
    );
    let config: Value = serde_json::from_str(&setup.config).expect("json");
    assert_eq!(
        config["mcpServers"][connect::SERVER]["args"],
        json!(["mcp"])
    );

    let manifest = connect::manifest(&setup.program, "1.2.3");
    assert_eq!(manifest["version"], "1.2.3");
    assert_eq!(manifest["name"], connect::SERVER);
    assert_eq!(
        manifest["server"]["mcp_config"]["command"],
        setup.program.to_string_lossy().as_ref()
    );
    assert_eq!(manifest["tools"].as_array().map(Vec::len), Some(8));
    let bytes = fs::read(&setup.extension).expect("the extension");
    assert_eq!(bytes, connect::extension(&setup.program, "1.2.3"));
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let _ = fs::remove_dir_all(dir);
}
