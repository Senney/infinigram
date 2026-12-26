//! The panel of shapes and icons on the left.

use egui::text::LayoutJob;
use egui::{
    Align, Color32, Context, CursorIcon, Galley, Id, Order, Pos2, Rect, TextFormat, Ui as Egui,
    WidgetInfo, pos2, vec2,
};
use std::sync::Arc;

use egui::accesskit::Role;
use infinigram_core::library::LibraryItem;
use infinigram_draw::pt;
use infinigram_editor::{Command, Editor};

use super::kit::{self, BODY, Button, Face, Reach, Scrolls, Shade, Type};
use super::{Ask, Ui};

#[derive(Default, Debug)]
pub(crate) struct State {
    query: String,
    drag: Option<Drag>,
    cache: Option<Cache>,
    picking: bool,
}

impl State {
    /// A shape is on its way to the canvas.
    pub(crate) fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.moving)
    }
}

#[derive(Debug)]
struct Drag {
    item: LibraryItem,
    from: Pos2,
    moving: bool,
}

/// What the panel lists, laid out. Made anew when something it shows has changed.
#[derive(Debug)]
struct Cache {
    of: Shown,
    rows: Vec<Placed>,
    height: f32,
}

/// What the list was laid out from.
#[derive(PartialEq, Debug)]
struct Shown {
    query: String,
    revision: u64,
    picking: bool,
    selected: usize,
    dark: bool,
    letters: u64,
}

/// A row, how far down the list it is and how tall.
#[derive(Debug)]
struct Placed {
    y: f32,
    height: f32,
    row: Row,
}

#[derive(Debug)]
enum Row {
    Title(&'static str),
    /// Only words and places are kept: letters are laid out when drawn, as the fonts' pictures may change.
    Tiles(Vec<(usize, LibraryItem)>),
    Words(String),
    NoIcon(f32),
    AddOwn(f32),
}

/// The box of a side panel.
pub(crate) fn side(screen: Rect) -> Rect {
    let bottom = if screen.width() <= 760.0 { 134.0 } else { 76.0 };
    Rect::from_min_max(
        pos2(12.0, 64.0),
        pos2(276.0, (screen.bottom() - bottom).max(128.0)),
    )
}

const TILE: f32 = 78.0;
const LABEL: Type = Type::new(Face::Sans, 13.0, 14.95);

/// The words under a tile, centred on where it is drawn.
fn label(layer: &Egui, name: &str, ink: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = TILE - 6.0;
    job.halign = Align::Center;
    job.append(
        name,
        0.0,
        TextFormat {
            font_id: LABEL.id(),
            color: ink,
            line_height: Some(LABEL.line),
            ..Default::default()
        },
    );
    layer.fonts_mut(|f| f.layout_job(job))
}

/// The rows of the list, and the height of them all.
fn lay_out(ui: &mut Ui, layer: &Egui, editor: &Editor) -> (Vec<Placed>, f32) {
    let shelf = editor.shelf(&ui.shapes.query);
    let palette = ui.kit.palette;
    let mut rows = Vec::new();
    let mut y = 0.0;
    let mut push = |y: &mut f32, above: f32, h: f32, below: f32, row: Row| {
        *y += above;
        rows.push(Placed {
            y: *y,
            height: h,
            row,
        });
        *y += h + below;
    };
    let words = |layer: &Egui, s: &str| kit::galley(layer, s, BODY, palette.ink, 242.0);
    if let Some(prompt) = &shelf.prompt {
        let h = words(layer, prompt).size().y;
        push(&mut y, 16.0, h, 16.0, Row::Words(prompt.clone()));
        let w = ui.kit.button_width(layer, "No icon", BODY, 13.0);
        push(&mut y, 0.0, 40.0, 0.0, Row::NoIcon(w));
    }
    let mut n = 0;
    for (i, section) in shelf.sections.into_iter().enumerate() {
        let above = if i == 0 && shelf.prompt.is_none() {
            2.0
        } else {
            12.0
        };
        push(&mut y, above, 20.3, 4.0, Row::Title(section.title));
        let mut items = section.items.into_iter().peekable();
        while items.peek().is_some() {
            let row: Vec<_> = items
                .by_ref()
                .take(3)
                .map(|item| {
                    n += 1;
                    (n - 1, item)
                })
                .collect();
            let h = row
                .iter()
                .map(|(_, item)| 44.0 + label(layer, &item.name, palette.ink).size().y)
                .fold(70.0, f32::max);
            let gap = if items.peek().is_some() { 4.0 } else { 0.0 };
            push(&mut y, 0.0, h, gap, Row::Tiles(row));
        }
    }
    if let Some(more) = &shelf.more {
        let h = words(layer, more).size().y;
        push(&mut y, 16.0, h, 16.0, Row::Words(more.clone()));
    }
    if shelf.add_own {
        let w = ui.kit.button_width(layer, "Add your own…", BODY, 13.0);
        push(&mut y, 0.0, 40.0, 4.0, Row::AddOwn(w));
    }
    if let Some(nothing) = shelf.nothing {
        let h = words(layer, nothing).size().y;
        push(&mut y, 16.0, h, 16.0, Row::Words(nothing.to_owned()));
    }
    (rows, y)
}

pub(crate) fn show(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let ctx = layer.ctx().clone();
    let outer = side(ctx.content_rect());
    ui.kit.panel(layer, outer, 8, "shapes", Shade::Flat);
    kit::describe(layer, outer, "shapes-node", Role::Complementary, "Shapes");
    let inner = outer.shrink(11.0);
    let picking = editor.picking_icon();
    // The search starts afresh when picking an icon begins, and again when it is over.
    if picking != ui.shapes.picking {
        ui.shapes.query.clear();
    }
    ui.shapes.picking = picking;

    let search = Rect::from_min_size(inner.min, vec2(inner.width(), 40.0));
    let response = ui.kit.field(
        layer,
        search,
        kit::id("lq"),
        &mut ui.shapes.query,
        "Search 2,000+ icons",
        "Search shapes and icons",
    );
    let scroll = Id::unique("ig-shapes");
    if response.changed() {
        ui.kit.rewind(&ctx, scroll);
    }

    let selected = editor
        .store()
        .selected()
        .first()
        .map_or(0, |b| egui::util::hash(b) as usize);
    let of = Shown {
        query: ui.shapes.query.clone(),
        revision: editor.diagram().rev(),
        picking,
        selected,
        dark: ui.kit.palette.dark,
        letters: ui.kit.letters(&ctx),
    };
    let cache = match ui.shapes.cache.take() {
        Some(c) if c.of == of => c,
        _ => {
            let (rows, height) = lay_out(ui, layer, editor);
            Cache { of, rows, height }
        }
    };

    let view = Rect::from_min_max(pos2(inner.left(), search.bottom() + 8.0), inner.max);
    let (list, offset) = ui
        .kit
        .scroll(layer, view, scroll, cache.height, Scrolls::Panel);
    let top = view.top() - offset;
    let palette = ui.kit.palette;
    let left = view.left();
    for Placed { y, height: h, row } in &cache.rows {
        let r = Rect::from_min_size(pos2(left, top + y), vec2(view.width(), *h));
        // A little beyond the edges, so that Tab can go on past them.
        if r.bottom() < view.top() - 80.0 || r.top() > view.bottom() + 80.0 {
            continue;
        }
        match row {
            Row::Title(title) => {
                kit::text(
                    &list,
                    r.min + vec2(2.0, 0.0),
                    title,
                    Type::new(Face::Bold, 14.0, 20.3),
                    palette.ink,
                    f32::INFINITY,
                );
                kit::describe(&list, r, title, Role::Heading, title);
            }
            Row::Words(words) => {
                kit::text(&list, r.min, words, BODY, palette.ink, view.width());
                kit::describe(&list, r, words, Role::Paragraph, words);
            }
            Row::NoIcon(w) => {
                let at = Rect::from_min_size(r.min, vec2(*w, 40.0));
                let response = ui
                    .kit
                    .button(&list, at, kit::id("noicon"), Button::new("No icon"));
                ui.kit.follow(&ctx, scroll, view, &response);
                if response.clicked() {
                    editor.run(Command::RemoveIcon);
                    ctx.request_repaint();
                }
            }
            Row::AddOwn(w) => {
                let at = Rect::from_min_size(r.min, vec2(*w, 40.0));
                let b = Button::new("Add your own…").tip("SVG, pictures, or an Excalidraw library");
                let response = ui.kit.button(&list, at, kit::id("addicons"), b);
                ui.kit.follow(&ctx, scroll, view, &response);
                if response.clicked() {
                    ui.kit.asks.push(Ask::ChooseIcons);
                }
            }
            Row::Tiles(tiles) => {
                for (col, (n, item)) in tiles.iter().enumerate() {
                    let at = Rect::from_min_size(
                        pos2(left + col as f32 * (TILE + 4.0), r.top()),
                        vec2(TILE, *h),
                    );
                    let key = Id::unique(("ig-tile", n));
                    let response = ui.kit.control(&list, at, key, Reach::Press);
                    ui.kit.follow(&ctx, scroll, view, &response);
                    if response.hovered() {
                        list.painter().rect_filled(at, 6, palette.bg);
                    }
                    let icon = Rect::from_min_size(
                        pos2(at.center().x - 13.0, at.top() + 8.0),
                        vec2(26.0, 26.0),
                    );
                    picture(ui, &list, icon, item, 1.0);
                    list.painter().galley(
                        pos2(at.center().x, at.top() + 38.0),
                        label(&list, &item.name, palette.ink),
                        palette.ink,
                    );
                    if ui.kit.ringed(&response) {
                        kit::ring(list.painter(), at, 6, palette.hot);
                    }
                    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &item.name));
                    ui.kit.title(&response, &item.name);
                    let response = response.on_hover_cursor(CursorIcon::Grab);
                    if response.is_pointer_button_down_on()
                        && ui.shapes.drag.is_none()
                        && let Some(from) = ctx.input(|i| i.pointer.press_origin())
                    {
                        ui.shapes.drag = Some(Drag {
                            item: item.clone(),
                            from,
                            moving: false,
                        });
                    }
                    let dragged = ui.shapes.drag.as_ref().is_some_and(|d| d.moving);
                    if response.clicked() && !dragged {
                        editor.pick_item(item);
                        ctx.request_repaint();
                    }
                }
            }
        }
    }
    ui.kit.scrollbar(layer, view, scroll, cache.height);
    ui.shapes.cache = Some(cache);
}

fn picture(ui: &mut Ui, layer: &Egui, at: Rect, item: &LibraryItem, alpha: f32) {
    let ink = ui.kit.palette.ink.gamma_multiply(alpha);
    match (&item.src, &item.icon) {
        (Some(src), _) => {
            let key = item.image.as_deref().unwrap_or(&item.name);
            ui.kit.icons.picture(layer.painter(), at, key, src, alpha);
        }
        (None, Some(icon)) => ui.kit.icon(layer.painter(), at, icon, ink),
        (None, None) => {}
    }
}

/// The shape under the pointer while it is dragged, and what happens when it is let go. After every panel, so
/// that it is known what lies under it.
pub(crate) fn ghost(ui: &mut Ui, ctx: &Context, editor: &mut Editor) {
    let Some(mut drag) = ui.shapes.drag.take() else {
        return;
    };
    let (at, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    if let Some(at) = at {
        // No ghost while an icon is picked: a tile can only be clicked then.
        drag.moving |= at.distance(drag.from) > 6.0 && !editor.picking_icon();
        if drag.moving && down {
            let top = kit::layer(ctx, Order::Tooltip, "ghost");
            let icon = Rect::from_min_size(at - vec2(22.0, 22.0), vec2(18.0, 18.0));
            picture(ui, &top, icon, &drag.item, 0.8);
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
        if drag.moving && !down && !ui.kit.covered.iter().any(|r| r.contains(at)) {
            editor.stop();
            editor.drop_item(&drag.item, pt(f64::from(at.x), f64::from(at.y)));
            ui.surrender = true;
            ctx.request_repaint();
        }
    }
    if down {
        ui.shapes.drag = Some(drag);
    }
}
