//! The bar at the top, with the breadcrumbs and the notice about updates, and the footer with the tools.

use egui::accesskit::Role;
use egui::{
    CornerRadius, Id, Pos2, Rect, Stroke, StrokeKind, Ui as Egui, Vec2, WidgetInfo, pos2, vec2,
};
use infinigram_editor::{Command, Editor, Tool, ZOOM_BUTTON};

use super::kit::{self, BODY, Button, Face, Look, Reach, SMALL, Scrolls, Shade, Type};
use super::{Ask, Facts, Notice, Popup, Side, Ui, menus};

/// The widths of the parts of the notice about updates.
struct NoticeWidths {
    text: f32,
    go: f32,
    close: f32,
}

/// The height of the bar's buttons, and where it starts.
const HEIGHT: f32 = 40.0;
const EDGE: f32 = 12.0;
const GAP: f32 = 8.0;

pub(crate) fn header(ui: &mut Ui, layer: &Egui, editor: &mut Editor, facts: &Facts) {
    let screen = layer.ctx().content_rect();
    let narrow = screen.width() <= 760.0;
    let tiny = screen.width() <= 600.0;
    let pad = if narrow { 9.0 } else { 13.0 };
    let width = |ui: &Ui, text| ui.kit.button_width(layer, text, BODY, pad);

    let menu_w = width(ui, "Menu");
    let shapes_w = width(ui, "Shapes");
    let outline_w = if tiny { 0.0 } else { width(ui, "Outline") };
    let tidy_w = if tiny { 0.0 } else { width(ui, "Tidy") };
    let find_w = width(ui, "Find");
    let notice = facts
        .update
        .notice
        .clone()
        .filter(|n| n.key != ui.dismissed);
    let update_w = notice.as_ref().map(|Notice { text, button, .. }| {
        let text_w = if narrow {
            0.0
        } else {
            11.0 + kit::width(layer, text, SMALL)
        };
        let go = kit::width(layer, button, SMALL) + 18.0;
        let close = kit::width(layer, "×", SMALL) + 18.0;
        NoticeWidths {
            text: text_w,
            go,
            close,
        }
    });

    let mut x = EDGE;
    let at = |x: &mut f32, w: f32| {
        let r = Rect::from_min_size(pos2(*x, EDGE), vec2(w, HEIGHT));
        *x += w + GAP;
        r
    };
    let plain = |ui: &mut Ui, r: Rect, name: &str, text: &str, expanded, tip: &str| {
        ui.kit.covered.push(r);
        let mut b = Button::new(text);
        b.expanded = expanded;
        b.tip = (!tip.is_empty()).then_some(tip);
        ui.kit.button(layer, r, kit::id(name), b).clicked()
    };

    let open = matches!(ui.popup, Some(Popup::Menu));
    if plain(ui, at(&mut x, menu_w), "menu", "Menu", Some(open), "") {
        ui.popup = (!open).then_some(Popup::Menu);
        ui.kit.list = None;
        ui.menu_opened();
    }
    let shapes = ui.side == Some(Side::Shapes);
    if plain(
        ui,
        at(&mut x, shapes_w),
        "shapes",
        "Shapes",
        Some(shapes),
        "",
    ) {
        ui.show_side((!shapes).then_some(Side::Shapes));
    }
    if !tiny {
        let on = ui.side == Some(Side::Outline);
        if plain(
            ui,
            at(&mut x, outline_w),
            "outline",
            "Outline",
            Some(on),
            "",
        ) {
            ui.show_side((!on).then_some(Side::Outline));
        }
    }

    // What the right end needs, so that the breadcrumbs know how much there is for them.
    let mut right = find_w;
    if !tiny {
        right += tidy_w + GAP;
    }
    if let Some(w) = &update_w {
        right += w.text + w.go + w.close + 2.0 + GAP;
    }
    let room = screen.right() - EDGE - right - GAP - x;
    crumbs(ui, layer, editor, x, room.max(0.0), pad);

    let mut x = screen.right() - EDGE - right;
    if let (Some(notice), Some(widths)) = (notice, update_w) {
        let Notice { text, button, key } = notice;
        let NoticeWidths {
            text: text_w,
            go: go_w,
            close: close_w,
        } = widths;
        let r = at(&mut x, text_w + go_w + close_w + 2.0);
        ui.kit.panel(layer, r, 6, "update", Shade::Flat);
        let palette = ui.kit.palette;
        kit::describe(layer, r, "update-status", Role::Status, &text);
        if !narrow {
            let top = r.center().y - SMALL.line / 2.0;
            kit::text(
                layer,
                pos2(r.left() + 12.0, top),
                &text,
                SMALL,
                palette.dim,
                f32::INFINITY,
            );
        }
        let go = Rect::from_min_size(
            pos2(r.left() + 1.0 + text_w, r.top() + 1.0),
            vec2(go_w, 38.0),
        );
        let mut b = Button::new(&button).look(Look::Bare);
        b.font = Some(SMALL);
        let pressed = ui.kit.button(layer, go, kit::id("update-go"), b);
        // Underlined, 3 pixels under the words.
        let w = kit::width(layer, &button, SMALL);
        let y = go.center().y + 9.5;
        layer.painter().line_segment(
            [
                pos2(go.center().x - w / 2.0, y),
                pos2(go.center().x + w / 2.0, y),
            ],
            Stroke::new(1.0, palette.ink),
        );
        if pressed.clicked() {
            ui.kit.asks.push(Ask::UpdateAction);
        }
        let close = Rect::from_min_size(pos2(go.right(), go.top()), vec2(close_w, 38.0));
        let mut b = Button::new("×").look(Look::Bare).name("Dismiss");
        b.font = Some(SMALL);
        b.color = Some(palette.dim);
        if ui
            .kit
            .button(layer, close, kit::id("update-close"), b)
            .clicked()
        {
            ui.dismissed = key;
            ui.kit.asks.push(Ask::DismissUpdate);
        }
    }
    if !tiny {
        let tip = "Lay out this level automatically (Shift+T)";
        if plain(ui, at(&mut x, tidy_w), "tidy", "Tidy", None, tip) {
            editor.run(Command::Tidy);
        }
    }
    if plain(ui, at(&mut x, find_w), "find", "Find", None, "") {
        editor.stop();
        ui.toggle_find();
        ui.kit.list = None;
    }
}

/// The way down to where the view is. When there is too little room, its end shows, and it scrolls.
fn crumbs(ui: &mut Ui, layer: &Egui, editor: &mut Editor, x: f32, room: f32, pad: f32) {
    // In a narrow window the padding of these buttons is 9 rather than 10.
    let pad = if pad < 13.0 { pad } else { 10.0 };
    let crumbs = editor.breadcrumbs();
    let last = crumbs.len().saturating_sub(1);
    let font = |i| if i == last { Type::bold(16.0) } else { BODY };
    let widths: Vec<f32> = crumbs
        .iter()
        .enumerate()
        .map(|(i, c)| kit::width(layer, &c.label, font(i)) + pad * 2.0 + f32::from(i > 0))
        .collect();
    let content: f32 = widths.iter().sum();
    let w = (content + 2.0).min(room);
    if w < 2.0 {
        return;
    }
    let outer = Rect::from_min_size(pos2(x, EDGE), vec2(w, HEIGHT));
    let palette = ui.kit.palette;
    ui.kit.panel(layer, outer, 6, "crumbs", Shade::Flat);
    kit::describe(
        layer,
        outer,
        "crumbs-nav",
        Role::Navigation,
        "Where you are",
    );
    let inner = outer.shrink(1.0);
    let over = (content - inner.width()).max(0.0);
    // Back to the end whenever the way changes.
    let way: String = crumbs.iter().map(|c| c.label.as_str()).collect();
    let state = Id::unique("ig-crumbs");
    let (before, mut back): (String, f32) = layer
        .ctx()
        .data_mut(|d| d.get_temp(state).unwrap_or_default());
    if before != way {
        back = 0.0;
    }
    let turn = ui.kit.wheel(layer.ctx(), outer, Scrolls::Panel);
    back = (back + turn.x + turn.y).clamp(0.0, over);

    let mut clip = kit::child(layer, inner, kit::id("crumbs-view"));
    clip.set_clip_rect(inner);
    let mut left = inner.left() - over + back;
    for (i, c) in crumbs.iter().enumerate() {
        let r = Rect::from_min_size(pos2(left, inner.top()), vec2(widths[i], inner.height()));
        left = r.right();
        let key = Id::unique(("ig-crumb", i));
        let reach = match c.to {
            Some(_) => Reach::Press,
            None => Reach::Off,
        };
        let response = ui.kit.control(&clip, r, key, reach);
        let hover = response.hovered() && c.to.is_some();
        let mut ink = if i == last { palette.ink } else { palette.dim };
        if c.to.is_none() {
            ink = ink.gamma_multiply(0.4);
        }
        if i > 0 {
            let line = if hover { palette.ink } else { palette.line };
            clip.painter().rect_filled(
                Rect::from_min_size(r.min, vec2(1.0, r.height())),
                CornerRadius::ZERO,
                line,
            );
        }
        let text_left = r.left() + f32::from(i > 0) + pad;
        let top = r.center().y - BODY.line / 2.0;
        kit::text(
            &clip,
            pos2(text_left, top),
            &c.label,
            font(i),
            ink,
            f32::INFINITY,
        );
        if ui.kit.ringed(&response) {
            clip.painter().rect_stroke(
                r.shrink(1.5),
                CornerRadius::same(4),
                Stroke::new(3.0, palette.hot),
                StrokeKind::Inside,
            );
            // Bring it into view.
            back = (back + (inner.left() - r.left()).max(0.0)
                - (r.right() - inner.right()).max(0.0))
            .clamp(0.0, over);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, c.to.is_some(), &c.label));
        if response.clicked()
            && let Some(to) = c.to
        {
            editor.run(Command::FlyTo(to));
        }
    }
    layer.ctx().data_mut(|d| d.insert_temp(state, (way, back)));
}

/// A group in the footer: a box with 4 pixels of padding and 2 between its buttons.
struct Set {
    widths: Vec<f32>,
}

impl Set {
    fn width(&self) -> f32 {
        self.widths.iter().sum::<f32>() + 2.0 * (self.widths.len() as f32 - 1.0) + 10.0
    }

    /// The room of each button in a set whose top left is `at`.
    fn rects(&self, at: Pos2) -> Vec<Rect> {
        let mut x = at.x + 5.0;
        self.widths
            .iter()
            .map(|&w| {
                let r = Rect::from_min_size(pos2(x, at.y + 5.0), vec2(w, HEIGHT));
                x += w + 2.0;
                r
            })
            .collect()
    }
}

const SET_HEIGHT: f32 = 50.0;

pub(crate) fn footer(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let screen = layer.ctx().content_rect();
    let pad = if screen.width() <= 760.0 { 9.0 } else { 11.0 };
    let labels = screen.width() > 1180.0;
    let text = |t: &str| kit::width(layer, t, BODY);
    let tools = Set {
        widths: Tool::ALL
            .iter()
            .map(|t| {
                let label = if labels { 7.0 + text(t.name()) } else { 0.0 };
                2.0 + pad * 2.0 + 18.0 + label
            })
            .collect(),
    };
    let history = Set {
        widths: ["Undo", "Redo"].map(|t| text(t) + pad * 2.0 + 2.0).to_vec(),
    };
    let label = editor.zoom_label();
    let bold = Type::bold(16.0);
    let zoom = Set {
        widths: vec![
            text("−") + pad * 2.0 + 2.0,
            kit::width(layer, &label, bold).max(84.0),
            text("+") + pad * 2.0 + 2.0,
            text("Fit") + pad * 2.0 + 2.0,
        ],
    };

    // Groups that do not fit go to a line below.
    let room = screen.width() - EDGE * 2.0;
    let widths = [tools.width(), history.width(), zoom.width()];
    let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0.0;
    for (i, &w) in widths.iter().enumerate() {
        let gap = if used > 0.0 { GAP } else { 0.0 };
        if used > 0.0 && used + gap + w > room {
            lines.push(Vec::new());
            used = 0.0;
        }
        used += if used > 0.0 { GAP + w } else { w };
        if let Some(line) = lines.last_mut() {
            line.push(i);
        }
    }
    let mut at = [pos2(0.0, 0.0); 3];
    let mut y = screen.bottom() - EDGE - SET_HEIGHT;
    for line in lines.iter().rev() {
        let filled: f32 = line.iter().map(|&i| widths[i]).sum::<f32>();
        // Spread out, or with the last group pushed to the right.
        let gaps = line.len().saturating_sub(1) as f32;
        let spread = if labels || gaps == 0.0 {
            GAP
        } else {
            (room - filled) / gaps
        };
        let mut x = EDGE;
        for &i in line {
            if labels && i == 2 {
                x = screen.right() - EDGE - widths[2];
            }
            at[i] = pos2(x, y);
            x += widths[i] + spread;
        }
        y -= SET_HEIGHT + GAP;
    }
    let size = |i: usize| Rect::from_min_size(at[i], vec2(widths[i], SET_HEIGHT));

    let palette = ui.kit.palette;
    ui.kit.panel(layer, size(0), 8, "tools", Shade::Flat);
    kit::describe(layer, size(0), "tools-group", Role::Group, "Tools");
    for (tool, r) in Tool::ALL.into_iter().zip(tools.rects(at[0])) {
        let tip = format!("{} ({})", tool.name(), tool.key().to_ascii_uppercase());
        let mut button = Button::new(if labels { tool.name() } else { "" }).look(Look::Set);
        button.icon = Some(tool.icon());
        button.pressed = Some(editor.tool() == tool);
        button.name = Some(tool.name());
        button.tip = Some(&tip);
        if ui
            .kit
            .button(layer, r, kit::id(tool.name()), button)
            .clicked()
        {
            editor.run(Command::Tool(tool));
        }
    }

    ui.kit.panel(layer, size(1), 8, "history", Shade::Flat);
    for ((name, command), r) in [("Undo", Command::Undo), ("Redo", Command::Redo)]
        .into_iter()
        .zip(history.rects(at[1]))
    {
        let button = Button::new(name)
            .look(Look::Set)
            .disabled(!editor.enabled(&command));
        if ui.kit.button(layer, r, kit::id(name), button).clicked() {
            editor.run(command);
        }
    }

    ui.kit.panel(layer, size(2), 8, "zoom", Shade::Flat);
    let rects = zoom.rects(at[2]);
    for (i, name, label, command) in [
        (0, "Zoom out", "−", Command::ZoomBy(1.0 / ZOOM_BUTTON)),
        (2, "Zoom in", "+", Command::ZoomBy(ZOOM_BUTTON)),
        (3, "Fit", "Fit", Command::Fit),
    ] {
        let button = Button::new(label).look(Look::Set).name(name);
        if ui
            .kit
            .button(layer, rects[i], kit::id(name), button)
            .clicked()
        {
            editor.run(command);
        }
    }
    kit::tabular(layer, rects[1].center(), &label, bold, palette.ink);
    kit::describe(layer, rects[1], "zoom-label", Role::Label, &label);

    // The hint sits in the room left between Undo and the zoom buttons.
    if labels {
        let hint = editor.hint();
        if hint.is_empty() {
            return;
        }
        let small = Type::new(Face::Sans, 14.0, 18.2);
        let left = at[1].x + widths[1] + GAP;
        let right = at[2].x - GAP;
        let most = (right - left - 20.0).max(40.0);
        let galley = kit::galley(layer, &hint, small, palette.dim, most);
        let size = galley.size() + Vec2::new(20.0, 12.0);
        let x = left + (right - left - size.x) / 2.0;
        let y = screen.bottom() - EDGE - 6.0 - size.y;
        let r = Rect::from_min_size(pos2(x, y), size);
        layer
            .painter()
            .rect_filled(r, CornerRadius::same(6), palette.panel);
        layer
            .painter()
            .galley(r.min + vec2(10.0, 6.0), galley, palette.dim);
        kit::describe(layer, r, "hint", Role::Status, &hint);
    }
}

impl Ui {
    fn menu_opened(&mut self) {
        menus::opened(self);
    }
}
