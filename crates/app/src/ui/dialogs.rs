//! The windows that take over until they are answered: start, database schema, unsaved changes, connecting an AI,
//! and the keyboard shortcuts.

use egui::{
    Color32, Context, CursorIcon, Frame, Galley, Id, Margin, Order, Rect, Response, Sense,
    TextBuffer, TextEdit, Ui as Egui, WidgetInfo, pos2, vec2,
};
use std::sync::Arc;

use egui::accesskit::Role;
use infinigram_editor::{Editor, Shortcut};

use super::kit::{self, Area, BODY, Button, Face, Kit, Lines, Look, Reach, SMALL, Scrolls, Type};
use super::{Ask, Facts, Ui, Unsaved};

/// One of the windows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Dialog {
    Start,
    Sql,
    Unsaved,
    Connect,
    Keys,
}

impl Dialog {
    fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Sql => "sql",
            Self::Unsaved => "unsaved",
            Self::Connect => "connect",
            Self::Keys => "keys",
        }
    }

    /// The width it takes in a window this wide, and the room inside its border.
    fn frame(self, screen: f32) -> (f32, f32) {
        let (width, of, pad) = match self {
            Self::Start => (620.0, 0.94, 28.0),
            Self::Sql => (680.0, 0.94, 22.0),
            _ => (520.0, 0.92, 22.0),
        };
        (f32::min(width, screen * of).min(screen - 38.0), pad)
    }

    /// The control that has the keyboard when it opens.
    fn first(self) -> Id {
        kit::id(match self {
            Self::Start => "sblank",
            Self::Sql => "sqltext",
            Self::Unsaved => "unsaved-no",
            Self::Connect => "cshow",
            Self::Keys => "kclose",
        })
    }
}

/// A window that is open.
#[derive(Debug)]
struct Opened {
    dialog: Dialog,
    /// What had the keyboard before it.
    focus_before: Option<Id>,
}

/// Which window of those that are open one is.
#[derive(Clone, Copy)]
struct Layer {
    /// From the back.
    depth: usize,
    top: bool,
}

/// The windows that are open, the topmost last.
#[derive(Default, Debug)]
pub(crate) struct Dialogs {
    open: Vec<Opened>,
    sql: String,
    name: String,
    error: String,
    /// How much taller the SQL box was dragged.
    more: f32,
    /// The command was copied.
    copied: bool,
}

impl Dialogs {
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub(crate) fn open(&mut self, dialog: Dialog, from: Option<Id>, kit: &mut Kit) {
        if self.open.iter().any(|o| o.dialog == dialog) {
            return;
        }
        if dialog == Dialog::Connect {
            self.copied = false;
        }
        self.open.push(Opened {
            dialog,
            focus_before: from,
        });
        kit.focus_next = Some(dialog.first());
    }

    pub(crate) fn fill_sql(&mut self, text: &str, name: &str) {
        text.clone_into(&mut self.sql);
        name.clone_into(&mut self.name);
        self.error.clear();
    }

    pub(crate) fn close(&mut self, dialog: Dialog, kit: &mut Kit) {
        if let Some(i) = self.open.iter().position(|o| o.dialog == dialog) {
            kit.focus_next = self.open.remove(i).focus_before;
        }
    }

    /// Escape: the topmost goes away, and the question about unsaved changes is answered with "Cancel".
    pub(crate) fn cancel(&mut self, kit: &mut Kit) {
        let Some(&Opened { dialog: top, .. }) = self.open.last() else {
            return;
        };
        if top == Dialog::Unsaved {
            kit.asks.push(Ask::Unsaved(Unsaved::Cancel));
        }
        self.close(top, kit);
    }
}

/// One shortcut: its keys and what they do.
struct KeyRow {
    key: Arc<Galley>,
    does: Arc<Galley>,
    height: f32,
}

/// A piece of a window, with its margins.
struct Block {
    above: f32,
    height: f32,
    below: f32,
    part: Part,
}

enum Part {
    Words(Arc<Galley>, &'static str, Role),
    Choices,
    Recent,
    SqlName,
    SqlText,
    Error,
    Row(Vec<Press>),
    Command(Arc<Galley>),
    Allow,
    /// The shortcuts, and how wide the column of keys is.
    Keys(Vec<KeyRow>, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Press {
    ChooseSql,
    SqlCancel,
    SqlAdd,
    Discard,
    Stay,
    Save,
    Show,
    Extension,
    Copy,
    Close,
}

const CHOICES: [(&str, &str, &str); 4] = [
    ("sblank", "Blank diagram", "Start from an empty canvas"),
    ("ssample", "Sample shop", "Explore a finished example"),
    ("ssql", "Database schema", "Paste SQL and get an ERD"),
    ("sopen", "Open a file", "Continue with a saved diagram"),
];
const CHOICE: f32 = 78.4;
const CODE: Type = Type::new(Face::Mono, 14.0, 20.3);

fn words(
    layer: &Egui,
    above: f32,
    text: &'static str,
    font: Type,
    color: Color32,
    width: f32,
    below: f32,
) -> Block {
    let galley = kit::galley(layer, text, font, color, width);
    let role = if font.size > BODY.size {
        Role::Heading
    } else {
        Role::Paragraph
    };
    Block {
        above,
        height: kit::tall(&galley, font),
        below,
        part: Part::Words(galley, text, role),
    }
}

fn block(above: f32, height: f32, below: f32, part: Part) -> Block {
    Block {
        above,
        height,
        below,
        part,
    }
}

impl Dialog {
    fn title(self) -> &'static str {
        match self {
            Self::Start => "Infinigram",
            Self::Sql => "Import a database schema",
            Self::Unsaved => "Save your changes first?",
            Self::Connect => "Connect Claude",
            Self::Keys => "Keyboard shortcuts",
        }
    }
}

fn blocks(ui: &Ui, layer: &Egui, dialog: Dialog, facts: &Facts, width: f32) -> Vec<Block> {
    let palette = ui.kit.palette;
    let h2 = |layer: &Egui| {
        let font = Type::new(Face::Bold, 22.0, 31.9);
        words(layer, 0.0, dialog.title(), font, palette.ink, width, 12.0)
    };
    let h3 = |layer: &Egui, text| {
        let font = Type::new(Face::Bold, 17.0, 24.65);
        words(layer, 18.0, text, font, palette.ink, width, 4.0)
    };
    let paragraph = |layer: &Egui, text| words(layer, 0.0, text, BODY, palette.dim, width, 12.0);
    let row = |presses: &[Press]| block(14.0, 40.0, 0.0, Part::Row(presses.to_vec()));
    match dialog {
        Dialog::Start => {
            let font = Type::new(Face::Bold, 32.0, 33.6);
            let narrow = layer.ctx().content_rect().width() <= 600.0;
            let rows = if narrow { 4.0 } else { 2.0 };
            let mut out = vec![
                words(layer, 0.0, "Infinigram", font, palette.ink, width, 18.0),
                block(0.0, rows * (CHOICE + 10.0) - 10.0, 0.0, Part::Choices),
            ];
            let n = facts.recent.len().min(5);
            if n > 0 {
                let height = 24.65 + 6.0 + 40.0 * n as f32;
                out.push(block(22.0, height, 0.0, Part::Recent));
            }
            out
        }
        Dialog::Sql => {
            let mut out = vec![
                h2(layer),
                paragraph(
                    layer,
                    "Paste your CREATE TABLE statements, or choose a .sql file. PostgreSQL, MySQL, SQLite and SQL \
                     Server all work. Nothing leaves this computer.",
                ),
                block(0.0, 63.3, 10.0, Part::SqlName),
                block(0.0, 23.3 + 219.0 + ui.dialogs.more, 10.0, Part::SqlText),
            ];
            if !ui.dialogs.error.is_empty() {
                let font = Type::new(Face::Medium, 16.0, 23.2);
                let h = kit::tall(
                    &kit::galley(layer, &ui.dialogs.error, font, palette.hot, width),
                    font,
                );
                out.push(block(0.0, h, 12.0, Part::Error));
            }
            out.push(row(&[Press::ChooseSql, Press::SqlCancel, Press::SqlAdd]));
            out
        }
        Dialog::Unsaved => vec![
            h2(layer),
            paragraph(
                layer,
                "This diagram has changes that are not in a file yet.",
            ),
            row(&[Press::Discard, Press::Stay, Press::Save]),
        ],
        Dialog::Connect => {
            let command = kit::galley_anywhere(
                layer,
                &facts.claude.command,
                CODE,
                palette.ink,
                width - 20.0,
            );
            let code_h = kit::tall(&command, CODE) + 20.0;
            vec![
                h2(layer),
                paragraph(
                    layer,
                    "Claude can then read the diagram you have open, and suggest changes to it. Nothing changes \
                     until you accept. It can also save the diagram as an interactive HTML file when you ask. What \
                     Claude reads goes to Anthropic, like anything else you tell Claude.",
                ),
                h3(layer, "Claude Desktop"),
                paragraph(
                    layer,
                    "Opens the extension in Claude Desktop, where you choose Install. If nothing opens, drag the file \
                     into the Claude Desktop window.",
                ),
                row(&[Press::Show, Press::Extension]),
                h3(layer, "Claude Code"),
                paragraph(layer, "Run this once in a terminal."),
                block(0.0, code_h, 0.0, Part::Command(command)),
                row(&[Press::Copy]),
                block(20.0, 26.0, 0.0, Part::Allow),
                row(&[Press::Close]),
            ]
        }
        Dialog::Keys => {
            let bold = Type::new(Face::Bold, 16.0, 23.2);
            let list = infinigram_editor::shortcuts(facts.mac);
            let keys: Vec<_> = list
                .iter()
                .map(|line| kit::galley(layer, &line.keys, bold, palette.ink, f32::INFINITY))
                .collect();
            let column = keys.iter().map(|k| k.size().x).fold(0.0, f32::max);
            let rows: Vec<_> = keys
                .into_iter()
                .zip(&list)
                .map(|(k, Shortcut { does, .. })| {
                    let does = kit::galley(layer, does, BODY, palette.ink, width - column - 18.0);
                    let h = kit::tall(&does, BODY).max(BODY.line);
                    KeyRow {
                        key: k,
                        does,
                        height: h,
                    }
                })
                .collect();
            let height = rows.iter().map(|r| r.height + 6.0).sum::<f32>() - 6.0;
            vec![
                h2(layer),
                block(0.0, height, 18.0, Part::Keys(rows, column)),
                block(0.0, 40.0, 0.0, Part::Row(vec![Press::Close])),
            ]
        }
    }
}

pub(crate) fn show(ui: &mut Ui, ctx: &Context, editor: &mut Editor, facts: &Facts) {
    let open: Vec<Dialog> = ui.dialogs.open.iter().map(|o| o.dialog).collect();
    for (depth, dialog) in open.iter().enumerate() {
        let top = depth + 1 == open.len();
        window(ui, ctx, editor, facts, *dialog, Layer { depth, top });
    }
}

fn window(
    ui: &mut Ui,
    ctx: &Context,
    editor: &mut Editor,
    facts: &Facts,
    dialog: Dialog,
    Layer { depth, top }: Layer,
) {
    let screen = ctx.content_rect();
    // By depth, so that the one opened last is in front.
    let layer = kit::layer(ctx, Order::Tooltip, &format!("dialog{depth}"));
    if top {
        // Tab stays inside, and what is under it cannot be reached.
        ctx.memory_mut(|m| m.set_modal_layer(layer.layer_id()));
    }
    let palette = ui.kit.palette;
    layer.interact(
        screen,
        Id::unique(("ig-backdrop", dialog.key())),
        Sense::CLICK,
    );
    layer
        .painter()
        .rect_filled(screen, 0, Color32::from_black_alpha(0x66));

    let (width, pad) = dialog.frame(screen.width());
    let inner_w = width - 2.0 * (pad + 1.0);
    let blocks = blocks(ui, &layer, dialog, facts, inner_w);
    let mut content = 0.0;
    let mut under = 0.0f32;
    let mut places = Vec::with_capacity(blocks.len());
    for b in &blocks {
        // Margins between two pieces overlap, the larger one counting.
        content += if places.is_empty() {
            0.0
        } else {
            under.max(b.above)
        };
        places.push(content);
        content += b.height;
        under = b.below;
    }
    let content_all = content + 2.0 * pad;
    let height = (content_all + 2.0).min(screen.height() - 38.0);
    let outer = Rect::from_min_size(
        pos2(
            screen.center().x - width / 2.0,
            screen.center().y - height / 2.0,
        ),
        vec2(width, height),
    );
    ui.kit.covered.push(screen);
    kit::boxed(layer.painter(), outer, 10, palette.panel, palette.line, 1.0);
    let node = kit::describe(&layer, outer, dialog.key(), Role::Dialog, dialog.title());
    ctx.accesskit_node_builder(node, egui::accesskit::Node::set_modal);

    let inner = outer.shrink(1.0);
    let scroll = Id::unique(("ig-dialog", dialog.key()));
    let (list, offset) = ui
        .kit
        .scroll(&layer, inner, scroll, content_all, Scrolls::Dialog);
    let left = outer.left() + 1.0 + pad;
    let start = outer.top() + 1.0 + pad - offset;
    let mut pieces = Pieces {
        editor,
        facts,
        dialog,
        scroll,
        view: inner,
    };
    for (b, y) in blocks.into_iter().zip(places) {
        let r = Rect::from_min_size(pos2(left, start + y), vec2(inner_w, b.height));
        pieces.show(ui, &list, b.part, r);
    }
    ui.kit.scrollbar(&layer, inner, scroll, content_all);
}

/// What the pieces of one window are shown with.
struct Pieces<'frame> {
    editor: &'frame mut Editor,
    facts: &'frame Facts,
    dialog: Dialog,
    /// The list that scrolls, and where it shows.
    scroll: Id,
    view: Rect,
}

impl Pieces<'_> {
    fn show(&mut self, ui: &mut Ui, layer: &Egui, part: Part, r: Rect) {
        let (facts, dialog, scroll, view) = (self.facts, self.dialog, self.scroll, self.view);
        let ctx = layer.ctx().clone();
        let palette = ui.kit.palette;
        let follow = |ui: &mut Ui, response: &Response| ui.kit.follow(&ctx, scroll, view, response);
        match part {
            Part::Words(galley, text, role) => {
                layer.painter().galley(r.min, galley, palette.ink);
                kit::describe(layer, r, text, role, text);
            }
            Part::Choices => {
                let columns = if ctx.content_rect().width() <= 600.0 {
                    1
                } else {
                    2
                };
                let w = (r.width() - 10.0 * (columns - 1) as f32) / columns as f32;
                for (i, (key, name, about)) in CHOICES.into_iter().enumerate() {
                    let at = Rect::from_min_size(
                        pos2(
                            r.left() + (i % columns) as f32 * (w + 10.0),
                            r.top() + (i / columns) as f32 * (CHOICE + 10.0),
                        ),
                        vec2(w, CHOICE),
                    );
                    let response = ui.kit.control(layer, at, kit::id(key), Reach::Press);
                    follow(ui, &response);
                    let border = if response.hovered() {
                        palette.ink
                    } else {
                        palette.line
                    };
                    kit::boxed(layer.painter(), at, 6, palette.bg, border, 1.0);
                    let bold = Type::new(Face::Bold, 17.0, 24.65);
                    let small = Type::new(Face::Sans, 15.0, 21.75);
                    let inside = at.min + vec2(17.0, 15.0);
                    kit::text(layer, inside, name, bold, palette.ink, w - 34.0);
                    kit::text(
                        layer,
                        inside + vec2(0.0, 26.65),
                        about,
                        small,
                        palette.dim,
                        w - 34.0,
                    );
                    if ui.kit.ringed(&response) {
                        kit::ring(layer.painter(), at, 6, palette.hot);
                    }
                    response.widget_info(|| {
                        WidgetInfo::labeled(Role::Button, true, format!("{name} {about}"))
                    });
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        ui.kit.asks.push(match i {
                            0 => Ask::Blank,
                            1 => Ask::Sample,
                            2 => Ask::BlankWithSql,
                            _ => Ask::Open(None),
                        });
                    }
                }
            }
            Part::Recent => {
                let bold = Type::new(Face::Bold, 17.0, 24.65);
                kit::text(layer, r.min, "Recent", bold, palette.ink, f32::INFINITY);
                kit::describe(layer, r, "recent", Role::Group, "Recent");
                for (i, file) in facts.recent.iter().take(5).enumerate() {
                    let at = Rect::from_min_size(
                        pos2(r.left() - 8.0, r.top() + 30.65 + 40.0 * i as f32),
                        vec2(r.width(), 40.0),
                    );
                    let key = kit::id("recent").with(i);
                    let response = ui.kit.control(layer, at, key, Reach::Press);
                    follow(ui, &response);
                    if response.hovered() {
                        layer.painter().rect_filled(at, 6, palette.bg);
                    }
                    let name_w = kit::width(layer, &file.name, BODY).min(at.width() - 80.0);
                    let name = kit::elided(layer, &file.name, BODY, palette.ink, name_w + 0.5);
                    // Both sit at the top of their row, as in today's flex box.
                    layer
                        .painter()
                        .galley(at.min + vec2(8.0, 0.0), name, palette.ink);
                    let path = file.path.display().to_string();
                    let small = Type::new(Face::Sans, 13.0, 18.85);
                    // The end of a long path says more than its beginning.
                    let shown = kit::tail(layer, &path, small, at.width() - name_w - 32.0);
                    let w = kit::width(layer, &shown, small);
                    kit::text(
                        layer,
                        pos2(at.right() - 8.0 - w, at.top()),
                        &shown,
                        small,
                        palette.dim,
                        f32::INFINITY,
                    );
                    if ui.kit.ringed(&response) {
                        kit::ring(layer.painter(), at, 6, palette.hot);
                    }
                    response.widget_info(|| {
                        WidgetInfo::labeled(Role::Button, true, format!("{} {path}", file.name))
                    });
                    ui.kit.title(&response, &path);
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        ui.kit.asks.push(Ask::Open(Some(file.path.clone())));
                    }
                }
            }
            Part::SqlName => {
                kit::text(layer, r.min, "Name", SMALL, palette.dim, r.width());
                let at = Rect::from_min_max(pos2(r.left(), r.top() + 23.3), r.max);
                let response = ui.kit.field(
                    layer,
                    at,
                    kit::id("sqlname"),
                    &mut ui.dialogs.name,
                    "",
                    "Name",
                );
                follow(ui, &response);
            }
            Part::SqlText => {
                kit::text(layer, r.min, "SQL", SMALL, palette.dim, r.width());
                let at = Rect::from_min_max(pos2(r.left(), r.top() + 23.3), r.max);
                let area = Area {
                    id: kit::id("sqltext"),
                    hint: "CREATE TABLE orders ( … );",
                    name: "SQL",
                    font: CODE,
                    lines: Lines::Scroll,
                };
                let response = ui.kit.area(layer, at, &mut ui.dialogs.sql, area);
                follow(ui, &response);
                let drag = ui.kit.grip(layer, at, kit::id("sqltext"));
                ui.dialogs.more = (ui.dialogs.more + drag).clamp(0.0, 400.0);
            }
            Part::Error => {
                let font = Type::new(Face::Medium, 16.0, 23.2);
                kit::text(
                    layer,
                    r.min,
                    &ui.dialogs.error,
                    font,
                    palette.hot,
                    r.width(),
                );
                kit::describe(layer, r, "sqlerr", Role::Alert, &ui.dialogs.error);
            }
            Part::Row(presses) => {
                let n = presses.len() as f32;
                let w = (r.width() - 8.0 * (n - 1.0)) / n;
                for (i, press) in presses.into_iter().enumerate() {
                    let (key, text, look) = match press {
                        Press::ChooseSql => ("sqlfile", "Choose a file…", Look::Plain),
                        Press::SqlCancel => ("sqlno", "Cancel", Look::Plain),
                        Press::SqlAdd => ("sqlgo", "Add to diagram", Look::Go),
                        Press::Discard => ("unsaved-no", "Don't save", Look::Plain),
                        Press::Stay => ("unsaved-cancel", "Cancel", Look::Plain),
                        Press::Save => ("unsaved-save", "Save", Look::Go),
                        Press::Show => ("cshow", "Show the file", Look::Plain),
                        Press::Extension => ("copen", "Add to Claude Desktop", Look::Go),
                        Press::Copy if ui.dialogs.copied => ("ccopy", "Copied", Look::Plain),
                        Press::Copy => ("ccopy", "Copy the command", Look::Plain),
                        Press::Close if dialog == Dialog::Keys => ("kclose", "Close", Look::Plain),
                        Press::Close => ("cclose", "Close", Look::Plain),
                    };
                    // The button of the shortcuts window is only as wide as its word.
                    let w = if dialog == Dialog::Keys {
                        ui.kit.button_width(layer, text, BODY, 13.0)
                    } else {
                        w
                    };
                    let at = Rect::from_min_size(
                        pos2(r.left() + i as f32 * (w + 8.0), r.top()),
                        vec2(w, 40.0),
                    );
                    let response =
                        ui.kit
                            .button(layer, at, kit::id(key), Button::new(text).look(look));
                    follow(ui, &response);
                    if response.clicked() {
                        pressed(ui, self.editor, facts, dialog, press);
                        ctx.request_repaint();
                    }
                }
            }
            Part::Command(command) => {
                kit::boxed(layer.painter(), r, 5, palette.bg, palette.line, 1.0);
                // A click selects all of it, as the whole command is what is wanted.
                let mut child = kit::child(layer, r.shrink(10.0), kit::id("ccommand-view"));
                child.set_clip_rect(r.intersect(layer.clip_rect()));
                let text: &str = &facts.claude.command;
                let mut shown = text;
                let response = child.add(
                    TextEdit::multiline(&mut shown)
                        .id(kit::id("ccommand"))
                        .frame(Frame::NONE)
                        .margin(Margin::ZERO)
                        .desired_width(r.width() - 20.0)
                        .desired_rows(1)
                        .font(CODE.id())
                        .layouter(&mut |_: &Egui, _: &dyn TextBuffer, _: f32| Arc::clone(&command)),
                );
                if response.gained_focus() {
                    kit::select_all(&ctx, response.id, text.chars().count());
                }
            }
            Part::Allow => {
                let on = facts.claude.allowed;
                let response = ui.kit.checkbox(
                    layer,
                    r,
                    kit::id("callow"),
                    on,
                    "Let AI apps on this computer read the open diagram",
                );
                follow(ui, &response);
                if response.clicked() {
                    ui.kit.asks.push(Ask::AllowAi(!on));
                }
            }
            Part::Keys(rows, column) => {
                let mut y = r.top();
                for (i, row) in rows.into_iter().enumerate() {
                    let KeyRow {
                        key,
                        does,
                        height: h,
                    } = row;
                    let line = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h));
                    let words = format!("{}: {}", key.text(), does.text());
                    layer.painter().galley(line.min, key, palette.ink);
                    layer
                        .painter()
                        .galley(line.min + vec2(column + 18.0, 0.0), does, palette.ink);
                    kit::describe(layer, line, &format!("key{i}"), Role::ListItem, &words);
                    y += h + 6.0;
                }
            }
        }
    }
}

fn pressed(ui: &mut Ui, editor: &mut Editor, facts: &Facts, dialog: Dialog, press: Press) {
    let answer = |ui: &mut Ui, how: Unsaved| {
        ui.kit.asks.push(Ask::Unsaved(how));
        ui.dialogs.close(Dialog::Unsaved, &mut ui.kit);
    };
    match press {
        Press::ChooseSql => ui.kit.asks.push(Ask::ChooseSql),
        Press::SqlAdd => {
            let name = match ui.dialogs.name.trim() {
                "" => "Database",
                name => name,
            };
            match editor.import_sql(&ui.dialogs.sql, name) {
                Ok(()) => ui.dialogs.close(Dialog::Sql, &mut ui.kit),
                Err(error) => ui.dialogs.error = error.to_string(),
            }
        }
        Press::Discard => answer(ui, Unsaved::Discard),
        Press::Stay => answer(ui, Unsaved::Cancel),
        Press::Save => answer(ui, Unsaved::Save),
        Press::Show => ui.kit.asks.push(Ask::Extension { show: true }),
        Press::Extension => ui.kit.asks.push(Ask::Extension { show: false }),
        Press::Copy => {
            ui.kit.asks.push(Ask::Copy(facts.claude.command.clone()));
            ui.dialogs.copied = true;
        }
        Press::SqlCancel | Press::Close => ui.dialogs.close(dialog, &mut ui.kit),
    }
}
