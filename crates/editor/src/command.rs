//! Everything that a key, a menu, the right-click menu or a button can do, the keys that do it, and the right-click
//! menu.

use std::sync::Arc;

use infinigram_core::model::{BoxId, BoxPatch, Color, EdgePatch, End, Kind, Op, Shape};
use infinigram_draw::Pt;
use infinigram_scene::Dot;

use crate::edit::Stack;
use crate::editor::History;
use crate::field::Typed;
use crate::{Cursor, Editor, Effect, ExportKind, Panel, Tool};

/// How much the zoom buttons zoom.
pub const ZOOM_BUTTON: f64 = 1.6;
/// How much the + and - keys zoom.
pub const ZOOM_KEY: f64 = 1.3;

/// A way of lining up or spacing the selected boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Left edges.
    Left,
    /// Centres, side to side.
    Center,
    /// Right edges.
    Right,
    /// Even gaps across.
    Across,
    /// Top edges.
    Top,
    /// Centres, up and down.
    Middle,
    /// Bottom edges.
    Bottom,
    /// Even gaps down.
    Down,
}

impl Align {
    /// In the order of the buttons.
    pub const ALL: [Self; 8] = [
        Self::Left,
        Self::Center,
        Self::Right,
        Self::Across,
        Self::Top,
        Self::Middle,
        Self::Bottom,
        Self::Down,
    ];

    /// What its button is called.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Left => "Left edges",
            Self::Center => "Centres, side to side",
            Self::Right => "Right edges",
            Self::Across => "Space evenly across",
            Self::Top => "Top edges",
            Self::Middle => "Centres, up and down",
            Self::Bottom => "Bottom edges",
            Self::Down => "Space evenly down",
        }
    }

    /// The name of its icon.
    #[must_use]
    pub fn icon(self) -> &'static str {
        match self {
            Self::Left => "align-start-vertical",
            Self::Center => "align-center-vertical",
            Self::Right => "align-end-vertical",
            Self::Across => "align-horizontal-space-between",
            Self::Top => "align-start-horizontal",
            Self::Middle => "align-center-horizontal",
            Self::Bottom => "align-end-horizontal",
            Self::Down => "align-vertical-space-between",
        }
    }
}

/// Something the person can do. Give it to [`Editor::run`].
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Take the last change back.
    Undo,
    /// Make it again.
    Redo,
    /// Copy the selected boxes.
    Copy,
    /// Copy them and delete them.
    Cut,
    /// Ask the window for what is on the clipboard.
    Paste,
    /// Make copies beside the selected boxes.
    Duplicate,
    /// Delete the selected boxes or arrow.
    Delete,
    /// Put the selected boxes in a new one. A single boundary with boxes in it is removed instead.
    Group,
    /// Line up or space the selected boxes.
    Align(Align),
    /// Draw the selected boxes last.
    BringToFront,
    /// Draw them first.
    SendToBack,
    /// Move the selection a step, or with nothing selected, the view.
    Nudge {
        /// -1, 0 or 1.
        dx: i8,
        /// -1, 0 or 1.
        dy: i8,
        /// How far.
        stride: Stride,
    },
    /// Arrange the selected boxes, or all on the level looked at.
    Tidy,
    /// Put the whole diagram in one box.
    LevelAbove,
    /// Fly to the whole diagram.
    Fit,
    /// Fly to a box.
    FlyTo(BoxId),
    /// Drop the selection and fly into a box.
    FlyInto(BoxId),
    /// Fly into the selected box, or name it if nothing can be in it.
    Enter,
    /// Fly out to the box around the one looked at.
    StepOut,
    /// Back out of what is going on: a text field, picking an icon, a tool, the selection, then a level.
    Escape,
    /// Zoom about the middle of the window.
    ZoomBy(f64),
    /// Select all boxes in the one looked at.
    SelectAll,
    /// Give the selection a colour, or the default one.
    SetColor(Option<Color>),
    /// Change what the selected box is.
    SetKind(Kind),
    /// Change its outline.
    SetShape(Option<Shape>),
    /// Rename it, as typed in the panel. Changes to one field undo as one step.
    SetName(String),
    /// Change its description.
    SetDescription(String),
    /// Change the code or notes in it.
    SetCode(String),
    /// Change the selected arrow's label.
    SetLabel(String),
    /// Change the diagram's name.
    SetDiagramName(String),
    /// Draw the selected arrow dashed or solid.
    SetDashed(bool),
    /// What is drawn where the selected arrow starts.
    SetTail(End),
    /// What is drawn where it ends.
    SetHead(End),
    /// Point it the other way.
    SwapDirection,
    /// Let it find its own way.
    AutomaticPath,
    /// Give it a point to pass.
    AddPoint {
        /// Where in its list of points.
        index: usize,
        /// The point, in the units it is kept in.
        at: Pt,
    },
    /// Take one of its points out.
    RemovePoint(usize),
    /// Type over the selected box's name.
    Rename,
    /// Pick an icon for the selected box, in the library.
    PickIcon,
    /// Take the icon away from the box an icon is being picked for.
    RemoveIcon,
    /// Pick a tool.
    Tool(Tool),
    /// Open the box that searches names.
    Find,
    /// Visit a few levels.
    Tour,
    /// Show the suggested changes.
    ShowSuggestion,
    /// Show the diagram as it is.
    HideSuggestion,
    /// Fly to the next place a suggestion changes.
    NextChange,
    /// Make the suggested changes.
    Accept,
    /// Drop them.
    Reject,
    /// Save.
    Save,
    /// Save under a new name.
    SaveAs,
    /// Open a diagram.
    Open,
    /// Start a new diagram.
    New,
    /// Make a picture or page.
    Export(ExportKind),
}

/// The keys held with a key or a button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Shift.
    pub shift: bool,
    /// Alt or Option.
    pub alt: bool,
    /// Control.
    pub ctrl: bool,
    /// The Command or Windows key.
    pub meta: bool,
}

/// A key, by what it types or what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A key that types a character. Letters can come in either case.
    Char(char),
    /// Escape.
    Escape,
    /// Enter or Return.
    Enter,
    /// Delete.
    Delete,
    /// Backspace.
    Backspace,
    /// F2.
    F2,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
}

/// A key with what has to be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// The key.
    pub key: Key,
    /// Control or Command is held.
    pub command: bool,
    /// Whether Shift has to be held or must not be. `None` when it does not matter.
    pub shift: Option<bool>,
}

const fn plain(key: Key) -> Chord {
    Chord {
        key,
        command: false,
        shift: None,
    }
}
const fn with_command(c: char) -> Chord {
    Chord {
        key: Key::Char(c),
        command: true,
        shift: None,
    }
}
/// The chord that is only typed with Shift.
const fn with_shift(mut chord: Chord) -> Chord {
    chord.shift = Some(true);
    chord
}
/// How far the arrow keys move something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stride {
    /// One unit.
    Small,
    /// Twenty times as far, with Shift.
    Big,
}

const fn nudge(key: Key, dx: i8, dy: i8, stride: Stride) -> Binding {
    bind(
        Chord {
            shift: Some(matches!(stride, Stride::Big)),
            ..plain(key)
        },
        Command::Nudge { dx, dy, stride },
    )
}

/// A key, and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    /// The key, with what is held.
    pub chord: Chord,
    /// What it does.
    pub command: Command,
}

const fn bind(chord: Chord, command: Command) -> Binding {
    Binding { chord, command }
}

/// Which key does what. The first that fits counts. Space held pans, and is not in the list.
pub const BINDINGS: &[Binding] = &[
    bind(with_command('k'), Command::Find),
    bind(with_shift(with_command('s')), Command::SaveAs),
    bind(with_command('s'), Command::Save),
    bind(with_command('o'), Command::Open),
    bind(with_command('n'), Command::New),
    bind(plain(Key::Escape), Command::Escape),
    bind(with_shift(with_command('z')), Command::Redo),
    bind(with_command('z'), Command::Undo),
    bind(with_command('y'), Command::Redo),
    bind(with_command('d'), Command::Duplicate),
    bind(with_command('g'), Command::Group),
    bind(with_command('a'), Command::SelectAll),
    bind(with_command('c'), Command::Copy),
    bind(with_command('x'), Command::Cut),
    bind(with_command('v'), Command::Paste),
    bind(with_shift(plain(Key::Char('t'))), Command::Tidy),
    bind(plain(Key::Char('v')), Command::Tool(Tool::Move)),
    bind(plain(Key::Char('b')), Command::Tool(Tool::Box)),
    bind(plain(Key::Char('a')), Command::Tool(Tool::Arrow)),
    bind(plain(Key::Char('t')), Command::Tool(Tool::Text)),
    bind(plain(Key::Char('p')), Command::Tool(Tool::Pen)),
    bind(plain(Key::Delete), Command::Delete),
    bind(plain(Key::Backspace), Command::Delete),
    bind(plain(Key::F2), Command::Rename),
    bind(plain(Key::Enter), Command::Enter),
    bind(plain(Key::Char('+')), Command::ZoomBy(ZOOM_KEY)),
    bind(plain(Key::Char('=')), Command::ZoomBy(ZOOM_KEY)),
    bind(plain(Key::Char('-')), Command::ZoomBy(1.0 / ZOOM_KEY)),
    bind(plain(Key::Char('0')), Command::Fit),
    bind(plain(Key::Char(']')), Command::BringToFront),
    bind(plain(Key::Char('[')), Command::SendToBack),
    nudge(Key::Left, -1, 0, Stride::Small),
    nudge(Key::Left, -1, 0, Stride::Big),
    nudge(Key::Right, 1, 0, Stride::Small),
    nudge(Key::Right, 1, 0, Stride::Big),
    nudge(Key::Up, 0, -1, Stride::Small),
    nudge(Key::Up, 0, -1, Stride::Big),
    nudge(Key::Down, 0, 1, Stride::Small),
    nudge(Key::Down, 0, 1, Stride::Big),
];

/// One line of the shortcuts window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// The keys, as they are written.
    pub keys: String,
    /// What they do.
    pub does: &'static str,
}

/// What the shortcuts window lists: keys and what they do.
#[must_use]
pub fn shortcuts(mac: bool) -> Vec<Shortcut> {
    let modifier = if mac { "⌘" } else { "Ctrl+" };
    let line = |keys: String, does| Shortcut { keys, does };
    let plain = |keys: &str, does| line(keys.to_owned(), does);
    let with = |key: &str, does| line(format!("{modifier}{key}"), does);
    vec![
        plain("V B A T P", "Move, box, arrow, text, pen"),
        plain("Double-click", "Fly into a box"),
        plain("Esc", "Deselect, then step out one level"),
        plain("Enter", "Zoom into the selection"),
        plain("F2", "Rename"),
        plain("Shift+T", "Tidy this level"),
        with("K", "Find"),
        line(format!("{modifier}Z / {modifier}Shift+Z"), "Undo / redo"),
        with("C / X / V", "Copy, cut, paste"),
        with("D", "Duplicate"),
        with("G", "Wrap in a box"),
        plain("[ / ]", "Send to back, bring to front"),
        with("S / O / N", "Save, open, new"),
        plain("Shift+drag", "Select several"),
        plain("Pull a line", "Steer it, once it is selected"),
        plain("Space+drag", "Pan from anywhere"),
        plain("Arrow keys", "Nudge, or pan"),
        plain("+  −  0", "Zoom in, out, fit all"),
    ]
}

/// One line of the right-click menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A line between groups.
    Separator,
    /// Something to do.
    Entry {
        /// What it says.
        text: &'static str,
        /// The shortcut shown beside it, or nothing.
        keys: String,
        /// What it does.
        command: Command,
    },
}

impl Editor {
    /// A key went down. False when it did nothing here, so that whatever else has the keyboard can use it. The
    /// window closes its own menus and pop-ups on Escape before it asks.
    pub fn key(&mut self, key: Key, mods: Mods) -> bool {
        if self.dialog {
            return false;
        }
        // The text field on the canvas has the keyboard: all but these are its own.
        if let Some(field) = self.text_field() {
            let multiline = field.multiline;
            return match key {
                Key::Escape => {
                    self.close_edit(Typed::Forget);
                    self.effect(Effect::FocusCanvas);
                    true
                }
                Key::Enter if !(multiline && mods.shift) => {
                    self.close_edit(Typed::Keep);
                    self.effect(Effect::FocusCanvas);
                    true
                }
                _ => false,
            };
        }
        let held = mods.ctrl || mods.meta;
        let typed = match key {
            Key::Char(c) => Key::Char(c.to_ascii_lowercase()),
            other => other,
        };
        let found = BINDINGS.iter().find(|Binding { chord, .. }| {
            chord.key == typed
                && (!chord.command || held)
                && chord.shift.is_none_or(|s| s == mods.shift)
                // Escape does the same with anything held.
                && (chord.command || !held || typed == Key::Escape)
        });
        let anywhere = |c: &Command| {
            matches!(
                c,
                Command::Find | Command::Save | Command::SaveAs | Command::Open | Command::New
            )
        };
        if self.in_field {
            return match found {
                Some(Binding { command: c, .. }) if anywhere(c) => {
                    self.run(c.clone());
                    true
                }
                Some(Binding {
                    command: Command::Escape,
                    ..
                }) => {
                    if self.icon_for.is_some() {
                        self.set_icon_for(None);
                    } else {
                        self.in_field = false;
                        self.effect(Effect::FocusCanvas);
                    }
                    true
                }
                _ => false,
            };
        }
        if typed == Key::Char(' ') {
            self.space = true;
            self.cursor = Cursor::Grab;
            return true;
        }
        let Some(Binding { command, .. }) = found else {
            return false;
        };
        let used = match command {
            Command::Enter | Command::Rename => self.single_selected().is_some(),
            Command::Copy | Command::Cut => !self.roots().is_empty(),
            _ => true,
        };
        if used {
            self.run(command.clone());
        }
        used
    }

    /// A key came up. Only Space matters.
    pub fn key_up(&mut self, key: Key) {
        if key == Key::Char(' ') {
            self.release_space();
        }
    }

    /// The one selected box.
    pub(crate) fn single_selected(&self) -> Option<BoxId> {
        match self.store.selected() {
            &[node] => Some(node),
            _ => None,
        }
    }

    /// Does it.
    pub fn run(&mut self, command: Command) {
        if command == Command::Escape && self.field.is_some() {
            self.close_edit(Typed::Forget);
            self.effect(Effect::FocusCanvas);
            return;
        }
        // A menu or button takes the keyboard from the text field, which keeps what was typed.
        self.close_edit(Typed::Keep);
        match command {
            Command::Undo => self.step(History::Undo),
            Command::Redo => self.step(History::Redo),
            Command::Copy => {
                self.copy();
            }
            Command::Cut => {
                if self.copy() {
                    self.remove();
                }
            }
            Command::Paste => self.effect(Effect::RequestPaste),
            Command::Duplicate => self.duplicate(),
            Command::Delete => self.remove(),
            Command::Group => self.group(),
            Command::Align(how) => self.align(how),
            Command::BringToFront => self.stack(Stack::Front),
            Command::SendToBack => self.stack(Stack::Back),
            Command::Nudge { dx, dy, stride } => self.nudge(f64::from(dx), f64::from(dy), stride),
            Command::Tidy => self.tidy(),
            Command::LevelAbove => self.level_above(),
            Command::Fit => self.fly_to(self.store.diagram().root()),
            Command::FlyTo(node) => self.fly_to(node),
            Command::FlyInto(node) => self.fly_into(node),
            Command::Enter => {
                if let Some(node) = self.single_selected() {
                    if (self.store.diagram()[node].kind).is_leaf() {
                        self.rename(node);
                    } else {
                        self.fly_into(node);
                    }
                }
            }
            Command::StepOut => self.step_out(),
            Command::Escape => self.escape(),
            Command::ZoomBy(z) => self.zoom(z),
            Command::SelectAll => {
                let kids = self.store.diagram().kids(self.here()).to_vec();
                self.select(&kids, None);
            }
            Command::SetColor(color) => self.paint_with(color),
            Command::SetKind(kind) => {
                self.set_selected("kind", BoxPatch::new().kind(kind));
            }
            Command::SetShape(shape) => {
                if let Some(node) = self.single_selected() {
                    self.set_box(node, BoxPatch::new().shape(shape), None);
                }
            }
            Command::SetName(name) => self.set_selected("name", BoxPatch::new().name(name)),
            Command::SetDescription(words) => {
                self.set_selected("desc", BoxPatch::new().description(words));
            }
            Command::SetCode(code) => self.set_selected("code", BoxPatch::new().code(code)),
            Command::SetLabel(label) => {
                self.set_arrow(Some("l"), EdgePatch::new().label(Some(label)));
            }
            Command::SetDiagramName(name) => {
                let root = self.store.diagram().root();
                self.set_box(root, BoxPatch::new().name(name), Some("dname"));
            }
            Command::SetDashed(on) => {
                self.set_arrow(None, EdgePatch::new().dash(on.then_some(1.0)));
            }
            Command::SetTail(end) => self.set_ends(Some(end), None),
            Command::SetHead(end) => self.set_ends(None, Some(end)),
            Command::SwapDirection => self.swap_direction(),
            Command::AutomaticPath => self.set_arrow(None, EdgePatch::new().via(None)),
            Command::AddPoint { index, at } => self.add_point(index, at),
            Command::RemovePoint(i) => {
                if let Some(edge) = self.store.selected_edge() {
                    self.remove_point(edge, i);
                }
            }
            Command::Rename => {
                if let Some(node) = self.single_selected() {
                    self.rename(node);
                }
            }
            Command::PickIcon => {
                if let Some(node) = self.single_selected() {
                    self.set_icon_for(Some(node));
                }
            }
            Command::RemoveIcon => self.remove_icon(),
            Command::Tool(tool) => self.set_tool(tool),
            Command::Find => {
                self.stop();
                self.effect(Effect::OpenPanel(Panel::Find));
            }
            Command::Tour => self.start_tour(),
            Command::ShowSuggestion => self.show_suggestion(),
            Command::HideSuggestion => self.hide_suggestion(),
            Command::NextChange => self.next_change(),
            Command::Accept => self.accept(),
            Command::Reject => self.reject(),
            Command::Save => self.effect(Effect::Save { as_new: false }),
            Command::SaveAs => self.effect(Effect::Save { as_new: true }),
            Command::Open => self.effect(Effect::Open),
            Command::New => self.effect(Effect::New),
            Command::Export(kind) => self.effect(Effect::Export(kind)),
        }
    }

    /// Whether a command would do something now, for showing it greyed out.
    pub fn enabled(&self, command: &Command) -> bool {
        let diagram = self.store.diagram();
        let edit = !self.store.read_only();
        let boxes = !self.store.selected().is_empty();
        let edge = self.store.selected_edge();
        let single = self.single_selected();
        match command {
            Command::Undo => edit && self.store.can_undo(),
            Command::Redo => edit && self.store.can_redo(),
            Command::Copy => boxes,
            Command::Cut | Command::BringToFront | Command::SendToBack => edit && boxes,
            Command::Duplicate | Command::Group => edit && boxes && edge.is_none(),
            Command::Delete | Command::SetColor(_) => edit && (boxes || edge.is_some()),
            Command::Align(_) => edit && self.roots().len() > 1,
            Command::Paste | Command::Tidy | Command::LevelAbove | Command::SetDiagramName(_) => {
                edit
            }
            Command::FlyTo(node) | Command::FlyInto(node) => diagram.contains(*node),
            Command::Enter => single.is_some(),
            Command::StepOut => self.here() != diagram.root(),
            Command::SetKind(_)
            | Command::SetShape(_)
            | Command::SetName(_)
            | Command::SetDescription(_)
            | Command::SetCode(_) => edit && single.is_some(),
            Command::SetLabel(_)
            | Command::SetDashed(_)
            | Command::SetTail(_)
            | Command::SetHead(_)
            | Command::SwapDirection
            | Command::AddPoint { .. } => edit && edge.is_some(),
            Command::AutomaticPath | Command::RemovePoint(_) => {
                edit && edge.is_some_and(|edge| diagram[edge].via.is_some())
            }
            Command::Rename => edit && single.is_some_and(|node| !diagram[node].kind.is_ink()),
            Command::PickIcon => edit && single.is_some_and(|node| !diagram[node].kind.is_leaf()),
            Command::RemoveIcon => edit && self.icon_for.is_some(),
            Command::ShowSuggestion => self.waiting_suggestion() && !self.store.suggesting(),
            Command::HideSuggestion => self.store.suggesting(),
            Command::NextChange | Command::Accept | Command::Reject => self.waiting_suggestion(),
            Command::Nudge { .. }
            | Command::Fit
            | Command::Escape
            | Command::ZoomBy(_)
            | Command::SelectAll
            | Command::Tool(_)
            | Command::Find
            | Command::Tour
            | Command::Save
            | Command::SaveAs
            | Command::Open
            | Command::New
            | Command::Export(_) => true,
        }
    }

    fn fly_into(&mut self, node: BoxId) {
        self.stop();
        self.select(&[], None);
        self.fly_to(node);
    }

    fn step_out(&mut self) {
        let up = self.store.diagram().up(self.here());
        self.stop();
        if let Some(parent) = up {
            self.fly_to(parent);
        }
    }

    fn escape(&mut self) {
        if self.icon_for.is_some() {
            self.set_icon_for(None);
        } else if self.tool != Tool::Move {
            self.set_tool(Tool::Move);
        } else if !self.store.selected().is_empty() || self.store.selected_edge().is_some() {
            self.select(&[], None);
        } else {
            self.step_out();
        }
    }

    fn nudge(&mut self, dx: f64, dy: f64, stride: Stride) {
        let step = match stride {
            Stride::Small => 1.0,
            Stride::Big => 20.0,
        };
        if self.store.selected().is_empty() {
            self.stop();
            self.view.pan(self.store.diagram(), -dx * 70.0, -dy * 70.0);
            self.redraw();
            return;
        }
        let roots = self.roots();
        let diagram = self.store.diagram();
        let mut ops: Vec<Op> = self
            .view
            .carried(diagram, &roots)
            .into_iter()
            .map(|c| {
                let via = infinigram_scene::shifted(&c.via, dx * step, dy * step, c.scale);
                Op::set_edge(
                    Arc::clone(&diagram[c.edge].id),
                    EdgePatch::new().via(Some(via.into())),
                )
            })
            .collect();
        for &node in &roots {
            let Some(parent) = diagram.up(node) else {
                continue;
            };
            let scale = self.view.space(diagram, parent).scale;
            let patch = BoxPatch::new()
                .x(diagram[node].x + dx * step / scale)
                .y(diagram[node].y + dy * step / scale);
            ops.push(Op::set(Arc::clone(&diagram[node].id), patch));
        }
        let ids: Vec<&str> = self
            .store
            .selected()
            .iter()
            .map(|&node| &*diagram[node].id)
            .collect();
        let tag = format!("nudge{}", ids.join(","));
        self.change(ops, Some(&tag));
    }

    /// The entries of the right-click menu for what is selected. `dot` is the arrow dot under the pointer.
    pub(crate) fn menu_items(&self, dot: Option<Dot>) -> Vec<Item> {
        let diagram = self.store.diagram();
        let selected = self.store.selected();
        let edge = self.store.selected_edge();
        let node = self.single_selected();
        let modifier = if self.mac { "⌘" } else { "Ctrl+" };
        let entry = |text, keys: &str, command| Item::Entry {
            text,
            keys: keys.to_owned(),
            command,
        };
        let cmd = |text, key: &str, command| Item::Entry {
            text,
            keys: format!("{modifier}{key}"),
            command,
        };
        let mut items = Vec::new();
        if let Some(node) = node.filter(|&node| !diagram[node].kind.is_leaf()) {
            items.push(entry("Zoom in", "Enter", Command::FlyInto(node)));
        }
        if node.is_some_and(|node| !diagram[node].kind.is_ink()) {
            items.push(entry("Rename", "F2", Command::Rename));
        }
        if !selected.is_empty() {
            let boundary = node.is_some_and(|node| {
                diagram[node].kind.is_frame() && !diagram.kids(node).is_empty()
            });
            let wrap = if boundary {
                "Remove this boundary"
            } else {
                "Wrap in a box"
            };
            items.extend([
                cmd("Copy", "C", Command::Copy),
                cmd("Duplicate", "D", Command::Duplicate),
                Item::Separator,
                cmd(wrap, "G", Command::Group),
                entry("Bring to front", "]", Command::BringToFront),
                entry("Send to back", "[", Command::SendToBack),
            ]);
        }
        if edge.is_none()
            && (selected.len() != 1 || node.is_some_and(|node| !diagram.kids(node).is_empty()))
        {
            let text = if selected.len() > 1 {
                "Tidy these"
            } else {
                "Tidy this level"
            };
            items.push(entry(text, "Shift+T", Command::Tidy));
        }
        if selected.is_empty() && edge.is_none() {
            items.extend([
                cmd("Select everything here", "A", Command::SelectAll),
                entry("Fit everything", "0", Command::Fit),
                entry("Add a level above", "", Command::LevelAbove),
            ]);
        }
        if let Some(edge) = edge {
            if let Some(dot) = dot {
                items.push(if dot.solid {
                    entry("Remove this point", "", Command::RemovePoint(dot.i))
                } else {
                    let at = self.view.to_units(diagram, edge, dot.at);
                    entry(
                        "Add a point here",
                        "",
                        Command::AddPoint { index: dot.i, at },
                    )
                });
            }
            if diagram[edge].via.is_some() {
                items.push(entry("Automatic path", "", Command::AutomaticPath));
            }
            items.push(entry("Swap direction", "", Command::SwapDirection));
        }
        if !selected.is_empty() || edge.is_some() {
            items.extend([Item::Separator, entry("Delete", "Del", Command::Delete)]);
        }
        items
    }
}
