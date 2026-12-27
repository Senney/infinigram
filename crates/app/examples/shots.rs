//! Pictures of every panel and window, light and dark, wide and narrow, to set beside pictures of the app.
//!
//! `cargo run -p infinigram-app --example shots -- <folder> [state,state]`

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

use infinigram_app::ui::testing::{self, Painter, Screen, Tab};
use infinigram_app::ui::{Notice, Recent, Update};
use infinigram_editor::{Command, Key, Mods};
use serde_json::json;

const STATES: &[&str] = &[
    "start",
    "recent",
    "main",
    "menu",
    "find",
    "findnone",
    "shapes",
    "search",
    "outline",
    "props",
    "arrow",
    "many",
    "review",
    "context",
    "contextbg",
    "sql",
    "sqlempty",
    "unsaved",
    "connect",
    "keys",
    "toast",
    "rename",
    "typing",
    "update",
    "updatemenu",
    "tool",
    "deep",
    "hover",
    "focus",
    "select",
    "drag",
];

fn key(screen: &mut Screen, key: Key) {
    screen.key(key, Mods::default());
}

fn close_side(screen: &mut Screen) {
    if screen.has("Search shapes and icons") {
        screen.click("Shapes");
    }
}

fn menu(screen: &mut Screen, entry: &str) {
    screen.click("Menu");
    screen.click(entry);
}

fn recent(name: &str, path: &str) -> Recent {
    Recent {
        name: name.into(),
        path: path.into(),
    }
}

fn arrange(screen: &mut Screen, state: &str) {
    let (w, _) = screen.size();
    screen.facts.update = Update {
        notice: None,
        menu: Some("Check for updates".into()),
        automatic: true,
    };
    screen.facts.claude.command =
        "claude mcp add --scope user infinigram -- node \"/opt/Infinigram/resources/mcp/server.mjs\""
            .into();
    screen.settle();
    match state {
        "start" => screen.ui.open_start(),
        "recent" => {
            screen.facts.recent = vec![
                recent("Payments.izd", "/home/sam/diagrams/payments/Payments.izd"),
                recent(
                    "Warehouse.izd",
                    "/home/sam/Documents/a rather long folder name/another folder/Warehouse.izd",
                ),
            ];
            screen.ui.open_start();
        }
        "menu" => screen.click("Menu"),
        "find" | "findnone" => {
            screen.click("Find");
            screen.type_text(if state == "find" { "order" } else { "zzzz" });
        }
        "shapes" | "search" => {
            if !screen.has("Search shapes and icons") {
                screen.click("Shapes");
            }
            if state == "search" {
                screen.click("Search shapes and icons");
                screen.type_text("data");
            }
        }
        "outline" => {
            close_side(screen);
            screen.select(&["Orders service"]);
            if screen.has("Outline") {
                screen.click("Outline");
            } else {
                // Narrow windows have no Outline button: the panel's list of links opens it.
                screen.scroll_at(280.0, 600.0, 2000.0);
                screen.click("1 inbound, 2 outbound");
            }
            if screen.has("Open Order events") {
                screen.click("Open Order events");
            }
        }
        "props" => {
            close_side(screen);
            screen.select(&["Orders service"]);
        }
        "arrow" => {
            close_side(screen);
            let d = screen.ed.diagram();
            let edge = d
                .edges()
                .iter()
                .copied()
                .find(|&e| d[e].label.as_deref() == Some("reads"));
            screen.ed.select(&[], edge);
        }
        "many" => {
            close_side(screen);
            screen.select(&["Storefront", "Mobile app", "Card provider"]);
        }
        "review" => {
            close_side(screen);
            let now = screen.now;
            screen.ed.answer(
                &json!({"tool": "suggest_changes", "client": "A test", "args": {"summary": "To test", "changes": [
                    {"do": "add", "in": "#root", "name": "Fraud checks", "type": "service"},
                    {"do": "set", "box": "#orders", "name": "Order service"},
                ]}}),
                now,
            );
            screen.wait(2500.0);
            screen.click("2 changes");
        }
        "context" => {
            close_side(screen);
            let at = screen.place("Card provider");
            screen.right_click_at(at.x, at.y);
        }
        "contextbg" => {
            close_side(screen);
            screen.right_click_at((w * 0.5).round(), 150.0);
        }
        "sql" => {
            menu(screen, "Import a database schema…");
            screen.type_text("SELECT 1");
            screen.click("Add to diagram");
        }
        "sqlempty" => menu(screen, "Import a database schema…"),
        "unsaved" => {
            close_side(screen);
            screen.select(&["Card provider"]);
            key(screen, Key::Delete);
            screen.ui.open_start();
            screen.settle();
            screen.ui.ask_unsaved();
        }
        "connect" => menu(screen, "Connect Claude…"),
        "keys" => {
            // The entry is at the foot of the menu, which scrolls.
            screen.click("Menu");
            screen.scroll_at(150.0, 400.0, 2000.0);
            screen.click("Keyboard shortcuts");
        }
        "toast" => {
            close_side(screen);
            menu(screen, "Add a level above");
            screen.ui.toast("Saved shop.izd", screen.now);
        }
        "rename" => {
            close_side(screen);
            screen.select(&["Card provider"]);
            key(screen, Key::F2);
        }
        "typing" => {
            close_side(screen);
            key(screen, Key::Char('t'));
            screen.click_at((w * 0.35).round(), 660.0);
            screen.type_text("A note here");
        }
        "update" | "updatemenu" => {
            screen.facts.update = Update {
                notice: Some(Notice {
                    text: "Update ready".into(),
                    button: "Restart now".into(),
                    key: "0.6.0".into(),
                }),
                menu: Some("Restart to update to 0.6.0".into()),
                automatic: true,
            };
            if state == "update" {
                close_side(screen);
            } else {
                screen.click("Menu");
            }
        }
        "tool" => {
            close_side(screen);
            key(screen, Key::Char('b'));
            screen.hover(400.0, 400.0);
        }
        "deep" => {
            close_side(screen);
            if let Some(n) = screen.ed.diagram().find("place") {
                screen.ed.run(Command::FlyTo(n));
            }
        }
        "hover" => {
            close_side(screen);
            screen.hover(50.0, 30.0);
        }
        "focus" => {
            close_side(screen);
            screen.select(&["Orders service"]);
            screen.tab(Tab::Forward);
            screen.tab(Tab::Forward);
        }
        "select" => {
            close_side(screen);
            screen.select(&["Card provider"]);
            screen.click("Type");
        }
        "drag" => {
            if !screen.has("Search shapes and icons") {
                screen.click("Shapes");
            }
            let from = screen.get("Circle").rect.center();
            screen.hold(from, egui::pos2((w * 0.6).round(), 660.0));
        }
        _ => {}
    }
    screen.settle();
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "shots".into()));
    let only = args.next();
    fs::create_dir_all(&out)?;
    for &state in STATES {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|s| s == state))
        {
            continue;
        }
        for (size, width) in [("wide", 1280.0), ("narrow", 560.0)] {
            for dark in [false, true] {
                let mut screen = Screen::sample(width, 800.0);
                screen.facts.dark = dark;
                arrange(&mut screen, state);
                let mut painter = Painter::new().ok_or("no graphics adapter")?;
                let image = screen.render(&mut painter);
                let theme = if dark { "dark" } else { "light" };
                testing::save_png(&image, &out.join(format!("{state}-{size}-{theme}.png")))?;
            }
        }
    }
    Ok(())
}
