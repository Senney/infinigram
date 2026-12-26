//! The look of today's app: its colours, fonts and controls, drawn by hand so that nothing of `egui`'s own shows.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, AreaState, Color32, Context, CornerRadius, EventFilter, FontData, FontDefinitions,
    FontFamily, FontId, Galley, Id, LayerId, Order, Painter, PointerButton, Pos2, Rect, Response,
    Sense, Shadow, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use super::Ask;
use super::icons::Icons;

/// The colours of `style.css`.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub ink: Color32,
    pub dim: Color32,
    pub panel: Color32,
    pub line: Color32,
    pub hot: Color32,
    pub inward: Color32,
    /// The ground of boxes, which the default colour shows as.
    pub white: Color32,
    pub onhot: Color32,
    pub placeholder: Color32,
    /// What Chromium paints behind selected text.
    pub selection: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Pal {
    pub fn new(dark: bool) -> Pal {
        let pick = |light: u32, night: u32| hex(if dark { night } else { light });
        Pal {
            dark,
            bg: pick(0xe7e4df, 0x171513),
            ink: pick(0x171513, 0xf1eeea),
            dim: pick(0x5f5a54, 0xaaa39b),
            panel: pick(0xffffff, 0x26231f),
            line: pick(0xc9c4bc, 0x443f39),
            hot: pick(0xc8371e, 0xff7a5e),
            inward: pick(0x1a5fc4, 0x6db3ff),
            white: pick(0xffffff, 0x26231f),
            onhot: pick(0xffffff, 0x1c0f0b),
            placeholder: pick(0x757575, 0x8f8f8f),
            selection: pick(0x3367d1, 0x3367d1),
        }
    }
}

/// One of the five bundled fonts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Face {
    Sans,
    Medium,
    Bold,
    Mono,
}

impl Face {
    fn name(self) -> &'static str {
        match self {
            Face::Sans => "s4",
            Face::Medium => "s5",
            Face::Bold => "s7",
            Face::Mono => "m4",
        }
    }

    pub fn family(self) -> FontFamily {
        FontFamily::Name(self.name().into())
    }
}

/// A font, its size and the height of its lines, as CSS has them.
#[derive(Clone, Copy)]
pub(crate) struct Type {
    pub face: Face,
    pub size: f32,
    pub line: f32,
}

impl Type {
    pub const fn new(face: Face, size: f32, line: f32) -> Type {
        Type { face, size, line }
    }

    /// The same font at the same line spacing of 1.45.
    pub fn sans(size: f32) -> Type {
        Type::new(Face::Sans, size, size * 1.45)
    }

    pub fn bold(size: f32) -> Type {
        Type::new(Face::Bold, size, size * 1.45)
    }

    pub fn id(self) -> FontId {
        FontId::new(self.size, self.face.family())
    }
}

/// The font files that come with the app, by name.
const FONTS: [(&str, &[u8]); 5] = [
    (
        "s4",
        include_bytes!("../../../../assets/fonts/schibsted-grotesk-latin-400-normal.ttf"),
    ),
    (
        "s5",
        include_bytes!("../../../../assets/fonts/schibsted-grotesk-latin-500-normal.ttf"),
    ),
    (
        "s7",
        include_bytes!("../../../../assets/fonts/schibsted-grotesk-latin-700-normal.ttf"),
    ),
    (
        "m4",
        include_bytes!("../../../../assets/fonts/jetbrains-mono-latin-400-normal.ttf"),
    ),
    (
        "m6",
        include_bytes!("../../../../assets/fonts/jetbrains-mono-latin-600-normal.ttf"),
    ),
];

/// A font the shell added.
pub(crate) struct Added {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
}

/// The bundled fonts, then those of `egui` for other alphabets and emoji, then any that were added.
pub(crate) fn fonts(added: &[Added]) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in FONTS {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    for font in added {
        let mut data = FontData::from_owned(font.bytes.as_ref().clone());
        data.index = font.index;
        defs.font_data.insert(font.name.clone(), Arc::new(data));
    }
    let chain = |first: &[&str]| -> Vec<String> {
        first
            .iter()
            .map(|s| (*s).to_owned())
            .chain(fallbacks.iter().cloned())
            .chain(added.iter().map(|f| f.name.clone()))
            .collect()
    };
    for (family, first) in [
        (Face::Sans.family(), ["s4", "m4"]),
        (Face::Medium.family(), ["s5", "m4"]),
        (Face::Bold.family(), ["s7", "m6"]),
        (Face::Mono.family(), ["m4", "s4"]),
        (FontFamily::Proportional, ["s4", "m4"]),
        (FontFamily::Monospace, ["m4", "s4"]),
    ] {
        defs.families.insert(family, chain(&first));
    }
    defs
}

/// Takes every trace of `egui`'s own look off the parts of it that are used.
pub(crate) fn style(ctx: &Context, pal: Pal) {
    ctx.all_styles_mut(|s| {
        s.animation_time = 0.0;
        s.interaction.interact_radius = 0.0;
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = Vec2::ZERO;
        s.spacing.window_margin = egui::Margin::ZERO;
        s.spacing.icon_width = 0.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.floating_width = 6.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.bar_inner_margin = 2.0;
        let v = &mut s.visuals;
        v.dark_mode = pal.dark;
        v.override_text_color = Some(pal.ink);
        v.weak_text_color = Some(pal.placeholder);
        v.selection.bg_fill = pal.selection;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.text_cursor.stroke = Stroke::new(1.5, pal.ink);
        v.text_cursor.on_duration = 0.5;
        v.text_cursor.off_duration = 0.5;
        v.extreme_bg_color = pal.bg;
        v.panel_fill = pal.panel;
        v.window_fill = pal.panel;
        v.text_options.font_hinting = false;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.bg_fill = pal.dim;
            w.weak_bg_fill = pal.line;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0, pal.dim);
            w.expansion = 0.0;
        }
    });
}

/// A `Ui` on a layer of its own that covers the window and takes no room, so that only its controls are in the way.
pub(crate) fn layer(ctx: &Context, order: Order, name: &str) -> Ui {
    let id = Id::unique(("ig-layer", name));
    let layer = LayerId::new(order, id);
    ctx.memory_mut(|m| {
        m.areas_mut().set_state(
            layer,
            AreaState {
                pivot_pos: Some(Pos2::ZERO),
                pivot: Align2::LEFT_TOP,
                size: Some(Vec2::ZERO),
                interactable: true,
                last_became_visible_at: None,
            },
        );
    });
    let screen = ctx.content_rect();
    let mut ui = Ui::new(
        ctx.clone(),
        id,
        UiBuilder::new().layer_id(layer).max_rect(screen),
    );
    ui.set_clip_rect(screen);
    ui
}

/// What the controls share during a frame.
pub(crate) struct Kit {
    pub pal: Pal,
    /// Today, in milliseconds.
    pub now: f64,
    /// The keyboard was used last, so focus is shown, as browsers do.
    pub keyboard: bool,
    /// Where panels are, so that the pointer there is not for the canvas.
    pub covered: Vec<Rect>,
    /// The text fields of panels on screen.
    pub fields: Vec<Id>,
    /// Controls on screen that Enter and Space press, and whether they also use the arrow keys.
    pub controls: Vec<(Id, bool)>,
    /// Ids to give the keyboard to once they are on screen.
    pub focus_next: Option<Id>,
    /// A dialog is open: only it scrolls.
    pub modal: bool,
    /// How many times fonts were added.
    pub font_changes: u32,
    /// The wheel was used by a panel this frame.
    wheel_taken: bool,
    /// The open drop-down list: which select, and the marked row.
    pub list: Option<(Id, usize)>,
    tip: Option<Tip>,
    tip_seen: bool,
    pub icons: Icons,
    pub asks: Vec<Ask>,
}

struct Tip {
    id: Id,
    since: f64,
    text: String,
    at: Pos2,
}

/// How long the pointer rests before a title shows.
const TIP_AFTER: f64 = 600.0;

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Look {
    /// White with a border.
    #[default]
    Plain,
    /// In a group of the toolbar: the border shows under the pointer only.
    Set,
    /// The main action, in the accent colour.
    Go,
    /// A line of a menu.
    Menu,
    /// No border and no ground, such as a breadcrumb.
    Bare,
}

/// A button to draw.
#[derive(Default)]
pub(crate) struct Button<'a> {
    pub text: &'a str,
    pub look: Look,
    pub pressed: Option<bool>,
    pub expanded: Option<bool>,
    pub disabled: bool,
    pub radius: Option<u8>,
    /// The name for screen readers, when the text is not it.
    pub name: Option<&'a str>,
    /// Shown when the pointer rests on it.
    pub tip: Option<&'a str>,
    /// Text at the left, with this padding.
    pub left: Option<f32>,
    /// A built-in icon before the text, or alone when the text is empty.
    pub icon: Option<&'a str>,
    pub color: Option<Color32>,
    pub font: Option<Type>,
    pub role: Option<Role>,
}

impl<'a> Button<'a> {
    pub fn new(text: &'a str) -> Button<'a> {
        Button {
            text,
            ..Button::default()
        }
    }

    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }
    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The font of buttons and of most words.
pub(crate) const BODY: Type = Type::new(Face::Sans, 16.0, 23.2);
/// The small dim words over fields.
pub(crate) const SMALL: Type = Type::new(Face::Sans, 14.0, 20.3);

impl Kit {
    /// Changes when letters may come out another size, so that nothing measured before is kept.
    pub fn letters(&self, ctx: &Context) -> u64 {
        u64::from(ctx.pixels_per_point().to_bits()) << 32 | u64::from(self.font_changes)
    }

    pub fn new(icons: Icons) -> Kit {
        Kit {
            pal: Pal::new(false),
            now: 0.0,
            keyboard: true,
            covered: Vec::new(),
            fields: Vec::new(),
            controls: Vec::new(),
            focus_next: None,
            modal: false,
            font_changes: 0,
            wheel_taken: false,
            list: None,
            tip: None,
            tip_seen: false,
            icons,
            asks: Vec::new(),
        }
    }

    pub fn begin(&mut self, now: f64) {
        self.now = now;
        self.covered.clear();
        self.fields.clear();
        self.controls.clear();
        self.wheel_taken = false;
        self.tip_seen = false;
    }

    /// Draws the title the pointer is resting on.
    pub fn end(&mut self, ctx: &Context) {
        if !self.tip_seen {
            self.tip = None;
        }
        let Some(tip) = &self.tip else { return };
        if self.now - tip.since < TIP_AFTER {
            return;
        }
        let ui = layer(ctx, Order::Debug, "tip");
        let ty = Type::new(Face::Sans, 12.0, 16.0);
        let galley = galley(&ui, &tip.text, ty, self.pal.ink, 320.0);
        let size = galley.size() + vec2(16.0, 8.0);
        let screen = ctx.content_rect();
        let x = tip.at.x.min(screen.right() - size.x - 4.0).max(4.0);
        let mut y = tip.at.y + 20.0;
        if y + size.y > screen.bottom() - 4.0 {
            y = tip.at.y - size.y - 8.0;
        }
        let r = Rect::from_min_size(pos2(x.round(), y.round()), size);
        let shadow = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_black_alpha(40),
        };
        ui.painter().add(shadow.as_shape(r, CornerRadius::same(4)));
        boxed(ui.painter(), r, 4, self.pal.panel, self.pal.line, 1.0);
        ui.painter()
            .galley(r.min + vec2(8.0, 4.0), galley, self.pal.ink);
    }

    /// When a title is due.
    pub fn next_wake(&self) -> Option<f64> {
        let due = self.tip.as_ref()?.since + TIP_AFTER;
        (due > self.now).then_some(due)
    }

    /// Remembers that the pointer rests on something with a title.
    pub fn title(&mut self, r: &Response, text: &str) {
        if !r.hovered() || text.is_empty() || r.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.tip_seen = true;
        if self
            .tip
            .as_ref()
            .is_none_or(|t| t.id != r.id || t.text != text)
        {
            self.tip = Some(Tip {
                id: r.id,
                since: self.now,
                text: text.to_owned(),
                at: r.hover_pos().unwrap_or(r.rect.left_bottom()),
            });
        }
    }

    /// Whether to show that this has the keyboard.
    pub fn ringed(&self, r: &Response) -> bool {
        self.keyboard && r.has_focus()
    }

    /// Takes the turn of the wheel over `view`, unless something above has had it.
    pub fn wheel(&mut self, ctx: &Context, view: Rect, in_dialog: bool) -> Vec2 {
        if self.wheel_taken || (self.modal && !in_dialog) {
            return Vec2::ZERO;
        }
        let (over, delta) = ctx.input(|i| {
            (
                i.pointer.hover_pos().is_some_and(|p| view.contains(p)),
                i.smooth_scroll_delta(),
            )
        });
        if !over {
            return Vec2::ZERO;
        }
        self.wheel_taken = true;
        delta
    }

    /// Makes an interaction of `rect` that Tab reaches, and gives it the keyboard if that was asked for.
    pub fn control(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        disabled: bool,
        arrows: bool,
    ) -> Response {
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let r = ui.interact(rect, id, sense);
        if !disabled {
            self.controls.push((id, arrows));
            if self.focus_next == Some(id) {
                self.focus_next = None;
                r.request_focus();
            }
            if r.has_focus() {
                lock(ui.ctx(), id, arrows);
            }
        }
        r
    }

    /// A button in the look of the app.
    pub fn button(&mut self, ui: &Ui, rect: Rect, id: Id, b: Button) -> Response {
        let arrows = b.look == Look::Menu;
        let r = self.control(ui, rect, id, b.disabled, arrows);
        let pal = self.pal;
        let on = b.pressed == Some(true) || b.expanded == Some(true);
        let hover = r.hovered() && !b.disabled;
        let (mut fill, mut border) = match b.look {
            Look::Plain => (pal.panel, pal.line),
            Look::Set => (Color32::TRANSPARENT, Color32::TRANSPARENT),
            Look::Go => (pal.hot, pal.hot),
            Look::Menu | Look::Bare => (Color32::TRANSPARENT, Color32::TRANSPARENT),
        };
        let mut ink = b.color.unwrap_or(match b.look {
            Look::Go => pal.onhot,
            _ => pal.ink,
        });
        if hover && !matches!(b.look, Look::Menu | Look::Bare) {
            border = pal.ink;
        }
        if b.look == Look::Menu && (hover || r.has_focus()) {
            fill = pal.bg;
        }
        if on {
            (fill, border, ink) = (pal.ink, pal.ink, pal.bg);
        }
        if b.disabled {
            fill = fill.gamma_multiply(0.4);
            border = border.gamma_multiply(0.4);
            ink = ink.gamma_multiply(0.4);
        }
        let radius = b.radius.unwrap_or(6);
        let painter = ui.painter();
        boxed(painter, rect, radius, fill, border, 1.0);
        let font = b.font.unwrap_or(if b.look == Look::Go {
            Type::bold(16.0)
        } else {
            BODY
        });
        let icon = b.icon.map(|_| 18.0);
        if b.text.is_empty() {
            if let Some(path) = b.icon {
                let at = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
                self.icons.paint(painter, at, path, ink);
            }
        } else {
            let galley = galley(ui, b.text, font, ink, f32::INFINITY);
            let before = icon.map_or(0.0, |w| w + 7.0);
            let width = before + galley.size().x;
            let x = match b.left {
                Some(pad) => rect.left() + pad,
                None => rect.center().x - width / 2.0,
            };
            if let Some(path) = b.icon {
                let at = Rect::from_min_size(pos2(x, rect.center().y - 9.0), Vec2::splat(18.0));
                self.icons.paint(painter, at, path, ink);
            }
            let top = rect.center().y - font.line / 2.0;
            painter.galley(pos2(x + before, top), galley, ink);
        }
        if self.ringed(&r) {
            ring(painter, rect, radius, pal.hot);
        }
        let name = b.name.unwrap_or(b.text);
        let enabled = !b.disabled;
        r.widget_info(|| match (b.pressed, b.expanded) {
            (Some(on), _) => WidgetInfo::selected(Role::Button, enabled, on, name),
            _ => WidgetInfo::labeled(Role::Button, enabled, name),
        });
        if let Some(open) = b.expanded {
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_expanded(open));
        }
        if let Some(role) = b.role {
            ui.ctx().accesskit_node_builder(r.id, |n| n.set_role(role));
        }
        if let Some(tip) = b.tip {
            self.title(&r, tip);
        }
        r
    }

    /// The width a button with these words takes: the text, padding on both sides and the border.
    pub fn button_width(&self, ui: &Ui, text: &str, font: Type, pad: f32) -> f32 {
        width(ui, text, font) + pad * 2.0 + 2.0
    }

    /// Draws a built-in icon by name.
    pub fn icon(&mut self, painter: &Painter, at: Rect, name: &str, color: Color32) {
        self.icons.paint(painter, at, name, color);
    }

    /// A box that panels sit on: it covers the canvas and takes the pointer.
    pub fn panel(&mut self, ui: &Ui, rect: Rect, radius: u8, name: &str, shadow: bool) -> Response {
        let r = ui.interact(rect, Id::unique(("ig-panel", name)), Sense::hover());
        if shadow {
            drop_shadow(ui.painter(), rect, radius);
        }
        boxed(
            ui.painter(),
            rect,
            radius,
            self.pal.panel,
            self.pal.line,
            1.0,
        );
        self.covered.push(rect);
        r
    }

    /// A tick box with words beside it. `rect` is the whole row.
    pub fn checkbox(&mut self, ui: &Ui, rect: Rect, id: Id, on: bool, text: &str) -> Response {
        let r = self.control(ui, rect, id, false, false);
        let pal = self.pal;
        let painter = ui.painter();
        let tick = Rect::from_min_size(
            pos2(rect.left() + 4.0, rect.center().y - 10.0),
            Vec2::splat(20.0),
        );
        let (light, night) = (on && !pal.dark, on && pal.dark);
        let fill = if light {
            hex(0x0075ff)
        } else if night {
            hex(0x99c8ff)
        } else if pal.dark {
            hex(0x3b3b3b)
        } else {
            Color32::WHITE
        };
        let border = if on {
            fill
        } else if r.hovered() {
            hex(0x4f4f4f)
        } else if pal.dark {
            hex(0x858585)
        } else {
            hex(0x767676)
        };
        boxed(painter, tick, 3, fill, border, 1.0);
        if on {
            let stroke = Stroke::new(
                2.6,
                if pal.dark {
                    hex(0x3b3b3b)
                } else {
                    Color32::WHITE
                },
            );
            let p = |x: f32, y: f32| tick.min + vec2(x, y);
            painter.add(egui::Shape::line(
                vec![p(4.5, 10.5), p(8.5, 14.5), p(15.5, 6.0)],
                stroke,
            ));
        }
        let galley = galley(ui, text, BODY, pal.ink, f32::INFINITY);
        painter.galley(
            pos2(tick.right() + 4.0 + 9.0, rect.center().y - BODY.line / 2.0),
            galley,
            pal.ink,
        );
        if self.ringed(&r) {
            ring(painter, tick, 3, pal.hot);
        }
        r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, text));
        r
    }
}

/// Keeps `egui` from moving the focus with keys that the focused control uses itself.
pub(crate) fn lock(ctx: &Context, id: Id, arrows: bool) {
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            EventFilter {
                tab: false,
                horizontal_arrows: arrows,
                vertical_arrows: arrows,
                escape: true,
            },
        );
    });
}

/// A filled box with a border inside its edge, as CSS draws one.
pub(crate) fn boxed(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    fill: Color32,
    border: Color32,
    width: f32,
) {
    painter.rect(
        rect,
        CornerRadius::same(radius),
        fill,
        Stroke::new(width, border),
        StrokeKind::Inside,
    );
}

/// The outline of focus: 3 pixels of the accent colour, 2 pixels off.
pub(crate) fn ring(painter: &Painter, rect: Rect, radius: u8, color: Color32) {
    painter.rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(if radius == 0 { 2 } else { radius + 2 }),
        Stroke::new(3.0, color),
        StrokeKind::Outside,
    );
}

/// `box-shadow: 0 12px 40px #0004`.
pub(crate) fn drop_shadow(painter: &Painter, rect: Rect, radius: u8) {
    let shadow = Shadow {
        offset: [0, 12],
        blur: 44,
        spread: 0,
        color: Color32::from_black_alpha(0x44),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius)));
}

/// Words laid out with CSS line spacing, wrapping at `wrap`.
pub(crate) fn galley(ui: &Ui, text: &str, ty: Type, color: Color32, wrap: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: ty.id(),
            color,
            line_height: Some(ty.line),
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job.round_output_to_gui = false;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// One line of words, cut with "…" when it does not fit.
pub(crate) fn elided(ui: &Ui, text: &str, ty: Type, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: ty.id(),
            color,
            line_height: Some(ty.line),
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job.round_output_to_gui = false;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The width of one line of words.
pub(crate) fn width(ui: &Ui, text: &str, ty: Type) -> f32 {
    galley(ui, text, ty, Color32::PLACEHOLDER, f32::INFINITY)
        .size()
        .x
}

/// Writes words with their top left corner at `at`. Gives back the room they took.
pub(crate) fn text(ui: &Ui, at: Pos2, words: &str, ty: Type, color: Color32, wrap: f32) -> Vec2 {
    let g = galley(ui, words, ty, color, wrap);
    let size = g.size();
    ui.painter().galley(at, g, color);
    size
}

/// Tells screen readers about a part of the window that is not a control.
pub(crate) fn describe(ui: &Ui, rect: Rect, name: &str, role: Role, label: &str) -> Id {
    let r = ui.interact(rect, Id::unique(("ig-node", name)), Sense::hover());
    ui.ctx().accesskit_node_builder(r.id, |n| {
        n.set_role(role);
        n.set_label(label);
        n.set_bounds(egui::accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
    });
    r.id
}

/// The little triangle that opens and closes: pointing down or right, `size` across, about `at`.
pub(crate) fn triangle(painter: &Painter, at: Pos2, size: f32, down: bool, color: Color32) {
    let (h, w) = (size / 2.0, size * 0.43);
    let points = if down {
        vec![at + vec2(-h, -w), at + vec2(h, -w), at + vec2(0.0, w)]
    } else {
        vec![at + vec2(-w, -h), at + vec2(w, 0.0), at + vec2(-w, h)]
    };
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

impl Kit {
    /// A box for one line of text, as `input` looks today.
    pub fn field(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        text: &mut String,
        hint: &str,
        name: &str,
    ) -> Response {
        let pal = self.pal;
        // A click on the padding is a click in the field.
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        boxed(ui.painter(), rect, 5, pal.bg, pal.line, 1.0);
        let line = 20.0;
        let inner = Rect::from_min_size(
            pos2(rect.left() + 10.0, rect.center().y - line / 2.0),
            vec2(rect.width() - 20.0, line),
        );
        let mut child = child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand2(vec2(1.0, 2.0)).intersect(ui.clip_rect()));
        let edit = egui::TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(inner.width())
            .font(BODY.id())
            .text_color(pal.ink)
            .hint_text(
                egui::RichText::new(hint)
                    .font(BODY.id())
                    .color(pal.placeholder),
            );
        let r = child.add(edit);
        self.after_field(ui, &r, rect, id);
        r.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        r
    }

    fn after_field(&mut self, ui: &Ui, r: &Response, rect: Rect, id: Id) {
        self.fields.push(id);
        if self.focus_next == Some(id) {
            self.focus_next = None;
            r.request_focus();
            ui.ctx().request_repaint();
        }
        // Fields show their focus whichever way they got it.
        if r.has_focus() {
            ring(ui.painter(), rect, 5, self.pal.hot);
        }
    }

    /// A box for several lines, as `textarea` looks today. Its lower right corner can be dragged to make it
    /// taller: `height` is the height it is drawn at. With `wrap` off, long lines scroll sideways.
    #[allow(clippy::too_many_arguments)]
    pub fn area(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        text: &mut String,
        hint: &str,
        name: &str,
        ty: Type,
        wrap: bool,
    ) -> Response {
        let pal = self.pal;
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        boxed(ui.painter(), rect, 5, pal.bg, pal.line, 1.0);
        let inner = Rect::from_min_max(rect.min + vec2(10.0, 8.0), rect.max - vec2(10.0, 8.0));
        let mut child = child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand(1.0).intersect(ui.clip_rect()));
        let ink = pal.ink;
        let mut layout = |ui: &Ui, buf: &dyn egui::TextBuffer, width: f32| {
            let max = if wrap { width } else { f32::INFINITY };
            galley(ui, buf.as_str(), ty, ink, max)
        };
        let r = egui::ScrollArea::new([!wrap, true])
            .id_salt(id.with("scroll"))
            .auto_shrink(false)
            .max_height(inner.height())
            .max_width(inner.width())
            .show(&mut child, |ui| {
                let edit = egui::TextEdit::multiline(text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(if wrap { inner.width() } else { f32::INFINITY })
                    .desired_rows(1)
                    .min_size(vec2(inner.width(), inner.height()))
                    .font(ty.id())
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(ty.id())
                            .color(pal.placeholder),
                    )
                    .layouter(&mut layout);
                ui.add(edit)
            })
            .inner;
        // The two strokes of the corner that resizes.
        let corner = rect.max - vec2(2.0, 2.0);
        let stroke = Stroke::new(1.0, pal.dim);
        for d in [8.0, 4.0] {
            ui.painter()
                .line_segment([corner - vec2(d, 0.0), corner - vec2(0.0, d)], stroke);
        }
        self.after_field(ui, &r, rect, id);
        r.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        r
    }

    /// The corner of a text area, which changes its height by dragging.
    pub fn grip(&mut self, ui: &Ui, rect: Rect, id: Id) -> f32 {
        let corner = Rect::from_min_max(rect.max - vec2(14.0, 14.0), rect.max);
        let r = ui
            .interact(corner, id.with("grip"), Sense::DRAG)
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if r.dragged() { r.drag_delta().y } else { 0.0 }
    }

    /// A `select`: the choice, and a list of the others when pressed. Gives back a newly picked one.
    pub fn select(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        items: &[&str],
        current: usize,
        name: &str,
    ) -> Option<usize> {
        let r = self.control(ui, rect, id, false, true);
        let pal = self.pal;
        let painter = ui.painter();
        boxed(painter, rect, 5, pal.bg, pal.line, 1.0);
        let shown = items.get(current).copied().unwrap_or("");
        let g = elided(ui, shown, BODY, pal.ink, rect.width() - 30.0);
        painter.galley(
            pos2(rect.left() + 10.0, rect.center().y - BODY.line / 2.0),
            g,
            pal.ink,
        );
        let c = pos2(rect.right() - 10.0, rect.center().y + 0.5);
        painter.add(egui::Shape::line(
            vec![
                c + vec2(-4.0, -2.25),
                c + vec2(0.0, 1.75),
                c + vec2(4.0, -2.25),
            ],
            Stroke::new(1.75, pal.ink),
        ));
        if self.ringed(&r) {
            ring(painter, rect, 5, pal.hot);
        }
        r.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
            info.current_text_value = Some(shown.to_owned());
            info
        });

        let mut picked = None;
        let ctx = ui.ctx().clone();
        let open = self.list.filter(|(of, _)| *of == id);
        // Enter and Space click too, but over an open list they choose.
        let pressed = r.clicked() && (open.is_none() || r.clicked_by(PointerButton::Primary));
        // Keys typed fast arrive together, and each of them counts.
        let presses = |key| ctx.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, key));
        let last = items.len().saturating_sub(1);
        if pressed {
            self.list = match open {
                Some(_) => None,
                None => Some((id, current)),
            };
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        } else if r.has_focus() && open.is_none() {
            // Arrows change a closed select, as they do in a browser.
            let down = presses(egui::Key::ArrowDown);
            let to = (current + down)
                .min(last)
                .saturating_sub(presses(egui::Key::ArrowUp));
            picked = Some(to);
        }
        if let Some((_, mut marked)) = self.list.filter(|(of, _)| *of == id) {
            marked = (marked + presses(egui::Key::ArrowDown))
                .min(last)
                .saturating_sub(presses(egui::Key::ArrowUp));
            if super::key(&ctx, egui::Key::Home) {
                marked = 0;
            }
            if super::key(&ctx, egui::Key::End) {
                marked = items.len().saturating_sub(1);
            }
            // A letter goes to the next choice that starts with it.
            let typed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Text(t) => t.chars().next(),
                    _ => None,
                })
            });
            if let Some(c) = typed {
                let c = c.to_lowercase().next();
                let found = (1..=items.len())
                    .map(|i| (marked + i) % items.len())
                    .find(|&i| {
                        items[i]
                            .chars()
                            .next()
                            .and_then(|f| f.to_lowercase().next())
                            == c
                    });
                marked = found.unwrap_or(marked);
            }
            let row = 24.0;
            let h = row * items.len() as f32 + 6.0;
            let screen = ctx.content_rect();
            let y = if rect.bottom() + h > screen.bottom() - 4.0 {
                (rect.top() - h).max(4.0)
            } else {
                rect.bottom()
            };
            let list = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), h));
            let top = layer(&ctx, Order::Tooltip, "list");
            self.panel(&top, list, 5, "list", true);
            boxed(top.painter(), list, 5, pal.bg, pal.line, 1.0);
            let mut closed = false;
            for (i, item) in items.iter().enumerate() {
                let line = Rect::from_min_size(
                    pos2(list.left() + 1.0, list.top() + 3.0 + row * i as f32),
                    vec2(list.width() - 2.0, row),
                );
                let res = top.interact(line, id.with(("item", i)), Sense::CLICK);
                if res.hovered() && ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    marked = i;
                }
                let ink = if marked == i { Color32::WHITE } else { pal.ink };
                if marked == i {
                    top.painter()
                        .rect_filled(line, CornerRadius::ZERO, pal.selection);
                }
                let g = elided(ui, item, BODY, ink, line.width() - 18.0);
                top.painter().galley(
                    pos2(line.left() + 9.0, line.center().y - BODY.line / 2.0),
                    g,
                    ink,
                );
                res.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, i == current, *item)
                });
                ctx.accesskit_node_builder(res.id, |n| n.set_role(Role::ListBoxOption));
                if res.clicked() {
                    picked = Some(i);
                    closed = true;
                }
            }
            let chose = super::key(&ctx, egui::Key::Enter) | super::key(&ctx, egui::Key::Space);
            if chose && !pressed {
                picked = Some(marked);
                closed = true;
            }
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !list.contains(p) && !rect.contains(p))
            });
            let left = self.keyboard && !r.has_focus() && !r.clicked();
            self.list = (!closed && !outside && !left).then_some((id, marked));
        }
        picked.filter(|&i| i != current)
    }
}

/// Where a scrolled list is.
#[derive(Clone, Copy, Default)]
struct Scroll {
    offset: f32,
}

impl Kit {
    /// Scrolls content `height` tall in `view`: by the wheel, a finger or the bar. Gives a `Ui` that shows only
    /// what is in `view`, and how far down it is.
    pub fn scroll(
        &mut self,
        ui: &Ui,
        view: Rect,
        id: Id,
        height: f32,
        in_dialog: bool,
    ) -> (Ui, f32) {
        let ctx = ui.ctx().clone();
        let max = (height - view.height()).max(0.0);
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        let turn = self.wheel(&ctx, view, in_dialog);
        at.offset -= turn.y;
        let finger = ctx.input(|i| {
            (i.any_touches() && i.pointer.press_origin().is_some_and(|p| view.contains(p)))
                .then(|| i.pointer.delta().y)
        });
        at.offset -= finger.unwrap_or(0.0);
        at.offset = at.offset.clamp(0.0, max);
        ctx.data_mut(|d| d.insert_temp(id, at));
        let mut child = child(ui, view, id.with("view"));
        child.set_clip_rect(view.intersect(ui.clip_rect()));
        (child, at.offset)
    }

    /// The thin bar of a scrolled list, over its right edge while the pointer is there.
    pub fn scrollbar(&mut self, ui: &Ui, view: Rect, id: Id, height: f32) {
        let ctx = ui.ctx();
        let max = height - view.height();
        if max <= 0.5 {
            return;
        }
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        let thumb = (view.height() * view.height() / height).max(24.0);
        let run = view.height() - thumb;
        let y = view.top() + run * (at.offset / max).clamp(0.0, 1.0);
        let bar = Rect::from_min_size(pos2(view.right() - 6.0, y), vec2(6.0, thumb));
        let r = ui.interact(bar, id.with("bar"), Sense::DRAG);
        if r.dragged() && run > 0.0 {
            at.offset = (at.offset + r.drag_delta().y * max / run).clamp(0.0, max);
            ctx.data_mut(|d| d.insert_temp(id, at));
            ctx.request_repaint();
        }
        // Not while something else lies over the list.
        let over = ui.rect_contains_pointer(view);
        if over || r.dragged() {
            let strength = if r.hovered() || r.dragged() {
                0.45
            } else {
                0.25
            };
            ui.painter().rect_filled(
                bar.shrink2(vec2(1.0, 0.0)),
                CornerRadius::same(2),
                self.pal.ink.gamma_multiply(strength),
            );
        }
    }

    /// Scrolls list `id` so that `item`, in window coordinates, shows in `view`.
    pub fn reveal(&mut self, ctx: &Context, id: Id, view: Rect, item: Rect) {
        let by = if item.top() < view.top() {
            item.top() - view.top()
        } else if item.bottom() > view.bottom() {
            item.bottom() - view.bottom()
        } else {
            return;
        };
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        at.offset += by;
        ctx.data_mut(|d| d.insert_temp(id, at));
        ctx.request_repaint();
    }

    /// Keeps a control that the keyboard has just moved to in view.
    pub fn follow(&mut self, ctx: &Context, id: Id, view: Rect, r: &Response) {
        if self.keyboard && r.gained_focus() {
            self.reveal(ctx, id, view, r.rect.expand(5.0));
        }
    }

    /// Starts a list from the top again.
    pub fn rewind(&mut self, ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.insert_temp(id, Scroll::default()));
    }

    /// Up and Down move along these controls while one of them has the keyboard.
    pub fn walk(&mut self, ctx: &Context, ids: &[Id]) {
        let focused = ctx.memory(|m| m.focused());
        let Some(at) = ids.iter().position(|&i| Some(i) == focused) else {
            return;
        };
        let to = if super::key(ctx, egui::Key::ArrowDown) {
            (at + 1) % ids.len()
        } else if super::key(ctx, egui::Key::ArrowUp) {
            (at + ids.len() - 1) % ids.len()
        } else {
            return;
        };
        ctx.memory_mut(|m| m.request_focus(ids[to]));
        ctx.request_repaint();
    }
}

/// A `Ui` for part of another one, without taking room in it.
pub(crate) fn child(ui: &Ui, rect: Rect, id: Id) -> Ui {
    let builder = UiBuilder::new().layer_id(ui.layer_id()).max_rect(rect);
    let mut child = Ui::new(ui.ctx().clone(), id, builder);
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}

/// How far down list `id` is.
pub(crate) fn scrolled(ctx: &Context, id: Id) -> f32 {
    ctx.data_mut(|d| d.get_temp::<Scroll>(id).unwrap_or_default())
        .offset
}

/// Selects all of the field `id`, which holds `len` characters, for when it next has the keyboard.
pub(crate) fn select_all(ctx: &Context, id: Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(len));
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
}

/// Text that may break anywhere, as a long command does.
pub(crate) fn galley_anywhere(
    ui: &Ui,
    text: &str,
    ty: Type,
    color: Color32,
    wrap: f32,
) -> Arc<Galley> {
    let format = TextFormat {
        font_id: ty.id(),
        color,
        line_height: Some(ty.line),
        ..Default::default()
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap = TextWrapping {
        max_width: wrap,
        break_anywhere: false,
        ..Default::default()
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// As much of the end of `text` as fits in `room`, with "…" for what was cut off.
pub(crate) fn tail(ui: &Ui, text: &str, ty: Type, room: f32) -> String {
    if width(ui, text, ty) <= room {
        return text.to_owned();
    }
    let cuts: Vec<usize> = text.char_indices().map(|c| c.0).skip(1).collect();
    let shown = |i: usize| format!("…{}", &text[cuts[i]..]);
    let (mut low, mut high) = (0, cuts.len());
    while low < high {
        let mid = (low + high) / 2;
        if width(ui, &shown(mid), ty) <= room {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    if low < cuts.len() {
        shown(low)
    } else {
        "…".to_owned()
    }
}

/// Words about `middle` with every figure and stop as wide as the others, as `tabular-nums` sets this font, so
/// that a number does not move while it changes.
pub(crate) fn tabular(ui: &Ui, middle: Pos2, words: &str, ty: Type, color: Color32) {
    // The font's tabular figures are 1300 of its 2048 units wide.
    let cell = ty.size * 1300.0 / 2048.0;
    let glyphs: Vec<_> = words
        .chars()
        .map(|c| {
            let glyph = galley(ui, &c.to_string(), ty, color, f32::INFINITY);
            let fixed = c.is_ascii_digit() || c == '.' || c == '×';
            let advance = if fixed { cell } else { glyph.size().x };
            (glyph, advance)
        })
        .collect();
    let mut x = middle.x - glyphs.iter().map(|g| g.1).sum::<f32>() / 2.0;
    for (glyph, advance) in glyphs {
        let at = pos2(
            x + (advance - glyph.size().x) / 2.0,
            middle.y - glyph.size().y / 2.0,
        );
        ui.painter().galley(at, glyph, color);
        x += advance;
    }
}

/// The height of laid out text as a page gives it: whole lines, not rounded to pixels.
pub(crate) fn tall(galley: &Galley, ty: Type) -> f32 {
    galley.rows.len().max(1) as f32 * ty.line
}
