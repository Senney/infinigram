//! The counterpart of the checks in the TypeScript app's `test/ui.mjs` that are about the editor, not the page around it. Each test is
//! one of its groups: what one step leaves, the next works with.

mod common;

use common::App;
use infinigram_core::model::{Diagram, End, Kind, Op};
use infinigram_core::store::Changes;
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Pt, Rect, Size, pt};
use infinigram_editor::{
    Align, Button, Command, Effect, Incoming, Item, Key, LibraryItem, OutlineRow, Panel, Theme,
    Wheel,
};
use serde_json::{Value, json};

const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;

/// The sample in a window with the library open at its side.
fn shop() -> App {
    let mut app = App::new(common::sample(), WIDTH, HEIGHT);
    app.editor.resize(WIDTH, HEIGHT, 276.0);
    app.drain();
    app
}

fn go(app: &mut App, id: &str) {
    app.editor.stop();
    let at = app
        .editor
        .view()
        .frame(app.editor.diagram(), app.box_of(id));
    app.editor.look(at);
    app.drain();
}

fn rect(app: &App, id: &str) -> Rect {
    app.editor.view().rect(app.editor.diagram(), app.box_of(id))
}

fn click_on(app: &mut App, id: &str) {
    let (x, y) = app.middle(id);
    app.click(x, y);
}

fn count(app: &App) -> usize {
    app.editor.diagram().len()
}

fn saved(app: &App) -> Value {
    serde_json::from_str(&app.editor.to_json()).expect("a saved diagram is JSON")
}

fn crumbs(app: &App) -> Vec<String> {
    app.editor
        .breadcrumbs()
        .into_iter()
        .map(|c| c.label)
        .collect()
}

/// Lets the field that is open take these words, then presses Enter.
fn write(app: &mut App, text: &str) {
    assert!(
        app.editor.text_field().is_some(),
        "no text field for {text}"
    );
    app.editor.set_text(text);
    app.key(Key::Enter);
    assert!(app.editor.text_field().is_none());
}

/// The name, the id of what holds it, and the kind of the first selected box.
fn first(app: &App) -> (String, String, Kind) {
    let diagram = app.editor.diagram();
    let n = app.editor.store().selected()[0];
    let up = diagram[diagram.up(n).expect("the box is not the outermost one")]
        .id
        .to_string();
    (diagram[n].name.clone(), up, diagram[n].kind)
}

fn arrows(app: &App) -> Vec<Value> {
    saved(app)["edges"].as_array().cloned().unwrap_or_default()
}

/// The arrow that is selected, as the file has it.
fn picked(app: &App) -> Value {
    let e = app
        .editor
        .store()
        .selected_edge()
        .expect("no arrow selected");
    let id = app.editor.diagram()[e].id.to_string();
    arrows(app)
        .into_iter()
        .find(|v| v["id"] == id.as_str())
        .expect("the arrow is saved")
}

/// Every text of a picture with where it is.
fn texts(svg: &str) -> Vec<(String, f64, f64)> {
    svg.split("<text ")
        .skip(1)
        .map(|part| {
            let of = |name: &str| {
                let from = &part[part
                    .find(&format!("{name}=\""))
                    .expect("the element has that attribute")
                    + name.len()
                    + 2..];
                from[..from.find('"').expect("the quote is closed")]
                    .parse::<f64>()
                    .expect("the attribute is a number")
            };
            let body = &part[part.find('>').expect("the tag is closed") + 1
                ..part.find("</text>").expect("the text is closed")];
            (body.to_owned(), of("x"), of("y"))
        })
        .collect()
}

fn export(app: &mut App) -> String {
    let Size { w, h } = app.editor.export_size();
    let mut surface = SvgSurface::new(w, h, common::measured());
    app.editor.paint_export(&mut surface, Theme::Light);
    surface.into_svg("")
}

#[test]
fn a_blank_start_and_an_old_file() {
    let mut app = App::new(Diagram::blank(), WIDTH, HEIGHT);
    assert_eq!(count(&app), 1);
    assert!(!app.editor.store().dirty());
    app.ch('b');
    app.drag((500.0, 300.0), (700.0, 450.0));
    write(&mut app, "API");
    assert_eq!(count(&app), 2);
    // What the window asks before it throws the work away.
    assert!(app.editor.store().dirty());
    app.command('n');
    assert!(app.effects.contains(&Effect::New));
    assert_eq!(count(&app), 2);

    let old = json!({
        "version": 2,
        "root": {"id": "root", "kind": "system", "name": "Old one", "w": 1000, "h": 600, "kids": [
            {"id": "a", "kind": "service", "name": "A", "x": 10, "y": 10, "w": 100, "h": 80},
            {"id": "b", "kind": "service", "name": "B", "x": 300, "y": 10, "w": 100, "h": 80, "kids": []},
        ]},
        "edges": [{"id": "e", "from": "a", "to": "b", "heads": "both"}],
    });
    app.editor.open(
        Diagram::from_json(&old.to_string()).expect("the test's diagram is sound"),
        Changes::Saved,
    );
    app.drain();
    assert_eq!(app.editor.diagram_name(), "Old one");
    app.pick("e");
    let arrow = app
        .editor
        .properties()
        .expect("something is selected")
        .arrow
        .expect("an arrow is selected");
    assert_eq!((arrow.tail, arrow.head), (End::Arrow, End::Arrow));
    let bad = Diagram::from_json("{\"a\":1}").expect_err("the file is refused");
    assert!(bad.to_string().contains("not a diagram"), "{bad}");
}

#[test]
fn zooming_flying_drawing_and_joining() {
    let mut app = shop();

    // The wheel keeps the point under the cursor.
    let c = app.middle("orders");
    let c = (c.0.round(), c.1.round());
    let at = |app: &App| {
        let q = rect(app, "orders");
        ((c.0 - q.x) / q.w, (c.1 - q.y) / q.h)
    };
    let u = at(&app);
    app.move_to(c.0, c.1);
    for _ in 0..6 {
        let turn = Wheel {
            delta_mode: 0,
            delta_x: 0.0,
            delta_y: -120.0,
            ..Wheel::default()
        };
        app.editor.wheel(turn, Pt { x: c.0, y: c.1 });
        app.drain();
    }
    let v = at(&app);
    assert!((u.0 - v.0).hypot(u.1 - v.1) < 1e-6, "{u:?} {v:?}");

    // A double-click flies in and Escape comes back.
    go(&mut app, "root");
    let (x, y) = app.middle("pay");
    app.double_click(x, y);
    app.wait(3000.0);
    assert!(crumbs(&app).contains(&"Payments service".to_owned()));
    app.key(Key::Escape);
    app.wait(3000.0);
    assert_eq!(crumbs(&app), ["Online shop"]);

    // A closed box is dragged, and undo puts it back exactly.
    go(&mut app, "root");
    let was = app.editor.to_json();
    let c = app.middle("stripe");
    app.drag(c, (c.0 + 60.0, c.1 + 45.0));
    assert_ne!(app.editor.to_json(), was);
    app.command('z');
    assert_eq!(app.editor.to_json(), was);
    app.key(Key::Escape);

    // A box drawn deep inside lands in the right box.
    go(&mut app, "checkout");
    app.ch('b');
    let r = rect(&app, "checkout");
    app.drag(
        (r.x + 60.0, r.y + r.h - 190.0),
        (r.x + 210.0, r.y + r.h - 80.0),
    );
    write(&mut app, "Fraud check");
    assert_eq!(
        first(&app),
        ("Fraud check".into(), "checkout".into(), Kind::Class)
    );

    // The arrow tool joins two boxes and takes a label.
    app.key(Key::Escape);
    let diagram = app.editor.diagram();
    let last = diagram[*diagram
        .kids(app.box_of("checkout"))
        .last()
        .expect("it has a box in it")]
    .id
    .to_string();
    let e = arrows(&app).len();
    app.ch('a');
    let (from, to) = (app.middle(&last), app.middle("PayClient"));
    app.drag(from, to);
    assert!(app.field_focus);
    app.run(Command::SetLabel("asks".into()));
    assert_eq!(arrows(&app).len(), e + 1);
    assert_eq!(picked(&app)["label"], "asks");

    // Words and the pen work at depth.
    app.run(Command::Escape);
    app.editor.set_field_focus(false);
    app.key(Key::Escape);
    app.key(Key::Escape);
    let r = rect(&app, "checkout");
    let c = count(&app);
    app.ch('t');
    app.click(r.x + r.w - 190.0, r.y + r.h - 150.0);
    write(&mut app, "Ask Sam about this");
    app.key(Key::Escape);
    app.ch('p');
    app.drag(
        (r.x + r.w - 200.0, r.y + r.h - 100.0),
        (r.x + r.w - 60.0, r.y + r.h - 60.0),
    );
    app.ch('v');
    assert_eq!(count(&app), c + 2);
}

fn shelf_item(app: &App, name: &str) -> LibraryItem {
    app.editor
        .shelf("")
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no {name} in the library"))
}

#[test]
fn the_library_moving_between_boxes_and_find() {
    let mut app = shop();

    // A shape dragged from the library lands under the cursor.
    go(&mut app, "root");
    let cache = shelf_item(&app, "Cache");
    app.editor.drop_item(&cache, Pt { x: 340.0, y: 600.0 });
    app.drain();
    let (name, up, _) = first(&app);
    assert_eq!((name.as_str(), up.as_str()), ("Cache", "root"));
    // Clicking a shape places it once.
    let c = count(&app);
    let queue = shelf_item(&app, "Queue");
    app.editor.pick_item(&queue);
    app.drain();
    assert_eq!(count(&app), c + 1);
    app.key(Key::Delete);
    assert_eq!(count(&app), c);

    // Dragging into another open box re-homes it at the same size on screen.
    go(&mut app, "orders");
    let a = rect(&app, "history");
    app.select(&[]);
    let wide = rect(&app, "orders");
    app.drag(
        (a.x + a.w / 2.0, a.y + a.h / 2.0),
        (wide.x + wide.w + 90.0, a.y + a.h / 2.0),
    );
    let up = |app: &App| {
        let diagram = app.editor.diagram();
        diagram[diagram
            .up(app.box_of("history"))
            .expect("the box is not the outermost one")]
        .id
        .to_string()
    };
    assert_eq!(up(&app), "root");
    assert!((rect(&app, "history").w - a.w).abs() < 0.5);
    app.command('z');
    assert_eq!(up(&app), "orders");

    // Duplicate, wrap in a boundary, unwrap.
    go(&mut app, "orders");
    click_on(&mut app, "outbox");
    let c = count(&app);
    app.command('d');
    let after = count(&app);
    assert!(after > c + 1);
    app.command('g');
    write(&mut app, "Zone");
    assert_eq!(count(&app), after + 1);
    app.command('g');
    assert_eq!(count(&app), after);
    app.key(Key::Delete);
    assert_eq!(count(&app), c);

    // Deleting a box removes its arrows; undo restores both.
    go(&mut app, "root");
    let was = saved(&app);
    app.wait(400.0);
    click_on(&mut app, "orders");
    app.key(Key::Delete);
    assert!(
        !arrows(&app)
            .iter()
            .any(|e| e["from"] == "OrdersCtl" || e["to"] == "OrdersCtl")
    );
    app.command('z');
    assert_eq!(saved(&app), was);

    // Find jumps to a nested item.
    app.command('k');
    assert!(app.effects.contains(&Effect::OpenPanel(Panel::Find)));
    let found = app.editor.find("stockledger");
    app.editor.go_to(found[0].node);
    app.drain();
    app.wait(3200.0);
    assert!(crumbs(&app).contains(&"StockLedger".to_owned()));
}

#[test]
fn imports_icons_the_clipboard_and_far_places() {
    let mut app = shop();

    // An Excalidraw library and an SVG become icons of one's own.
    let lib = json!({"type": "excalidrawlib", "version": 2, "libraryItems": [{"name": "Robot <b>", "elements": [
        {"type": "rectangle", "x": 0, "y": 0, "width": 80, "height": 60, "strokeColor": "#1e1e1e",
         "backgroundColor": "#ffc9c9", "strokeWidth": 2},
        {"type": "ellipse", "x": 20, "y": 20, "width": 10, "height": 10, "strokeColor": "#000"},
        {"type": "arrow", "x": 0, "y": 80, "width": 80, "height": 0, "points": [[0, 0], [80, 0]],
         "strokeColor": "#e03131"},
        {"type": "text", "x": 5, "y": 40, "width": 60, "height": 20, "text": "a<b", "fontSize": 14,
         "strokeColor": "#000"},
    ]}]});
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\">\
               <circle cx=\"5\" cy=\"5\" r=\"4\" fill=\"teal\"/></svg>";
    let file = |file: &str, text: String| Incoming::Text {
        file: file.to_owned(),
        text,
    };
    app.editor.add_pictures(
        vec![
            file("x.excalidrawlib", lib.to_string()),
            file("dot.svg", svg.to_owned()),
        ],
        None,
    );
    app.drain();
    assert_eq!(
        saved(&app)["assets"].as_object().expect("an object").len(),
        2
    );
    go(&mut app, "root");
    let c = count(&app);
    let robot = shelf_item(&app, "Robot <b>");
    app.editor.pick_item(&robot);
    app.drain();
    assert_eq!(count(&app), c + 1);
    app.key(Key::Delete);

    // Searching the icons and changing the icon of a box.
    go(&mut app, "root");
    app.wait(400.0);
    click_on(&mut app, "stripe");
    app.run(Command::PickIcon);
    assert!(app.effects.contains(&Effect::OpenPanel(Panel::Library)));
    assert!(app.editor.picking_icon());
    let landmark = app
        .editor
        .shelf("landmark")
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.name.eq_ignore_ascii_case("landmark"))
        .expect("the library has a landmark");
    app.editor.pick_item(&landmark);
    app.drain();
    assert_eq!(
        app.editor.diagram()[app.box_of("stripe")].icon.as_deref(),
        Some("landmark")
    );

    // Copying and pasting at another depth keeps the size on screen.
    go(&mut app, "root");
    app.wait(400.0);
    click_on(&mut app, "stripe");
    app.key(Key::Escape);
    app.wait(400.0);
    click_on(&mut app, "stripe");
    let w = rect(&app, "stripe").w;
    let clip = app.editor.clip_text().expect("a box is selected");
    go(&mut app, "checkout");
    let r = rect(&app, "checkout");
    app.move_to(r.x + 110.0, r.y + r.h - 120.0);
    app.editor.paste_text(&clip);
    app.drain();
    assert_eq!(first(&app).1, "checkout");
    let n = app.editor.store().selected()[0];
    assert!((app.editor.view().rect(app.editor.diagram(), n).w - w).abs() < 0.5);
    app.key(Key::Delete);

    // Undo all the way back, then redo all the way forward.
    go(&mut app, "checkout");
    app.ch('b');
    app.drag((500.0, 600.0), (600.0, 670.0));
    app.key(Key::Escape);
    app.key(Key::Escape);
    let a = saved(&app);
    let mut k = 0;
    while app.editor.enabled(&Command::Undo) && k < 200 {
        app.run(Command::Undo);
        k += 1;
    }
    assert_eq!(
        saved(&app),
        serde_json::from_str::<Value>(&common::sample().to_json())
            .expect("a saved diagram is JSON")
    );
    while app.editor.enabled(&Command::Redo) {
        app.run(Command::Redo);
    }
    assert_eq!(saved(&app), a);

    // Boxes far from the middle of the canvas stay drawn while zooming in.
    let far = [
        ("left", -2000.0, 200.0),
        ("right", 3000.0, 200.0),
        ("above", 350.0, -2000.0),
        ("below", 350.0, 3000.0),
    ];
    let kids = far
        .iter()
        .map(|&(id, x, y)| common::node(id, "group", [x, y, 300.0, 200.0], json!({})))
        .collect();
    app.editor.open(
        common::diagram_of(kids, json!([]), 1000.0, 640.0),
        Changes::Saved,
    );
    for (id, ..) in far {
        go(&mut app, id);
        let r = rect(&app, "root");
        assert!(
            r.x > WIDTH || r.y > HEIGHT || r.x + r.w < 0.0 || r.y + r.h < 0.0,
            "{id}"
        );
        let shown: Vec<String> = texts(&app.picture()).into_iter().map(|t| t.0).collect();
        assert!(shown.iter().any(|t| t == id), "{id}: {shown:?}");
    }
}

#[test]
fn a_hundred_and_twenty_levels_deep_stays_exact() {
    let mut inner: Vec<Value> = Vec::new();
    for i in (1..=120).rev() {
        let more = json!({"name": format!("Level {i}"), "kids": inner});
        inner = vec![common::node(
            &format!("d{i}"),
            "component",
            [300.123, 210.7, 333.3, 240.0],
            more,
        )];
    }
    // Written without the helper that reads it back through a limit on depth.
    let text = format!(
        "{{\"version\":3,\"root\":{{\"id\":\"root\",\"kind\":\"system\",\"name\":\"deep\",\"w\":1000,\"h\":700,\
         \"kids\":{}}},\"edges\":[]}}",
        Value::Array(inner)
    );
    let mut app = shop();
    app.editor.open(
        Diagram::from_json(&text).expect("the test's diagram is sound"),
        Changes::Saved,
    );
    go(&mut app, "d120");
    let a = rect(&app, "d120");
    go(&mut app, "root");
    app.editor.fly_to(app.box_of("d30"));
    app.land();
    let f = rect(&app, "d30");
    go(&mut app, "d30");
    let g = rect(&app, "d30");
    assert!(
        (f.x - g.x).abs() < 0.01 && (f.w - g.w).abs() < 0.01,
        "{f:?} {g:?}"
    );
    assert!(a.w > 300.0 && a.w < 1300.0);
    go(&mut app, "d120");
    let turn = Wheel {
        delta_mode: 0,
        delta_x: 0.0,
        delta_y: -100.0,
        ..Wheel::default()
    };
    app.editor.wheel(turn, Pt { x: 700.0, y: 400.0 });
    app.drain();
    assert!(app.editor.zoom_label().ends_with('%') || !app.editor.zoom_label().is_empty());
    assert!(app.editor.to_json().contains("Level 120"));
}

#[test]
fn tidying_a_level_above_pulling_lining_up_and_the_outline() {
    let mut app = shop();

    // Tidy lays out a level without overlaps, as one undo step.
    go(&mut app, "orders");
    let was = app.editor.to_json();
    let orders = app.box_of("orders");
    let heap: Vec<Op> = app
        .editor
        .diagram()
        .kids(orders)
        .iter()
        .map(|&k| {
            let id = app.editor.diagram()[k].id.to_string();
            serde_json::from_value(json!({"t": "set", "id": id, "v": {"x": 300, "y": 200}}))
                .expect("the change is one that is known")
        })
        .collect();
    app.editor.apply_for_tests(heap);
    app.run(Command::Tidy);
    {
        let diagram = app.editor.diagram();
        let host = &diagram[orders];
        let height = 1000.0 * host.h / host.w;
        let kids: Vec<_> = diagram
            .kids(orders)
            .iter()
            .map(|&k| &diagram[k])
            .filter(|k| !["note", "text", "ink"].contains(&k.kind.as_str()))
            .collect();
        for (i, a) in kids.iter().enumerate() {
            assert!(a.x >= 0.0 && a.y >= 60.0 && a.x + a.w <= 1000.0 && a.y + a.h <= height);
            for b in &kids[i + 1..] {
                assert!(
                    !(a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h),
                    "{} over {}",
                    a.name,
                    b.name
                );
            }
        }
    }
    app.command('z');
    app.command('z');
    assert_eq!(app.editor.to_json(), was);
    go(&mut app, "root");
    app.mods.shift = true;
    app.ch('T');
    app.mods.shift = false;
    app.ch('0');
    app.wait(900.0);
    app.command('z');
    assert_eq!(app.editor.to_json(), was);

    // A level added above keeps everything, and undoes in one step.
    go(&mut app, "root");
    let before = count(&app);
    app.run(Command::LevelAbove);
    app.wait(1500.0);
    {
        let diagram = app.editor.diagram();
        let kids = diagram.kids(diagram.root());
        assert_eq!(kids.len(), 1);
        assert_eq!(diagram[kids[0]].kind, Kind::System);
        assert_eq!(diagram[kids[0]].name, "Online shop");
        assert_eq!(
            diagram[diagram
                .up(app.box_of("orders"))
                .expect("the box is not the outermost one")]
            .name,
            "Online shop"
        );
    }
    assert_eq!(count(&app), before + 1);
    app.command('z');
    assert_eq!(app.editor.to_json(), was);

    // Pulling a dot into empty space makes a joined box.
    app.key(Key::Escape);
    go(&mut app, "root");
    app.select(&["shopper"]);
    let r = rect(&app, "shopper");
    let (c, e) = (count(&app), arrows(&app).len());
    app.drag(
        (r.x + r.w / 2.0, r.y + r.h + 16.0),
        (r.x + r.w / 2.0 + 4.0, r.y + r.h + 190.0),
    );
    write(&mut app, "Guest");
    assert_eq!(count(&app), c + 1);
    assert_eq!(arrows(&app).len(), e + 1);
    assert_eq!(first(&app).0, "Guest");
    app.command('z');
    app.command('z');
    assert_eq!(count(&app), c);

    // The ends of an arrow can be set, and its direction swapped.
    go(&mut app, "root");
    app.key(Key::Escape);
    let browses = arrows(&app)
        .iter()
        .find(|e| e["label"] == "browses")
        .expect("the arrow labelled \"browses\" is saved")["id"]
        .as_str()
        .expect("an id is a string")
        .to_owned();
    app.pick(&browses);
    app.run(Command::SetTail(End::ZeroMany));
    app.run(Command::SetHead(End::One));
    app.run(Command::SwapDirection);
    let got = picked(&app);
    assert_eq!(
        json!([got["from"], got["to"], got["tail"], got["head"]]),
        json!(["cat", "mobile", "zero-many", "one"])
    );
    for _ in 0..3 {
        app.run(Command::Undo);
    }
    assert_eq!(app.editor.to_json(), was);

    // Lining up.
    app.select(&["web", "mobile", "events"]);
    app.run(Command::Align(Align::Left));
    let xs: Vec<f64> = ["web", "mobile", "events"]
        .iter()
        .map(|id| app.editor.diagram()[app.box_of(id)].x)
        .collect();
    assert!(xs.windows(2).all(|p| p[0] == p[1]), "{xs:?}");
    app.run(Command::Undo);

    // The outline opens, jumps and follows.
    app.key(Key::Escape);
    let row = |app: &mut App, want: &str| {
        app.editor
            .outline()
            .rows
            .into_iter()
            .find_map(|row| match row {
                OutlineRow::Box { node, name, .. } if name == want => Some(node),
                _ => None,
            })
    };
    let n = row(&mut app, "Orders service").expect("the outline lists it");
    app.editor.go_to(n);
    app.drain();
    app.wait(1500.0);
    assert!(crumbs(&app).contains(&"Orders service".to_owned()));
    assert!(row(&mut app, "Checkout").is_some());

    // Lines into and out of the selected box get their own colours, also from deep inside it.
    go(&mut app, "root");
    let lit = |app: &mut App, id: &str| {
        app.select(&[id]);
        let svg = app.picture();
        (svg.contains("#1a5fc4"), svg.contains("#c8371e"))
    };
    assert!(lit(&mut app, "stripe").0);
    assert!(!lit(&mut app, "shopper").0);
    assert_eq!(lit(&mut app, "orders"), (true, true));
    assert!(!export(&mut app).contains("#1a5fc4"));

    // The outline lists the links of a box and follows them.
    app.select(&["orders"]);
    let properties = app.editor.properties().expect("something is selected");
    assert_eq!(properties.links.as_deref(), Some("1 inbound, 2 outbound"));
    let list = app.editor.links().expect("one box is selected");
    assert_eq!(list.title, "Links of Orders service");
    let titles: Vec<&str> = list.groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["Inbound (1)", "Outbound (2)"]);
    app.editor.follow_link(list.groups[0].rows[0].other);
    app.drain();
    app.wait(2600.0);
    assert_eq!(app.selected(), ["web_checkout"]);
    assert!(
        app.editor
            .outline()
            .rows
            .iter()
            .any(|r| matches!(r, OutlineRow::Box { selected: true, .. }))
    );
    // And back again, along the same line.
    let back = app
        .editor
        .links()
        .expect("one box is selected")
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .find(|r| r.about.contains("places orders"))
        .expect("the link back is listed");
    app.editor.follow_link(back.other);
    app.drain();
    app.wait(2600.0);
    assert_eq!(app.selected(), ["OrdersCtl"]);
    app.select(&[]);
    assert!(app.editor.links().is_none());

    // The right-click menu.
    go(&mut app, "root");
    let (x, y) = app.middle("stripe");
    app.down(x, y, Button::Right);
    let menu = app.editor.context_menu(Pt { x, y });
    app.up(Button::Right);
    let duplicate = menu
        .into_iter()
        .find_map(|item| match item {
            Item::Entry {
                text: "Duplicate",
                command,
                ..
            } => Some(command),
            _ => None,
        })
        .expect("the menu offers it");
    let c = count(&app);
    app.run(duplicate);
    assert_eq!(count(&app), c + 1);
    app.command('z');
    assert_eq!(count(&app), c);
}

#[test]
fn sql_a_small_window_and_the_export() {
    let mut app = shop();
    let path = format!("{}/tests/data/shop.sql", env!("CARGO_MANIFEST_DIR"));
    let sql = std::fs::read_to_string(path).expect("the SQL file of the tests is there");

    go(&mut app, "root");
    let error = app
        .editor
        .import_sql("nothing here", "")
        .expect_err("there is no table in it");
    assert!(error.to_string().contains("No CREATE TABLE"), "{error}");
    app.editor
        .import_sql(&sql, "Warehouse")
        .expect("the SQL has tables");
    app.drain();
    app.wait(2600.0);
    {
        let diagram = app.editor.diagram();
        let db = *diagram
            .kids(diagram.root())
            .last()
            .expect("it has a box in it");
        assert_eq!(diagram[db].name, "Warehouse");
        assert_eq!(diagram.kids(db).len(), 7);
        let inside = |id: &str| diagram.walk(db).any(|n| &*diagram[n].id == id);
        let ours: Vec<Value> = arrows(&app)
            .into_iter()
            .filter(|e| inside(e["from"].as_str().expect("a string")))
            .collect();
        assert_eq!(ours.len(), 7);
        let mut ends: Vec<String> = ours
            .iter()
            .map(|e| {
                format!(
                    "{}>{}",
                    e["tail"].as_str().expect("a string"),
                    e["head"].as_str().expect("a string")
                )
            })
            .collect();
        ends.sort();
        let mut want = vec!["zero-many>one"; 5];
        want.extend(["zero-many>zero-one", "zero-one>one"]);
        assert_eq!(ends, want);
        let named = |of, name: &str| {
            *diagram
                .kids(of)
                .iter()
                .find(|&&n| diagram[n].name == name)
                .expect("there is such a one")
        };
        let status = named(named(db, "orders"), "status");
        let states: Vec<&str> = diagram
            .kids(status)
            .iter()
            .map(|&n| diagram[n].name.as_str())
            .collect();
        assert_eq!(states, ["new", "paid", "shipped", "returned"]);
    }
    app.command('z');
    assert!(!app.editor.to_json().contains("Warehouse"));

    // A very small window does not lose the view.
    app.key(Key::Escape);
    app.ch('0');
    app.wait(1200.0);
    for (w, h) in [(300.0, 100.0), (WIDTH, HEIGHT)] {
        app.editor.resize(w, h, 276.0);
        app.wait(200.0);
        assert!(app.editor.view().camera.scale > 0.0);
    }

    // The export is well formed and shows what is on screen.
    go(&mut app, "ordersdb");
    let svg = export(&mut app);
    assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
    let shown = texts(&svg);
    assert!(shown.iter().any(|t| t.0 == "Orders database"));
    assert!(shown.len() > 15);
}

/// Three boxes in a row with one arrow past the middle one.
fn three() -> App {
    let kids = [("left", 50.0), ("mid", 420.0), ("right", 790.0)]
        .iter()
        .map(|&(id, x)| common::node(id, "service", [x, 200.0, 160.0, 120.0], json!({})))
        .collect();
    let edges = json!([{"id": "e", "from": "left", "to": "right", "label": "calls"}]);
    let mut app = App::new(
        common::diagram_of(kids, edges, 1000.0, 700.0),
        WIDTH,
        HEIGHT,
    );
    go(&mut app, "root");
    app.pick("e");
    app
}

fn via(app: &App) -> Vec<Pt> {
    let diagram = app.editor.diagram();
    let e = diagram.find_edge("e").expect("the diagram has that arrow");
    diagram[e].via.as_deref().unwrap_or(&[]).to_vec()
}

fn near(a: Pt, b: Pt, within: f64) -> bool {
    (a.x - b.x).abs() < within && (a.y - b.y).abs() < within
}

#[test]
fn a_line_can_be_pulled_and_moves_along_with_its_boxes() {
    let mut app = three();
    let spot = |app: &App, x: f64, y: f64| {
        let r = rect(app, "root");
        (r.x + x * r.w / 1000.0, r.y + y * r.w / 1000.0)
    };
    let dot = |app: &mut App, solid: bool, i: usize| {
        let dots = app.editor.overlay(Theme::Light).dots;
        let at = dots
            .iter()
            .filter(|d| d.solid == solid)
            .nth(i)
            .expect("the arrow has that dot")
            .at;
        (at.x, at.y)
    };
    let was = app.editor.to_json();

    let from = dot(&mut app, /* solid */ false, 0);
    let to = spot(&app, 480.0, 450.0);
    app.drag(from, to);
    assert!(via(&app).len() == 1 && near(via(&app)[0], pt(480.0, 450.0), 1.0));
    app.wait(400.0);
    let from = dot(&mut app, /* solid */ true, 0);
    let to = spot(&app, 480.0, 550.0);
    app.drag(from, to);
    assert!(via(&app).len() == 1 && near(via(&app)[0], pt(480.0, 550.0), 1.0));
    // A second point, further along the line.
    app.wait(400.0);
    let (from, to) = (spot(&app, 700.0, 550.0), spot(&app, 700.0, 420.0));
    app.drag(from, to);
    let v = via(&app);
    assert!(
        v.len() == 2 && near(v[0], pt(480.0, 550.0), 1.0) && near(v[1], pt(700.0, 420.0), 12.0),
        "{v:?}"
    );

    // Both boxes move, and the points with them.
    let both = app.editor.to_json();
    let Pt { x: x2, y: y2 } = v[1];
    app.select(&["left", "right"]);
    let l = app.middle("left");
    app.mods.alt = true;
    app.drag(l, (l.0 + 20.0, l.1 + 30.0));
    app.mods.alt = false;
    let k = rect(&app, "root").w / 1000.0;
    let v = via(&app);
    assert!(
        near(v[0], pt(480.0 + 20.0 / k, 550.0 + 30.0 / k), 1.0)
            && near(v[1], pt(x2 + 20.0 / k, y2 + 30.0 / k), 1.0),
        "{v:?}"
    );
    app.command('z');
    assert_eq!(app.editor.to_json(), both);
    app.command('d');
    let copy = arrows(&app).last().expect("there is an arrow")["via"][0].clone();
    let copy = pt(
        copy[0].as_f64().expect("a number"),
        copy[1].as_f64().expect("a number"),
    );
    assert!(
        near(copy, pt(480.0 + 18.0 / k, 550.0 + 18.0 / k), 1.0),
        "{copy:?}"
    );
    app.command('z');

    // A double-click on a dot takes it out, and "Automatic path" takes out the rest.
    app.pick("e");
    app.wait(400.0);
    let at = dot(&mut app, /* solid */ true, 1);
    app.click(at.0, at.1);
    app.click(at.0, at.1);
    let v = via(&app);
    assert!(v.len() == 1 && near(v[0], pt(480.0, 550.0), 1.0), "{v:?}");
    assert_eq!(picked(&app)["id"], "e");
    assert!(
        app.editor
            .properties()
            .expect("something is selected")
            .arrow
            .expect("an arrow is selected")
            .steered
    );
    app.run(Command::AutomaticPath);
    assert_eq!(via(&app), []);
    assert!(
        !app.editor
            .properties()
            .expect("something is selected")
            .arrow
            .expect("an arrow is selected")
            .steered
    );
    for _ in 0..5 {
        app.command('z');
    }
    assert_eq!(app.editor.to_json(), was);
}

#[test]
fn arrows_between_the_same_two_boxes_come_apart_and_each_can_be_clicked() {
    let kids = [("left", 50.0), ("right", 750.0)]
        .iter()
        .map(|&(id, x)| common::node(id, "service", [x, 300.0, 200.0, 200.0], json!({})))
        .collect();
    let edges: Vec<Value> = (1..=5)
        .map(|i| json!({"id": format!("e{i}"), "from": "left", "to": "right", "label": format!("call {i}")}))
        .collect();
    let diagram = common::diagram_of(kids, Value::Array(edges), 1000.0, 800.0);
    let mut app = App::new(diagram, WIDTH, HEIGHT);
    go(&mut app, "root");
    let spots: Vec<(String, f64, f64)> = texts(&export(&mut app))
        .into_iter()
        .filter(|t| t.0.starts_with("call "))
        .collect();
    assert_eq!(spots.len(), 5);
    for (name, x, y) in spots {
        app.click(x, y);
        assert_eq!(picked(&app)["label"], name.as_str());
        app.wait(400.0);
    }
}

#[test]
fn when_only_looking_nothing_can_be_changed() {
    let mut app = shop();
    app.editor.set_read_only(true);
    app.drain();
    let was = app.editor.to_json();

    // Zooming, flying, stepping out and finding still work.
    go(&mut app, "root");
    let w = rect(&app, "orders").w;
    let at = app.middle("orders");
    let turn = Wheel {
        delta_mode: 0,
        delta_x: 0.0,
        delta_y: -200.0,
        ..Wheel::default()
    };
    app.editor.wheel(turn, Pt { x: at.0, y: at.1 });
    app.drain();
    assert!(rect(&app, "orders").w > w * 1.3);
    go(&mut app, "root");
    let (x, y) = app.middle("pay");
    app.double_click(x, y);
    app.wait(3000.0);
    assert!(crumbs(&app).contains(&"Payments service".to_owned()));
    app.key(Key::Escape);
    app.wait(3000.0);
    assert_eq!(crumbs(&app), ["Online shop"]);

    // A click shows the details.
    go(&mut app, "root");
    app.wait(400.0);
    click_on(&mut app, "stripe");
    assert_eq!(
        app.editor
            .properties()
            .expect("something is selected")
            .one
            .expect("one box is selected")
            .name,
        "Card provider"
    );
    app.key(Key::Escape);
    assert!(app.editor.properties().is_none());

    app.ch('0');
    app.wait(1500.0);
    let (x, y) = app.middle("stripe");
    app.wait(400.0);
    app.click(x, y);
    app.key(Key::Delete);
    app.key(Key::Backspace);
    app.key(Key::F2);
    assert!(app.editor.text_field().is_none());
    app.ch('b');
    app.command('d');
    app.command('z');
    app.command('g');
    app.mods.shift = true;
    app.ch('T');
    app.mods.shift = false;
    app.drag((x, y), (x - 90.0, y - 60.0));
    assert_eq!(app.editor.to_json(), was);
    // It panned instead.
    let now = app.middle("stripe");
    assert!(
        (now.0 - (x - 90.0)).abs() < 1.0 && (now.1 - (y - 60.0)).abs() < 1.0,
        "{now:?} {x} {y}"
    );
}
