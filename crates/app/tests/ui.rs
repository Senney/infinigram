//! The panels, driven as a window would drive them: counterparts of the panel checks in the TypeScript app's `test/ui.mjs`,
//! `test/boxes.mjs`, `test/arrows.mjs` and `test/desktop.mjs`.

use egui::accesskit::Role;
use egui::{Color32, Event, FontFamily, FontId, ImeEvent, Modifiers, PointerButton};
use infinigram_app::ui::testing::{Screen, Tab};
use infinigram_app::ui::{Ask, Notice, Recent, ThemeChoice, Unsaved, Update};
use infinigram_core::model::Diagram;
use infinigram_desk::files::SaveKind;
use infinigram_editor::{Command, ExportKind, Key, Mods};
use infinigram_gpu::Image;
use serde_json::json;

const PLAIN: Mods = Mods {
    shift: false,
    alt: false,
    ctrl: false,
    meta: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};

fn shop() -> Screen {
    Screen::sample(1280.0, 800.0)
}

fn press(s: &mut Screen, key: Key) {
    s.key(key, PLAIN);
}

/// How many boxes there are.
fn count(s: &Screen) -> usize {
    let d = s.ed.diagram();
    let mut left = vec![d.root()];
    let mut n = 0;
    while let Some(b) = left.pop() {
        n += 1;
        left.extend(d.kids(b));
    }
    n
}

fn names(s: &Screen, role: Role) -> Vec<String> {
    s.nodes()
        .into_iter()
        .filter(|n| n.role == role)
        .map(|n| n.name)
        .collect()
}

/// Opens the menu and chooses an entry, scrolling down to it if it is below the fold.
fn menu(s: &mut Screen, entry: &str) {
    s.click("Menu");
    if s.get(entry).rect.center().y > 640.0 {
        s.scroll_at(150.0, 400.0, 2000.0);
    }
    s.click(entry);
}

fn crumbs(s: &Screen) -> Vec<String> {
    s.nodes()
        .into_iter()
        .filter(|n| n.role == Role::Button && n.rect.top() < 52.0 && n.rect.left() > 260.0)
        .map(|n| n.name)
        .filter(|n| n != "Tidy" && n != "Find")
        .collect()
}

#[test]
fn the_bars_are_named_as_today() {
    let s = shop();
    for name in [
        "Menu",
        "Shapes",
        "Outline",
        "Tidy",
        "Find",
        "Move",
        "Box",
        "Arrow",
        "Text",
        "Pen",
        "Undo",
        "Redo",
        "Zoom out",
        "Zoom in",
        "Fit",
        "Online shop",
    ] {
        assert!(s.has(name), "{name}");
    }
    assert_eq!(s.get("Shapes").expanded, Some(true));
    assert_eq!(s.get("Outline").expanded, Some(false));
    assert_eq!(s.get("Move").on, Some(true));
    assert!(s.get("Undo").disabled);
    assert!(s.has("Scroll to zoom, drag to pan, double-click to fly in."));
    assert!(s.has("Search shapes and icons"));
    assert!(
        s.nodes()
            .iter()
            .any(|n| n.role == Role::Canvas && n.name.starts_with("Zoomable system diagram"))
    );
}

#[test]
fn the_start_window_offers_four_ways_and_the_recent_files() {
    let mut s = shop();
    s.facts.recent = vec![Recent {
        name: "Payments.izd".into(),
        path: "/tmp/made-up/Payments.izd".into(),
    }];
    s.ui.open_start();
    s.settle();
    assert!(s.ui.in_dialog());
    assert!(
        s.focused()
            .expect("something has the keyboard")
            .name
            .starts_with("Blank diagram")
    );
    s.click("Blank diagram Start from an empty canvas");
    s.click("Sample shop Explore a finished example");
    s.click("Database schema Paste SQL and get an ERD");
    s.click("Open a file Continue with a saved diagram");
    s.click("Payments.izd /tmp/made-up/Payments.izd");
    assert_eq!(
        s.asks,
        [
            Ask::Blank,
            Ask::Sample,
            Ask::BlankWithSql,
            Ask::Open(None),
            Ask::Open(Some("/tmp/made-up/Payments.izd".into())),
        ]
    );
    // The window stays until the shell has opened something.
    assert!(s.ui.in_dialog());
    s.ui.close_start();
    s.settle();
    assert!(!s.ui.in_dialog());
    assert!(!s.has("Blank diagram Start from an empty canvas"));
}

#[test]
fn unsaved_work_is_asked_about_and_escape_is_cancel() {
    let mut s = shop();
    for (button, answer) in [
        ("Don't save", Unsaved::Discard),
        ("Cancel", Unsaved::Cancel),
        ("Save", Unsaved::Save),
    ] {
        s.ui.ask_unsaved();
        s.settle();
        assert!(s.has("Save your changes first?"));
        s.click(button);
        assert_eq!(s.asks.pop(), Some(Ask::Unsaved(answer)));
        assert!(!s.ui.in_dialog());
    }
    s.ui.ask_unsaved();
    s.settle();
    press(&mut s, Key::Escape);
    assert_eq!(s.asks.pop(), Some(Ask::Unsaved(Unsaved::Cancel)));
    assert!(!s.ui.in_dialog());
}

#[test]
fn a_window_keeps_tab_and_the_pointer_to_itself() {
    let mut s = shop();
    s.ui.ask_unsaved();
    s.settle();
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(s.focused().map_or_default(|n| n.name));
        s.tab(Tab::Forward);
    }
    assert!(
        seen.iter()
            .all(|n| ["Don't save", "Cancel", "Save"].contains(&n.as_str())),
        "{seen:?}"
    );
    // A click on the Menu button behind it does nothing.
    s.click("Menu");
    assert!(!s.has("Diagram name"));
    assert!(s.ui.covers(&s.ctx, 600.0, 100.0));
}

#[test]
fn the_menu_asks_the_shell_for_what_only_it_can_do() {
    let mut s = shop();
    for (entry, ask) in [
        ("Open…", Ask::Open(None)),
        ("Save", Ask::Save(SaveKind::Save)),
        ("Save as…", Ask::Save(SaveKind::SaveAs)),
        ("Add your own icons…", Ask::ChooseIcons),
        ("Export as interactive HTML", Ask::Export(ExportKind::Html)),
        ("Export this view as SVG", Ask::Export(ExportKind::Svg)),
        ("Export this view as PNG", Ask::Export(ExportKind::Png)),
    ] {
        menu(&mut s, entry);
        assert_eq!(s.asks.pop(), Some(ask), "{entry}");
        assert!(!s.has("Diagram name"), "the menu closes after {entry}");
    }
    menu(&mut s, "New…");
    assert!(s.has("Blank diagram Start from an empty canvas"));
    press(&mut s, Key::Escape);
    assert!(!s.ui.in_dialog());
}

#[test]
fn the_diagram_is_named_in_the_menu() {
    let mut s = shop();
    s.click("Menu");
    s.click("Diagram name");
    s.key(Key::Char('a'), CTRL);
    s.type_text("Orders two");
    assert_eq!(s.ed.diagram_name(), "Orders two");
    // Undo is one step for the whole name.
    assert!(!s.get("Undo").disabled);
}

#[test]
fn colours_and_scrolling_are_chosen_in_the_menu() {
    let mut s = shop();
    s.click("Menu");
    s.scroll_at(150.0, 400.0, 2000.0);
    s.click("Colours");
    s.click("Dark");
    assert_eq!(s.asks.pop(), Some(Ask::Theme(ThemeChoice::Dark)));
    s.click("Scrolling");
    s.click("Pans");
    assert!(s.ed.wheel_pans());
    assert_eq!(s.asks.pop(), Some(Ask::WheelChanged));
}

#[test]
fn keys_typed_at_once_in_a_select_all_count() {
    let mut s = shop();
    s.click("Menu");
    s.scroll_at(150.0, 400.0, 2000.0);
    s.click("Colours");
    // As when they arrive within one frame.
    let keys = [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter];
    s.frame(
        keys.into_iter()
            .map(|key| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect(),
    );
    s.settle();
    assert_eq!(s.asks.pop(), Some(Ask::Theme(ThemeChoice::Dark)));
}

#[test]
fn updates_show_in_the_bar_and_the_menu() {
    let mut s = shop();
    s.facts.update = Update {
        notice: Some(Notice {
            text: "Update ready".into(),
            button: "Restart now".into(),
            key: "0.6.0".into(),
        }),
        menu: Some("Restart to update to 0.6.0".into()),
        automatic: true,
    };
    s.settle();
    s.click("Restart now");
    assert_eq!(s.asks.pop(), Some(Ask::UpdateAction));
    menu(&mut s, "Restart to update to 0.6.0");
    assert_eq!(s.asks.pop(), Some(Ask::CheckForUpdate));
    menu(&mut s, "Update automatically");
    assert_eq!(s.asks.pop(), Some(Ask::AutoUpdate(false)));
    press(&mut s, Key::Escape);
    s.click("Dismiss");
    assert_eq!(s.asks.pop(), Some(Ask::DismissUpdate));
    assert!(!s.has("Restart now"));
}

#[test]
fn connecting_an_ai_app() {
    let mut s = shop();
    menu(&mut s, "Connect Claude…");
    assert!(s.has("Connect Claude"));
    let command = s.facts.claude.command.clone();
    assert!(s.nodes().iter().any(|n| n.value == command));
    s.click("Show the file");
    s.click("Add to Claude Desktop");
    s.click("Copy the command");
    s.click("Let AI apps on this computer read the open diagram");
    assert_eq!(
        s.asks,
        [
            Ask::Extension { show: true },
            Ask::Extension { show: false },
            Ask::Copy(command),
            Ask::AllowAi(true),
        ]
    );
    assert!(s.has("Copied"));
    s.click("Close");
    assert!(!s.ui.in_dialog());
    s.ui.open_connect();
    s.settle();
    assert!(s.has("Copy the command"));
    s.ui.close_connect();
    s.settle();
    assert!(!s.ui.in_dialog());
}

#[test]
fn the_shortcuts_are_listed() {
    let mut s = shop();
    s.ui.open_shortcuts();
    s.settle();
    assert!(s.has("Ctrl+K: Find"));
    press(&mut s, Key::Enter);
    assert!(!s.ui.in_dialog(), "Close has the keyboard");
    s.facts.mac = true;
    s.ui.open_shortcuts();
    s.settle();
    assert!(s.has("⌘K: Find"));
}

#[test]
fn sql_becomes_tables_and_a_bad_paste_says_why() {
    let mut s = shop();
    menu(&mut s, "Import a database schema…");
    assert_eq!(s.focused().expect("something has the keyboard").name, "SQL");
    s.type_text("nothing here");
    s.click("Add to diagram");
    assert!(
        s.nodes()
            .iter()
            .any(|n| n.role == Role::Alert && n.name.contains("No CREATE TABLE"))
    );
    s.click("Choose a file…");
    assert_eq!(s.asks.pop(), Some(Ask::ChooseSql));
    // The shell answers by filling the window.
    s.ui.open_sql(
        "CREATE TABLE a (id int primary key); CREATE TABLE b (id int, a_id int references a(id));",
        "Warehouse",
    );
    s.settle();
    let before = count(&s);
    s.click("Add to diagram");
    assert!(!s.ui.in_dialog());
    assert!(count(&s) > before);
    assert!(s.ed.diagram().find("root").is_some());
}

#[test]
fn a_notice_shows_for_a_while() {
    let mut s = shop();
    s.ui.toast("That is not a diagram file.", s.now);
    s.settle();
    assert!(
        s.nodes()
            .iter()
            .any(|n| n.role == Role::Alert && n.name == "That is not a diagram file.")
    );
    assert!(s.ui.next_wake().is_some_and(|t| t > s.now));
    s.wait(4600.0);
    assert!(!s.has("That is not a diagram file."));
    assert_eq!(s.ui.next_wake(), None);
}

#[test]
fn a_shape_is_clicked_or_dragged_onto_the_canvas() {
    let mut s = shop();
    let before = count(&s);
    s.click("Browser");
    assert_eq!(count(&s), before + 1);
    s.click("Undo");
    assert_eq!(count(&s), before);
    s.click("Redo");
    assert_eq!(count(&s), before + 1);
    s.click("Undo");
    let from = s.get("Service").rect.center();
    s.drag(from, egui::pos2(400.0, 680.0));
    assert_eq!(count(&s), before + 1);
    let placed = s.ed.store().selected()[0];
    let r = s.ed.view().rect(s.ed.diagram(), placed);
    assert!((r.x..r.x + r.w).contains(&400.0) && (r.y..r.y + r.h).contains(&680.0));
    // Let go over a panel, nothing happens.
    let from = s.get("Service").rect.center();
    s.drag(from, egui::pos2(100.0, 400.0));
    assert_eq!(count(&s), before + 1);
}

#[test]
fn an_icon_is_searched_for_and_given_to_a_box() {
    let mut s = shop();
    s.select(&["Card provider"]);
    s.click("Icon");
    assert!(s.has("Pick an icon for Card provider."));
    assert!(s.has("No icon"));
    s.click("Search shapes and icons");
    s.type_text("landmark");
    s.click("Landmark");
    let n = s.ed.store().selected()[0];
    assert_eq!(s.ed.diagram()[n].icon.as_deref(), Some("landmark"));
    assert!(!s.has("No icon"));
    // The search was for the icon: the whole library is back.
    assert!(s.has("Sticky note"));
}

#[test]
fn all_the_icons_can_be_searched_and_only_some_are_made() {
    let mut s = shop();
    s.click("Search shapes and icons");
    s.type_text("a");
    assert!(s.nodes().iter().filter(|n| n.role == Role::Button).count() < 80);
    s.key(Key::Char('a'), CTRL);
    s.type_text("qqqqqqqq");
    assert!(s.has("Nothing matches that."));
}

#[test]
fn a_box_is_changed_in_the_properties_panel() {
    let mut s = shop();
    s.select(&["Card provider"]);
    assert_eq!(s.get("Name").value, "Card provider");
    assert_eq!(s.get("Type").value, "External system");
    s.click("Name");
    s.key(Key::Char('a'), CTRL);
    s.type_text("Bank");
    press(&mut s, Key::Enter);
    assert!(s.focused().is_none(), "Enter gives the keyboard back");
    let n = s.ed.store().selected()[0];
    assert_eq!(s.ed.diagram()[n].name, "Bank");
    s.click("Type");
    s.click("Database");
    assert_eq!(s.get("Type").value, "Database");
    s.click("yellow");
    assert_eq!(s.get("yellow").on, Some(true));
    s.click("Description");
    s.type_text(" and more");
    assert!(s.ed.diagram()[n].description.contains("and more"));
    let before = count(&s);
    s.click("Duplicate");
    assert!(count(&s) > before);
    s.click("Delete");
    assert_eq!(count(&s), before);
}

#[test]
fn the_types_are_those_of_today() {
    let mut s = shop();
    s.select(&["Card provider"]);
    s.click("Type");
    let offered = names(&s, Role::ListBoxOption);
    let expected: Vec<String> = infinigram_editor::kind_options()
        .map(|k| k.1.to_owned())
        .collect();
    assert_eq!(offered, expected);
}

#[test]
fn several_boxes_are_lined_up_and_wrapped() {
    let mut s = shop();
    s.select(&["Storefront", "Mobile app", "Order events"]);
    assert!(s.has("3 things selected"));
    s.click("Left edges");
    let d = s.ed.diagram();
    let xs: Vec<f64> = s.ed.store().selected().iter().map(|&n| d[n].x).collect();
    assert!(xs.iter().all(|&x| x == xs[0]), "{xs:?}");
    let before = count(&s);
    s.click("Wrap in a box");
    assert_eq!(count(&s), before + 1);
}

#[test]
fn an_arrow_has_ends_a_line_and_a_direction() {
    let mut s = shop();
    let d = s.ed.diagram();
    let e = d
        .edges()
        .iter()
        .copied()
        .find(|&e| d[e].label.as_deref() == Some("browses"))
        .expect("the sample has a \"browses\" arrow");
    let was = d.ends(e).expect("an arrow has two ends");
    s.ed.select(&[], Some(e));
    s.settle();
    assert_eq!(s.get("Label").value, "browses");
    assert!(!s.has("Automatic path"));
    assert!(!s.has("Duplicate"));
    s.click("At Mobile app");
    s.click("None, one or many");
    s.click("Line");
    s.click("Dashed");
    assert!(s.ed.diagram()[e].dash.is_some());
    s.click("Swap direction");
    let e = s.ed.store().selected_edge().expect("an arrow is selected");
    assert_eq!(s.ed.diagram().ends(e), Some((was.1, was.0)));
}

#[test]
fn tidy_and_a_level_above() {
    let mut s = shop();
    let before = count(&s);
    menu(&mut s, "Add a level above");
    assert_eq!(count(&s), before + 1);
    assert!(s.has("Landscape"));
    s.click("Tidy");
    s.click("Undo");
    s.click("Undo");
    assert_eq!(count(&s), before);
}

#[test]
fn double_click_flies_in_and_the_breadcrumbs_go_back() {
    let mut s = shop();
    let at = s.place("Payments service");
    s.double_click_at(at.x, at.y);
    s.wait(3000.0);
    assert_eq!(crumbs(&s), ["Online shop", "Payments service"]);
    s.click("Online shop");
    s.wait(3000.0);
    assert_eq!(crumbs(&s), ["Online shop"]);
}

#[test]
fn breadcrumbs_leave_out_the_middle_of_a_long_way() {
    let mut s = Screen::sample(560.0, 800.0);
    assert!(!s.has("Outline"));
    assert!(!s.has("Tidy"));
    for _ in 0..8 {
        s.ed.run(Command::LevelAbove);
    }
    let deep =
        s.ed.diagram()
            .find("place")
            .expect("the sample has a \"place\" box");
    s.ed.run(Command::FlyTo(deep));
    s.settle();
    let left_out = s
        .nodes()
        .into_iter()
        .find(|n| n.name.ends_with("levels"))
        .expect("there is a crumb that opens the levels");
    assert!(left_out.disabled);
    // The end of the way is what shows.
    let here = s.get(
        &s.ed
            .breadcrumbs()
            .last()
            .expect("there is a way down")
            .label
            .clone(),
    );
    assert!(here.rect.right() <= 560.0, "{:?}", here.rect);
}

#[test]
fn find_jumps_to_a_nested_thing() {
    let mut s = shop();
    s.key(Key::Char('k'), CTRL);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Find anything in the diagram"
    );
    s.type_text("stockledger");
    press(&mut s, Key::Enter);
    s.wait(3200.0);
    assert!(!s.has("Find anything in the diagram"));
    assert!(
        crumbs(&s).contains(&"StockLedger".to_owned()),
        "{:?}",
        crumbs(&s)
    );
    s.click("Find");
    s.type_text("zzzz");
    assert!(s.has("Nothing with that name."));
    press(&mut s, Key::Escape);
    assert!(!s.has("Nothing with that name."));
    assert!(s.focused().is_none());
}

#[test]
fn arrows_move_through_what_find_offers() {
    let mut s = shop();
    s.click("Find");
    s.type_text("order");
    press(&mut s, Key::Down);
    press(&mut s, Key::Down);
    press(&mut s, Key::Enter);
    let n = s.ed.store().selected()[0];
    assert_eq!(s.ed.diagram()[n].name, "Orders database");
}

#[test]
fn the_outline_opens_jumps_and_is_walked_with_the_arrows() {
    let mut s = shop();
    s.click("Outline");
    assert!(!s.has("Search shapes and icons"));
    let items = names(&s, Role::TreeItem);
    assert_eq!(items[0], "Online shop System");
    assert!(items.contains(&"Orders service Service".to_owned()));
    s.click("Orders service Service");
    s.wait(1500.0);
    assert!(crumbs(&s).contains(&"Online shop".to_owned()));
    assert_eq!(s.get("Orders service Service").on, Some(true));
    // The way to where the view is opens by itself.
    assert!(s.has("Close Orders service"));
    s.click("Open Orders API");
    assert!(
        s.has("Checkout Component"),
        "{:?}",
        names(&s, Role::TreeItem)
    );

    // With the keyboard: down, up, open and close.
    s.click("Online shop System");
    press(&mut s, Key::Down);
    assert!(
        s.focused().is_none(),
        "a click leaves the keyboard to the canvas"
    );
    s.tab(Tab::Forward);
    for _ in 0..40 {
        if s.focused().is_some_and(|n| n.name == "Online shop System") {
            break;
        }
        s.tab(Tab::Forward);
    }
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Online shop System"
    );
    press(&mut s, Key::Down);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Shopper Person"
    );
    press(&mut s, Key::Down);
    press(&mut s, Key::Right);
    assert!(s.has("order.paid Component"));
    press(&mut s, Key::Right);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "order.paid Component"
    );
    press(&mut s, Key::Left);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Order events Queue"
    );
    press(&mut s, Key::Left);
    assert!(!s.has("order.paid Component"));
}

#[test]
fn the_links_of_a_box_are_listed_and_followed() {
    let mut s = shop();
    s.select(&["Orders service"]);
    assert!(s.has("1 inbound, 2 outbound"));
    s.click("1 inbound, 2 outbound");
    for heading in ["Links of Orders service", "Inbound (1)", "Outbound (2)"] {
        assert!(s.has(heading), "{heading}");
    }
    let first = s
        .nodes()
        .into_iter()
        .find(|n| n.name.starts_with("Checkout page "))
        .expect("the outline has the checkout page");
    let at = first.rect.center();
    s.click_at(at.x, at.y);
    s.wait(2600.0);
    let n = s.ed.store().selected()[0];
    assert_eq!(&*s.ed.diagram()[n].id, "web_checkout");
    assert!(
        s.nodes()
            .iter()
            .any(|n| n.role == Role::TreeItem && n.on == Some(true))
    );
}

#[test]
fn the_right_click_menu_does_things() {
    let mut s = shop();
    let at = s.place("Orders service");
    let before = count(&s);
    s.right_click_at(at.x, at.y);
    assert!(s.has("Duplicate"));
    let offered = names(&s, Role::MenuItem);
    assert_eq!(offered[..2], ["Zoom in", "Rename"]);
    s.click("Rename");
    assert!(s.has("Edit text"));
    press(&mut s, Key::Escape);
    s.right_click_at(at.x, at.y);
    let menu_duplicate = s
        .nodes()
        .into_iter()
        .find(|n| n.role == Role::MenuItem && n.name == "Duplicate")
        .expect("the menu has Duplicate");
    s.click_at(
        menu_duplicate.rect.center().x,
        menu_duplicate.rect.center().y,
    );
    assert!(count(&s) > before);
    s.right_click_at(at.x, at.y);
    press(&mut s, Key::Escape);
    assert_eq!(names(&s, Role::MenuItem), [] as [std::string::String; 0]);
}

#[test]
fn the_text_field_on_the_canvas_takes_typing_at_once() {
    let mut s = shop();
    s.select(&["Card provider"]);
    press(&mut s, Key::F2);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Edit text"
    );
    assert!(s.ui.typing(&s.ctx));
    // All of it is selected, so typing replaces it.
    s.type_text("Bank");
    press(&mut s, Key::Enter);
    assert!(!s.has("Edit text"));
    let n = s.ed.store().selected()[0];
    assert_eq!(s.ed.diagram()[n].name, "Bank");
    press(&mut s, Key::F2);
    s.type_text("Nothing");
    press(&mut s, Key::Escape);
    assert_eq!(s.ed.diagram()[n].name, "Bank");
    // A click elsewhere keeps what was typed.
    press(&mut s, Key::F2);
    s.type_text("Kept");
    s.click_at(700.0, 690.0);
    assert!(!s.has("Edit text"));
    assert_eq!(s.ed.diagram()[n].name, "Kept");
}

#[test]
fn the_field_sits_on_the_text_of_the_box() {
    let mut s = shop();
    s.select(&["Card provider"]);
    press(&mut s, Key::F2);
    let field = s.ed.text_field().expect("a text is being typed").clone();
    let shown = s.get("Edit text").rect;
    assert!((shown.left() - (field.rect.x as f32 + 8.0)).abs() < 1.5);
    assert!((shown.top() - (field.rect.y as f32 + 4.0)).abs() < 1.5);
}

#[test]
fn input_methods_write_into_the_fields() {
    let mut s = shop();
    s.select(&["Card provider"]);
    press(&mut s, Key::F2);
    #[expect(
        deprecated,
        reason = "egui still sends it, so the fields must cope with it"
    )]
    s.frame(vec![Event::Ime(ImeEvent::Enabled)]);
    s.frame(vec![Event::Ime(ImeEvent::Preedit {
        text: "にほ".into(),
        active_range_chars: None,
    })]);
    s.frame(vec![Event::Ime(ImeEvent::Commit("日本".into()))]);
    s.settle();
    assert_eq!(
        s.ed.text_field().expect("a text is being typed").text,
        "日本"
    );
}

#[test]
fn a_suggestion_is_shown_and_answered() {
    let mut s = shop();
    let suggest = |s: &mut Screen| {
        let now = s.now;
        s.ed.answer(
            &json!({"tool": "suggest_changes", "client": "A test", "args": {
                "summary": "To test", "replace": true,
                "changes": [
                    {"do": "add", "in": "#root", "name": "Fraud checks", "type": "service"},
                    {"do": "set", "box": "#orders", "name": "Order service"},
                ],
            }}),
            now,
        );
        s.wait(2500.0);
    };
    let before = count(&s);
    suggest(&mut s);
    assert!(s.has("A test suggests changes To test"));
    assert!(s.has("2 changes"));
    assert!(!s.nodes().iter().any(|n| n.role == Role::ListItem));
    s.click("2 changes");
    assert_eq!(
        s.nodes()
            .iter()
            .filter(|n| n.role == Role::ListItem)
            .count(),
        2
    );
    s.click("Hide");
    assert!(s.has("Show"));
    s.click("Reject");
    assert!(!s.has("2 changes"));
    assert_eq!(count(&s), before);
    suggest(&mut s);
    s.click("Accept");
    assert_eq!(count(&s), before + 1);
}

#[test]
fn tab_goes_through_the_page_and_escape_gives_it_back() {
    let mut s = shop();
    let mut order = Vec::new();
    for _ in 0..5 {
        s.tab(Tab::Forward);
        order.push(s.focused().map_or_default(|n| n.name));
    }
    assert_eq!(order[..4], ["Menu", "Shapes", "Outline", "Online shop"]);
    s.tab(Tab::Back);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        order[3]
    );
    // Enter presses what has the keyboard, and does not reach the canvas.
    assert!(s.ui.takes_key(&s.ctx, Key::Enter, PLAIN));
    assert!(!s.ui.takes_key(&s.ctx, Key::Delete, PLAIN));
}

#[test]
fn a_menu_is_walked_with_the_arrows() {
    let mut s = shop();
    s.click("Menu");
    for _ in 0..40 {
        s.tab(Tab::Forward);
        if s.focused().is_some_and(|n| n.name == "New…") {
            break;
        }
    }
    press(&mut s, Key::Down);
    assert_eq!(
        s.focused().expect("something has the keyboard").name,
        "Open…"
    );
    press(&mut s, Key::Up);
    press(&mut s, Key::Enter);
    assert!(s.has("Blank diagram Start from an empty canvas"));
}

#[test]
fn keys_typed_in_a_field_stay_there() {
    let mut s = shop();
    s.click("Search shapes and icons");
    assert!(s.ui.typing(&s.ctx));
    for key in [Key::Char('b'), Key::Delete, Key::Char(' '), Key::Left] {
        assert!(s.ui.takes_key(&s.ctx, key, PLAIN), "{key:?}");
    }
    assert!(
        !s.ui.takes_key(&s.ctx, Key::Char('s'), CTRL),
        "saving works anywhere"
    );
    assert!(!s.ui.takes_key(&s.ctx, Key::Escape, PLAIN));
}

#[test]
fn the_pointer_over_a_panel_is_not_on_the_canvas() {
    let s = shop();
    assert!(s.ui.covers(&s.ctx, 100.0, 300.0), "the shapes");
    assert!(s.ui.covers(&s.ctx, 30.0, 30.0), "the bar");
    assert!(s.ui.covers(&s.ctx, 40.0, 760.0), "the tools");
    assert!(!s.ui.covers(&s.ctx, 640.0, 400.0));
    assert!(
        !s.ui.covers(&s.ctx, 640.0, 30.0),
        "between the buttons of the bar"
    );
}

#[test]
fn a_blank_diagram_and_tiny_windows_are_no_trouble() {
    for (w, h) in [(300.0, 100.0), (1.0, 1.0), (560.0, 800.0), (4000.0, 2000.0)] {
        let mut s = Screen::new(w, h, Diagram::blank());
        s.ui.open_start();
        s.settle();
        s.ui.open_shortcuts();
        s.settle();
        press(&mut s, Key::Escape);
        press(&mut s, Key::Escape);
        s.right_click_at(w / 2.0, h / 2.0);
    }
}

#[test]
fn characters_no_font_has_are_listed_until_one_is_added() {
    let mut s = shop();
    // The app's own symbols are drawn without a font.
    s.ui.toast("→ ← ⌘ ⌥ ⇧ ✓ ▾ ▸ × … ⌫ ⏎", s.now);
    s.settle();
    assert_eq!(s.ui.missing(), Vec::<char>::new());
    s.ui.toast("日本", s.now);
    s.settle();
    let missing = s.ui.missing();
    assert!(missing.is_empty() || missing == ['日', '本'], "{missing:?}");
}

/// The picture after a change under way must be the picture of a window that was always like that.
#[test]
fn changes_of_theme_scale_and_fonts_leave_no_old_letters() {
    use infinigram_app::ui::testing::Painter;
    if Painter::new().is_none() {
        return;
    }
    let font = include_bytes!("../../../assets/fonts/jetbrains-mono-latin-400-normal.ttf");
    for change in ["theme", "scale", "font"] {
        for open in ["shapes", "find", "menu"] {
            let set_up = |s: &mut Screen| match open {
                "find" => {
                    s.click("Find");
                    s.type_text("order");
                }
                "menu" => s.click("Menu"),
                _ => {}
            };
            let apply = |s: &mut Screen| match change {
                "theme" => s.facts.dark = true,
                "scale" => s.set_scale(1.5),
                _ => s.ui.add_font("another", font.to_vec(), 0),
            };
            let mut after = shop();
            set_up(&mut after);
            let mut its_own = Painter::new().expect("there was an adapter a moment ago");
            after.render(&mut its_own);
            apply(&mut after);
            after.settle();
            let got = after.render(&mut its_own);
            let mut before = shop();
            apply(&mut before);
            before.settle();
            set_up(&mut before);
            // The carets blink by the clock.
            before.now = after.now - 16.0;
            before.settle();
            let want =
                before.render(&mut Painter::new().expect("there was an adapter a moment ago"));
            let off = |a: &Image| {
                a.rgba
                    .iter()
                    .zip(&want.rgba)
                    .filter(|(a, b)| a.abs_diff(**b) > 40)
                    .count()
            };
            // Only a caret may differ.
            assert!(off(&got) < 300, "{change} {open}: {}", off(&got));
        }
    }
}

#[test]
fn typing_replaces_the_text_however_it_arrives() {
    let text = |t: &str| Event::Text(t.to_owned());
    // In the very frame the field first shows.
    let mut s = shop();
    s.select(&["Card provider"]);
    s.ed.run(Command::Rename);
    s.ed.take_effects();
    s.frame(vec![text("B"), text("a")]);
    s.settle();
    assert_eq!(s.ed.text_field().expect("a text is being typed").text, "Ba");
    // With the button that made the field coming up after it.
    let mut s = shop();
    s.select(&["Card provider"]);
    press(&mut s, Key::F2);
    let at = egui::pos2(700.0, 690.0);
    s.frame(vec![Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    s.type_text("Bank");
    assert_eq!(
        s.ed.text_field().expect("a text is being typed").text,
        "Bank"
    );
}

#[test]
fn no_entry_of_the_right_click_menu_runs_into_its_keys() {
    for mac in [false, true] {
        let mut s = shop();
        s.facts.mac = mac;
        s.settle();
        for names in [&[][..], &["Storefront"], &["Storefront", "Mobile app"]] {
            s.select(names);
            s.ui.open_context_menu(&mut s.ed, 640.0, 300.0);
            s.settle();
            let entries: Vec<_> = s
                .nodes()
                .into_iter()
                .filter(|n| n.role == Role::MenuItem)
                .collect();
            assert!(!entries.is_empty());
            for e in entries {
                let room = e.rect.width() - 10.0 - 9.0;
                let words = s.ctx.fonts_mut(|f| {
                    let font = FontId::new(15.0, FontFamily::Proportional);
                    f.layout_no_wrap(e.name.clone(), font, Color32::WHITE)
                        .size()
                        .x
                });
                // The keys beside the longest entry, "⌘A" or "Ctrl+A", need at least 30 points.
                assert!(room >= words + 30.0, "{} in {}", e.name, e.rect.width());
            }
            press(&mut s, Key::Escape);
        }
    }
}
