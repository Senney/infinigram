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
pub(crate) struct Button<'label> {
    pub text: &'label str,
    pub look: Look,
    pub pressed: Option<bool>,
    pub expanded: Option<bool>,
    pub disabled: bool,
    pub radius: Option<u8>,
    /// The name for screen readers, when the text is not it.
    pub name: Option<&'label str>,
    /// Shown when the pointer rests on it.
    pub tip: Option<&'label str>,
    /// Text at the left, with this padding.
    pub left: Option<f32>,
    /// A built-in icon before the text, or alone when the text is empty.
    pub icon: Option<&'label str>,
    pub color: Option<Color32>,
    pub font: Option<Type>,
    pub role: Option<Role>,
}

impl<'label> Button<'label> {
    pub(crate) fn new(text: &'label str) -> Self {
        Button {
            text,
            ..Button::default()
        }
    }

    pub(crate) fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }
    pub(crate) fn tip(mut self, tip: &'label str) -> Self {
        self.tip = Some(tip);
        self
    }
    pub(crate) fn name(mut self, name: &'label str) -> Self {
        self.name = Some(name);
        self
    }
    pub(crate) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Kit {
    /// A button in the look of the app.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a button is written out in the call"
    )]
    pub(crate) fn button(&mut self, ui: &Ui, rect: Rect, id: Id, button: Button<'_>) -> Response {
        let reach = match (button.disabled, button.look) {
            (true, _) => Reach::Off,
            (false, Look::Menu) => Reach::Arrows,
            (false, _) => Reach::Press,
        };
        let response = self.control(ui, rect, id, reach);
        let palette = self.palette;
        let on = button.pressed == Some(true) || button.expanded == Some(true);
        let hover = response.hovered() && !button.disabled;
        let (mut fill, mut border) = match button.look {
            Look::Plain => (palette.panel, palette.line),
            Look::Go => (palette.hot, palette.hot),
            Look::Set | Look::Menu | Look::Bare => (Color32::TRANSPARENT, Color32::TRANSPARENT),
        };
        let mut ink = button.color.unwrap_or(match button.look {
            Look::Go => palette.onhot,
            _ => palette.ink,
        });
        if hover && !matches!(button.look, Look::Menu | Look::Bare) {
            border = palette.ink;
        }
        if button.look == Look::Menu && (hover || response.has_focus()) {
            fill = palette.bg;
        }
        if on {
            (fill, border, ink) = (palette.ink, palette.ink, palette.bg);
        }
        if button.disabled {
            fill = fill.gamma_multiply(0.4);
            border = border.gamma_multiply(0.4);
            ink = ink.gamma_multiply(0.4);
        }
        let radius = button.radius.unwrap_or(6);
        let painter = ui.painter();
        paint::boxed(painter, rect, radius, fill, border, 1.0);
        let font = button.font.unwrap_or_else(|| {
            if button.look == Look::Go {
                Type::bold(16.0)
            } else {
                BODY
            }
        });
        let icon = button.icon.map(|_| 18.0);
        if button.text.is_empty() {
            if let Some(path) = button.icon {
                let at = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
                self.icons.paint(painter, at, path, ink);
            }
        } else {
            let galley = text::galley(ui, button.text, font, ink, f32::INFINITY);
            let before = icon.map_or(0.0, |w| w + 7.0);
            let width = before + galley.size().x;
            let x = match button.left {
                Some(pad) => rect.left() + pad,
                None => rect.center().x - width / 2.0,
            };
            if let Some(path) = button.icon {
                let at = Rect::from_min_size(pos2(x, rect.center().y - 9.0), Vec2::splat(18.0));
                self.icons.paint(painter, at, path, ink);
            }
            let top = rect.center().y - font.line / 2.0;
            painter.galley(pos2(x + before, top), galley, ink);
        }
        if self.ringed(&response) {
            paint::ring(painter, rect, radius, palette.hot);
        }
        let name = button.name.unwrap_or(button.text);
        let enabled = !button.disabled;
        response.widget_info(|| match (button.pressed, button.expanded) {
            (Some(on), _) => WidgetInfo::selected(Role::Button, enabled, on, name),
            _ => WidgetInfo::labeled(Role::Button, enabled, name),
        });
        if let Some(open) = button.expanded {
            ui.ctx()
                .accesskit_node_builder(response.id, |n| n.set_expanded(open));
        }
        if let Some(role) = button.role {
            ui.ctx()
                .accesskit_node_builder(response.id, |n| n.set_role(role));
        }
        if let Some(tip) = button.tip {
            self.title(&response, tip);
        }
        response
    }

    /// The width a button with these words takes: the text, padding on both sides and the border.
    #[expect(clippy::unused_self, reason = "called on the kit, as the widgets are")]
    pub(crate) fn button_width(&self, ui: &Ui, text: &str, font: Type, pad: f32) -> f32 {
        text::width(ui, text, font) + pad * 2.0 + 2.0
    }
}
