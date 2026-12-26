//! Buttons.

use super::face::{BODY, Type};
use super::kit::{Kit, Reach};
use super::{paint, text};
use egui::accesskit::Role;
use egui::{Color32, Id, Rect, Response, Ui, Vec2, WidgetInfo, pos2};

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

impl Kit {
    /// A button in the look of the app.
    pub fn button(&mut self, ui: &Ui, rect: Rect, id: Id, b: Button) -> Response {
        let reach = match (b.disabled, b.look) {
            (true, _) => Reach::Off,
            (false, Look::Menu) => Reach::Arrows,
            (false, _) => Reach::Press,
        };
        let r = self.control(ui, rect, id, reach);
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
        paint::boxed(painter, rect, radius, fill, border, 1.0);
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
            let galley = text::galley(ui, b.text, font, ink, f32::INFINITY);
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
            paint::ring(painter, rect, radius, pal.hot);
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
        text::width(ui, text, font) + pad * 2.0 + 2.0
    }
}
