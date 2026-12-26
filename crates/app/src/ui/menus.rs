//! The menu, the find box and the right-click menu.

use egui::accesskit::Role;
use egui::{Id, Key, Pos2, Rect, Ui as Egui, WidgetInfo, pos2, vec2};
use infinigram_editor::{Command, Editor, ExportKind, Found, Item};
use std::mem;

use super::dialogs::Dialog;
use super::kit::{self, BODY, Button, Face, Look, Reach, SMALL, Scrolls, Shade, Type};
use super::{Ask, Facts, Popup, ThemeChoice, Ui};
use infinigram_desk::files::SaveKind;

/// An open right-click menu.
#[derive(Debug)]
pub(crate) struct Menu {
    pub at: Pos2,
    pub items: Vec<Item>,
}

/// The query and the state the results were worked out in.
#[derive(PartialEq, Debug)]
struct Searched {
    query: String,
    revision: u64,
    letters: u64,
}

/// A result, and the height of its row.
#[derive(Debug)]
struct Hit {
    found: Found,
    height: f32,
}

/// What is typed in the find box and what fits it.
#[derive(Default, Debug)]
pub(crate) struct Find {
    query: String,
    marked: usize,
    /// What the results are for.
    of: Option<Searched>,
    hits: Vec<Hit>,
    started: bool,
}

/// Where the menu is scrolled to.
fn menu_scroll() -> Id {
    Id::unique("ig-menu-scroll")
}

/// The menu was opened or closed: it starts from the top.
pub(crate) fn opened(ui: &mut Ui) {
    let ctx = ui.ctx.clone();
    ui.kit.rewind(&ctx, menu_scroll());
}

#[derive(Clone, Copy)]
enum Entry {
    Name,
    Do(&'static str, &'static str),
    Rule,
    Wheel,
    Colours,
    Auto,
}

impl Entry {
    fn height(self) -> f32 {
        match self {
            Self::Name | Self::Wheel | Self::Colours => 63.3,
            Self::Do(..) => 40.0,
            Self::Rule => 13.0,
            Self::Auto => 36.0,
        }
    }
}

const HTML_TIP: &str =
    "One file with the whole diagram, to explore in any browser. It cannot be edited.";

pub(crate) fn menu(ui: &mut Ui, layer: &Egui, editor: &mut Editor, facts: &Facts) {
    use Entry::{Auto, Colours, Do, Name, Rule, Wheel};
    if !matches!(ui.popup, Some(Popup::Menu)) {
        return;
    }
    let mut entries = vec![
        Name,
        Do("new", "New…"),
        Do("open", "Open…"),
        Do("save", "Save"),
        Do("saveas", "Save as…"),
        Rule,
        Do("sql", "Import a database schema…"),
        Do("icons", "Add your own icons…"),
        Do("html", "Export as interactive HTML"),
        Do("svg", "Export this view as SVG"),
        Do("png", "Export this view as PNG"),
        Rule,
        Do("connect", "Connect Claude…"),
        Do("above", "Add a level above"),
        Do("tour", "Play a tour of this diagram"),
        Rule,
        Wheel,
        Colours,
        Do("keys", "Keyboard shortcuts"),
    ];
    let update = facts.update.menu.as_deref();
    if update.is_some() {
        entries.extend([Rule, Do("update", ""), Auto]);
    }
    let content: f32 = entries.iter().map(|e| e.height()).sum();
    let screen = layer.ctx().content_rect();
    let height = (content + 22.0).min(screen.height() - 150.0).max(60.0);
    let outer = Rect::from_min_size(pos2(12.0, 64.0), vec2(300.0, height));
    ui.kit.panel(layer, outer, 8, "menu", Shade::Cast);
    kit::describe(layer, outer, "menu-node", Role::Menu, "Menu");
    let inner = outer.shrink(1.0);
    let (list, offset) = ui
        .kit
        .scroll(layer, inner, menu_scroll(), content + 20.0, Scrolls::Panel);
    let palette = ui.kit.palette;
    let left = outer.left() + 11.0;
    let width = 278.0;
    let mut y = outer.top() + 11.0 - offset;
    let mut ids = Vec::new();
    let mut chosen = None;
    for entry in entries {
        let r = Rect::from_min_size(pos2(left, y), vec2(width, entry.height()));
        y = r.bottom();
        let below = |h: f32| Rect::from_min_size(pos2(left, r.top() + 23.3), vec2(width, h));
        let label = |words: &str| {
            kit::text(&list, r.min, words, SMALL, palette.dim, f32::INFINITY);
        };
        match entry {
            Entry::Name => {
                label("Diagram name");
                let mut name = editor.diagram_name().to_owned();
                let response = ui.kit.field(
                    &list,
                    below(40.0),
                    kit::id("dname"),
                    &mut name,
                    "",
                    "Diagram name",
                );
                if response.changed() {
                    editor.run(Command::SetDiagramName(name));
                }
            }
            Entry::Do(key, text) => {
                let text = match key {
                    "update" => update.unwrap_or_default(),
                    _ => text,
                };
                let mut button = Button::new(text).look(Look::Menu);
                button.left = Some(10.0);
                button.radius = Some(6);
                button.role = Some(Role::MenuItem);
                button.tip = (key == "html").then_some(HTML_TIP);
                let item = kit::id(key).with("menu");
                ids.push(item);
                let response = ui.kit.button(&list, r, item, button);
                ui.kit.follow(layer.ctx(), menu_scroll(), inner, &response);
                if response.clicked() {
                    chosen = Some(key);
                }
            }
            Entry::Rule => {
                list.painter().rect_filled(
                    Rect::from_min_size(pos2(left, r.top() + 6.0), vec2(width, 1.0)),
                    0,
                    palette.line,
                );
            }
            Entry::Wheel => {
                label("Scrolling");
                let now = usize::from(editor.wheel_pans());
                let picked = ui.kit.select(
                    &list,
                    below(40.0),
                    kit::id("wheel"),
                    &["Zooms", "Pans"],
                    now,
                    "Scrolling",
                );
                if let Some(i) = picked {
                    editor.set_wheel_pans(i == 1);
                    ui.kit.asks.push(Ask::WheelChanged);
                }
            }
            Entry::Colours => {
                label("Colours");
                let all = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];
                let now = all.iter().position(|&t| t == facts.theme).unwrap_or(0);
                let picked = ui.kit.select(
                    &list,
                    below(40.0),
                    kit::id("theme"),
                    &["Same as this computer", "Light", "Dark"],
                    now,
                    "Colours",
                );
                if let Some(i) = picked {
                    ui.kit.asks.push(Ask::Theme(all[i]));
                }
            }
            Entry::Auto => {
                let row = Rect::from_min_size(pos2(left + 9.0, r.top() + 4.0), vec2(260.0, 26.0));
                let on = facts.update.automatic;
                let response =
                    ui.kit
                        .checkbox(&list, row, kit::id("auto"), on, "Update automatically");
                if response.clicked() {
                    ui.kit.asks.push(Ask::AutoUpdate(!on));
                }
            }
        }
    }
    ui.kit
        .scrollbar(layer, inner, menu_scroll(), content + 20.0);
    ui.kit.walk(layer.ctx(), &ids);
    let Some(chosen) = chosen else { return };
    ui.popup = None;
    ui.kit.list = None;
    match chosen {
        "new" => ui.open(Dialog::Start),
        "open" => ui.kit.asks.push(Ask::Open(None)),
        "save" => ui.kit.asks.push(Ask::Save(SaveKind::Save)),
        "saveas" => ui.kit.asks.push(Ask::Save(SaveKind::SaveAs)),
        "sql" => ui.open_sql("", "Database"),
        "icons" => ui.kit.asks.push(Ask::ChooseIcons),
        "html" => ui.kit.asks.push(Ask::Export(ExportKind::Html)),
        "svg" => ui.kit.asks.push(Ask::Export(ExportKind::Svg)),
        "png" => ui.kit.asks.push(Ask::Export(ExportKind::Png)),
        "connect" => ui.open_connect(),
        "above" => editor.run(Command::LevelAbove),
        "tour" => editor.run(Command::Tour),
        "keys" => ui.open_shortcuts(),
        _ => ui.kit.asks.push(Ask::CheckForUpdate),
    }
}

pub(crate) fn find(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let Some(Popup::Find(find)) = &mut ui.popup else {
        return;
    };
    let mut find = mem::take(find);
    let screen = layer.ctx().content_rect();
    let width = 520f32.min(screen.width() - 24.0);
    let left = screen.center().x - width / 2.0;
    let field = kit::id("q");
    if !find.started {
        find.started = true;
        ui.kit.focus_next = Some(field);
        ui.kit.rewind(layer.ctx(), Id::unique("ig-hits"));
    }
    // Before the field sees the keys.
    let ctx = layer.ctx().clone();
    let typing = ctx.memory(|m| m.has_focus(field));
    let (mut down, mut up, mut enter) = (false, false, false);
    if typing {
        down = kit::key(&ctx, Key::ArrowDown);
        up = kit::key(&ctx, Key::ArrowUp);
        enter = kit::key(&ctx, Key::Enter);
    }
    let rev = editor.diagram().rev();
    let inner_w = width - 22.0;
    let small = Type::new(Face::Sans, 13.0, 16.9);
    let name_type = Type::new(Face::Sans, 16.0, 20.8);
    let search = |layer: &Egui, editor: &Editor, q: &str| {
        editor
            .find(q)
            .into_iter()
            .map(|f| {
                let h =
                    14.0 + kit::galley(
                        layer,
                        &f.name,
                        name_type,
                        ui.kit.palette.ink,
                        inner_w - 20.0,
                    )
                    .size()
                    .y + kit::galley(layer, &f.about, small, ui.kit.palette.dim, inner_w - 20.0)
                        .size()
                        .y;
                Hit {
                    found: f,
                    height: h.max(40.0),
                }
            })
            .collect::<Vec<_>>()
    };
    let letters = ui.kit.letters(&ctx);
    if find
        .of
        .as_ref()
        .is_none_or(|of| of.query != find.query || of.revision != rev || of.letters != letters)
    {
        find.hits = search(layer, editor, &find.query);
        find.of = Some(Searched {
            query: find.query.clone(),
            revision: rev,
            letters,
        });
        find.marked = find.marked.min(find.hits.len().saturating_sub(1));
    }
    let total: f32 = find.hits.iter().map(|h| h.height).sum();
    let shown = if find.hits.is_empty() {
        BODY.line
    } else {
        total.min(320.0)
    };
    let outer = Rect::from_min_size(pos2(left, 68.0), vec2(width, 68.0 + shown));
    ui.kit.panel(layer, outer, 8, "find", Shade::Cast);
    kit::describe(layer, outer, "find-node", Role::Search, "Find");
    let at = Rect::from_min_size(outer.min + vec2(11.0, 11.0), vec2(inner_w, 40.0));
    let response = ui.kit.field(
        layer,
        at,
        field,
        &mut find.query,
        "Find a service, class, table…",
        "Find anything in the diagram",
    );
    if response.changed() {
        find.marked = 0;
        ui.kit.rewind(&ctx, Id::unique("ig-hits"));
        ctx.request_repaint();
    }
    let view = Rect::from_min_size(pos2(at.left(), at.bottom() + 6.0), vec2(inner_w, shown));
    let palette = ui.kit.palette;
    if find.hits.is_empty() {
        kit::text(
            layer,
            view.min,
            "Nothing with that name.",
            BODY,
            palette.ink,
            inner_w,
        );
        let line = Rect::from_min_size(view.min, vec2(inner_w, BODY.line));
        kit::describe(
            layer,
            line,
            "nothing",
            Role::Status,
            "Nothing with that name.",
        );
    }
    let scroll = Id::unique("ig-hits");
    if down && !find.hits.is_empty() {
        find.marked = (find.marked + 1).min(find.hits.len() - 1);
    }
    if up {
        find.marked = find.marked.saturating_sub(1);
    }
    let (list, offset) = ui.kit.scroll(layer, view, scroll, total, Scrolls::Panel);
    let mut y = view.top() - offset;
    let mut chosen = None;
    let mut ids = Vec::new();
    // The one the keyboard marks. None shows before an arrow key is used.
    let marking = find.marked > 0 || down || up;
    for (
        i,
        Hit {
            found: hit,
            height: h,
        },
    ) in find.hits.iter().enumerate()
    {
        let r = Rect::from_min_size(pos2(view.left(), y), vec2(inner_w, *h));
        y = r.bottom();
        if (down || up) && i == find.marked {
            ui.kit.reveal(&ctx, scroll, view, r);
        }
        if r.bottom() < view.top() - 60.0 || r.top() > view.bottom() + 60.0 {
            continue;
        }
        let key = Id::unique(("ig-hit", i));
        ids.push(key);
        let response = ui.kit.control(&list, r, key, Reach::Arrows);
        if response.hovered() || response.has_focus() || (marking && i == find.marked) {
            list.painter().rect_filled(r, 6, palette.bg);
        }
        let text_at = r.min + vec2(10.0, 7.0);
        let h = kit::text(
            &list,
            text_at,
            &hit.name,
            name_type,
            palette.ink,
            inner_w - 20.0,
        )
        .y;
        kit::text(
            &list,
            text_at + vec2(0.0, h),
            &hit.about,
            small,
            palette.dim,
            inner_w - 20.0,
        );
        if ui.kit.ringed(&response) {
            kit::ring(list.painter(), r.shrink(5.0), 4, palette.hot);
        }
        ui.kit.follow(&ctx, scroll, view, &response);
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("{}, {}", hit.name, hit.about))
        });
        if response.clicked() {
            chosen = Some(hit.node);
        }
    }
    ui.kit.scrollbar(layer, view, scroll, total);
    ui.kit.walk(&ctx, &ids);
    if enter {
        chosen = find.hits.get(find.marked).map(|hit| hit.found.node);
    }
    if let Some(n) = chosen {
        ui.popup = None;
        ui.surrender = true;
        editor.go_to(n);
        ctx.request_repaint();
    } else if let Some(Popup::Find(slot)) = &mut ui.popup {
        *slot = find;
    }
}

pub(crate) fn context(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let Some(Popup::Context(menu)) = &ui.popup else {
        return;
    };
    let height: f32 = menu
        .items
        .iter()
        .map(|i| match i {
            Item::Separator => 9.0,
            Item::Entry { .. } => 34.0,
        })
        .sum::<f32>()
        + 12.0;
    let screen = layer.ctx().content_rect();
    let font = Type::sans(15.0);
    let kbd = Type::new(Face::Sans, 13.0, 16.0);
    // As wide as today, or wider where an entry and its keys need it.
    let width = menu
        .items
        .iter()
        .map(|i| match i {
            Item::Separator => 0.0,
            Item::Entry { text, keys, .. } => {
                (kit::width(layer, text, font) + kit::width(layer, keys, kbd) + 47.0).ceil()
            }
        })
        .fold(216.0, f32::max);
    let at = pos2(
        menu.at.x.min(screen.right() - width - 8.0),
        menu.at.y.min(screen.bottom() - height - 8.0),
    );
    let outer = Rect::from_min_size(at, vec2(width, height));
    let items = menu.items.clone();
    ui.kit.panel(layer, outer, 8, "context", Shade::Cast);
    kit::describe(layer, outer, "context-node", Role::Menu, "Actions");
    let palette = ui.kit.palette;
    let mut y = outer.top() + 6.0;
    let mut ids = Vec::new();
    let mut chosen: Option<Command> = None;
    for (i, item) in items.into_iter().enumerate() {
        match item {
            Item::Separator => {
                layer.painter().rect_filled(
                    Rect::from_min_size(pos2(outer.left() + 6.0, y + 4.0), vec2(width - 12.0, 1.0)),
                    0,
                    palette.line,
                );
                y += 9.0;
            }
            Item::Entry {
                text,
                keys,
                command,
            } => {
                let r = Rect::from_min_size(pos2(outer.left() + 6.0, y), vec2(width - 12.0, 34.0));
                y += 34.0;
                let key = Id::unique(("ig-ctx", i));
                ids.push(key);
                let mut button = Button::new(text).look(Look::Menu);
                button.left = Some(10.0);
                button.font = Some(font);
                button.role = Some(Role::MenuItem);
                if ui.kit.button(layer, r, key, button).clicked() {
                    chosen = Some(command);
                }
                let w = kit::width(layer, &keys, kbd);
                kit::text(
                    layer,
                    pos2(r.right() - 9.0 - w, r.center().y - 8.0),
                    &keys,
                    kbd,
                    palette.dim,
                    f32::INFINITY,
                );
            }
        }
    }
    ui.kit.walk(layer.ctx(), &ids);
    // Down from nothing goes to the first.
    if layer.ctx().memory(egui::Memory::focused).is_none()
        && kit::key(layer.ctx(), Key::ArrowDown)
        && let Some(&first) = ids.first()
    {
        layer.ctx().memory_mut(|m| m.request_focus(first));
    }
    if let Some(command) = chosen {
        ui.popup = None;
        ui.surrender = true;
        editor.run(command);
        layer.ctx().request_repaint();
    }
}
