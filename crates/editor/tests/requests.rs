//! Requests from AI apps, suggested changes, and the clipboard.

mod common;

use common::App;
use infinigram_core::model::Diagram;
use infinigram_core::store::Changes;
use infinigram_editor::{Answer, Command, Effect, Reply};
use serde_json::{Value, json};

fn shop() -> App {
    let mut app = App::new(common::sample(), 1280.0, 800.0);
    app.drain();
    app
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
fn ask(app: &mut App, tool: &str, args: Value) -> Reply {
    let request = json!({"tool": tool, "args": args, "client": "claude-code"});
    let reply = app.editor.answer(&request, app.time);
    app.drain();
    reply
}

fn now(app: &mut App, tool: &str, args: Value) -> Answer {
    match ask(app, tool, args) {
        Reply::Now(answer) => answer,
        other => panic!("{tool}: {other:?}"),
    }
}

fn answered(app: &App) -> Vec<(u64, String)> {
    app.effects
        .iter()
        .filter_map(|e| match e {
            Effect::Answer { ticket, answer } => Some((*ticket, answer.text.clone())),
            _ => None,
        })
        .collect()
}

fn rename_stripe(name: &str) -> Value {
    json!({"changes": [{"do": "set", "box": "#stripe", "name": name}], "summary": "A better name"})
}

#[test]
fn every_request_is_answered_as_the_app_does() {
    let mut app = shop();
    let outline = now(&mut app, "outline", json!({"depth": 1}));
    assert!(!outline.error && outline.text.contains("Orders service"));
    assert!(
        now(&mut app, "find", json!({"text": "ledger"}))
            .text
            .contains("StockLedger")
    );
    assert!(
        now(&mut app, "read", json!({"box": "#pay"}))
            .text
            .contains("Payments service")
    );
    assert!(now(&mut app, "read", json!({"box": "#nothing"})).error);
    let unknown = now(&mut app, "dance", json!({}));
    assert_eq!(
        unknown.to_value(),
        json!({"text": "This version of the app does not know that request. Update the app or the MCP server.",
               "error": true})
    );
    assert_eq!(
        now(&mut app, "suggestion_status", json!({})).text,
        "Nothing has been suggested since the app was opened."
    );

    let shown = now(&mut app, "show", json!({"box": "#pay"}));
    assert!(
        shown.text.starts_with("The app now shows "),
        "{}",
        shown.text
    );
    app.wait(3000.0);
    assert_eq!(
        app.editor
            .breadcrumbs()
            .last()
            .expect("the way has at least the whole diagram")
            .label,
        "Payments service"
    );

    let Reply::Picture(job) = ask(&mut app, "picture", json!({"box": "#orders"})) else {
        panic!("no picture");
    };
    let answer = job.answer("cG5n".into());
    assert_eq!(answer.image.as_deref(), Some("cG5n"));
    assert_eq!(answer.text, "Online shop / Orders service.");

    let Reply::Export(job) = ask(
        &mut app,
        "export_html",
        json!({"path": " /tmp/x.html ", "replace": true}),
    ) else {
        panic!("no export");
    };
    assert_eq!(
        (job.who.as_str(), job.path.as_str(), job.replace),
        ("Claude Code", "/tmp/x.html", true)
    );
    let done = app.editor.exported(&job, Ok("/tmp/x.html"));
    app.drain();
    assert_eq!(
        done.text,
        "Saved the whole diagram as /tmp/x.html. It opens in any browser, offline, and cannot be edited."
    );
    assert_eq!(
        app.notices,
        ["Claude Code saved this diagram as /tmp/x.html"]
    );
    assert!(app.editor.exported(&job, Err("No such folder.")).error);

    app.editor.set_dialog_open(true);
    assert!(now(&mut app, "show", json!({})).error);
}

#[test]
fn a_suggestion_waits_for_the_person_and_tells_who_asked() {
    let mut app = shop();
    let was = app.editor.to_json();
    assert!(now(&mut app, "suggest_changes", json!({"changes": []})).error);
    let first = now(&mut app, "suggest_changes", rename_stripe("Payments"));
    assert!(
        first
            .text
            .starts_with("Suggestion 1 is now shown in the app."),
        "{}",
        first.text
    );
    // Shown, but the diagram has not changed.
    assert_eq!(app.editor.to_json(), was);
    let bar = app.editor.review_bar().expect("a suggestion is waiting");
    assert_eq!(bar.title, "Claude Code suggests changes");
    assert_eq!(
        (bar.why.as_str(), bar.count.as_str()),
        ("A better name", "1 change")
    );
    assert!(bar.shown && !bar.next);
    assert!(!bar.lines[0].contains('#'));
    // Another one has to say that it takes its place.
    assert!(now(&mut app, "suggest_changes", rename_stripe("Cards")).error);

    // While it is shown, nothing can be selected or edited.
    app.select(&["stripe"]);
    assert_eq!(app.selected(), [] as [std::string::String; 0]);
    app.run(Command::SetDiagramName("Mine".into()));
    assert!(
        app.notices
            .last()
            .expect("something was said")
            .contains("press Hide")
    );
    assert_eq!(app.editor.to_json(), was);

    // Asked to wait, the answer comes when the person decides.
    let Reply::Later(ticket) = ask(&mut app, "suggestion_status", json!({"wait_seconds": 30}))
    else {
        panic!("answered at once");
    };
    assert!(app.editor.next_wake().is_some());
    app.wait(1000.0);
    assert_eq!(answered(&app), [] as [(u64, std::string::String); 0]);
    app.run(Command::Accept);
    assert_eq!(
        answered(&app),
        [(
            ticket,
            "Suggestion 1 was accepted. The diagram now has those changes.".to_owned()
        )]
    );
    assert!(app.editor.review_bar().is_none());
    assert_eq!(app.editor.diagram()[app.box_of("stripe")].name, "Payments");
    app.run(Command::Undo);
    assert_eq!(app.editor.to_json(), was);

    // Or when the time is up.
    now(&mut app, "suggest_changes", rename_stripe("Cards"));
    let Reply::Later(ticket) = ask(&mut app, "suggestion_status", json!({"wait_seconds": 2}))
    else {
        panic!("answered at once");
    };
    app.wait(2100.0);
    assert_eq!(
        answered(&app)[1],
        (
            ticket,
            "Suggestion 2 is waiting for the person to accept or reject it in the app. The diagram has not changed."
                .to_owned()
        )
    );
    app.run(Command::Reject);
    assert!(
        now(&mut app, "suggestion_status", json!({}))
            .text
            .contains("was rejected")
    );

    // Opening another diagram drops it.
    now(&mut app, "suggest_changes", rename_stripe("Cards"));
    app.editor.open(Diagram::blank(), Changes::Saved);
    app.drain();
    assert!(
        now(&mut app, "suggestion_status", json!({}))
            .text
            .ends_with("Another diagram was opened.")
    );
}

#[test]
fn a_suggestion_is_worked_out_again_after_the_person_edits() {
    let mut app = shop();
    now(&mut app, "suggest_changes", rename_stripe("Cards"));
    app.run(Command::HideSuggestion);
    assert!(
        !app.editor
            .review_bar()
            .expect("a suggestion is waiting")
            .shown
    );
    app.select(&["stripe"]);
    app.run(Command::SetDescription("Mine".into()));
    app.run(Command::ShowSuggestion);
    assert!(
        app.editor
            .review_bar()
            .expect("a suggestion is waiting")
            .shown
    );
    app.run(Command::Accept);
    let stripe = &app.editor.diagram()[app.box_of("stripe")];
    assert_eq!(
        (stripe.name.as_str(), stripe.description.as_str()),
        ("Cards", "Mine")
    );

    // What it was about is gone: it is dropped, with the reason.
    now(&mut app, "suggest_changes", rename_stripe("Cards again"));
    app.run(Command::HideSuggestion);
    app.select(&["stripe"]);
    app.run(Command::Delete);
    app.run(Command::Accept);
    assert!(app.editor.review_bar().is_none());
    assert!(
        now(&mut app, "suggestion_status", json!({}))
            .text
            .contains("is gone")
    );
}

#[test]
fn copying_and_pasting_work_between_windows() {
    let mut from = shop();
    from.select(&["orders", "stripe"]);
    from.command('c');
    let clip = from.copied.clone().expect("something was copied");
    assert!(
        clip.starts_with("{\"zoomDiagramClip\":{\"boxes\":["),
        "{clip:.80}"
    );
    let mut to = App::new(Diagram::blank(), 1280.0, 800.0);
    to.editor.paste_text(&clip);
    to.drain();
    assert_eq!(to.editor.store().selected().len(), 2);
    let diagram = to.editor.diagram();
    assert!(diagram.len() > 10);
    assert_ne!(diagram.edges(), []);
    // New ids, so that pasting twice gives two of everything.
    assert!(diagram.find("orders").is_none());
    let len = diagram.len();
    to.editor.paste_text(&clip);
    assert_eq!(to.editor.diagram().len(), 2 * len - 1);

    // What the app of today writes.
    let theirs = r#"{"zoomDiagramClip":{"boxes":[{"id":"a","kind":"service","name":"A","desc":"","code":"",
        "x":-80,"y":-60,"w":160,"h":120,"kids":[]}],"edges":[],"assets":{}}}"#;
    to.editor.paste_text(theirs);
    let n = to.editor.store().selected()[0];
    assert_eq!(to.editor.diagram()[n].name, "A");
    let before = to.editor.to_json();
    to.editor.paste_text("{\"zoomDiagramClip\":7}");
    to.drain();
    assert_eq!(to.editor.to_json(), before);
    assert_eq!(to.notices, ["That copied content could not be pasted."]);
}

#[test]
fn plain_text_becomes_a_text_box() {
    let mut app = App::new(Diagram::blank(), 800.0, 600.0);
    app.move_to(300.0, 200.0);
    app.editor.paste_text("one\r\ntwo");
    let n = app.editor.store().selected()[0];
    assert_eq!(app.editor.diagram()[n].name, "one\ntwo");
    app.editor.paste_text(&"a".repeat(9000));
    let n = app.editor.store().selected()[0];
    assert_eq!(app.editor.diagram()[n].name.len(), 5000);
    app.run(Command::Paste);
    assert!(app.effects.contains(&Effect::RequestPaste));
}

#[test]
fn a_very_deep_selection_survives_the_clipboard() {
    const DEEP: usize = 600;
    let mut inner = String::new();
    for i in (1..=DEEP).rev() {
        inner = format!(
            "{{\"id\":\"d{i}\",\"kind\":\"component\",\"name\":\"Level {i}\",\"x\":300,\"y\":210,\"w\":333,\"h\":240,\
             \"kids\":[{inner}]}}"
        );
    }
    let text = format!(
        "{{\"version\":3,\"root\":{{\"id\":\"root\",\"kind\":\"system\",\"name\":\"deep\",\"w\":1000,\"h\":700,\
         \"kids\":[{inner}]}},\"edges\":[]}}"
    );
    let mut app = App::new(
        Diagram::from_json(&text).expect("the test's diagram is sound"),
        1280.0,
        800.0,
    );
    app.select(&["d1"]);
    let clip = app.editor.clip_text().expect("a box is selected");
    app.editor.open(Diagram::blank(), Changes::Saved);
    app.editor.paste_text(&clip);
    app.drain();
    assert!(app.notices.is_empty(), "{:?}", app.notices);
    assert_eq!(app.editor.diagram().len(), DEEP + 1);
    app.run(Command::Undo);
    assert_eq!(app.editor.diagram().len(), 1);
    app.run(Command::Redo);
    assert_eq!(app.editor.diagram().len(), DEEP + 1);
}
