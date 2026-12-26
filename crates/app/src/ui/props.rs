//! The properties of what is selected, on the right.

use egui::accesskit::Role;
use egui::{Color32, Id, Key, Rect, Sense, Stroke, Ui as Egui, WidgetInfo, pos2, vec2};
use infinigram_core::library::COLORS;
use infinigram_core::model::{Color as Pick, End};
use infinigram_draw::Color;
use infinigram_editor::{Align, Command, END_NAMES, Editor, Properties};
use std::iter;

use super::kit::{self, Area, BODY, Button, Face, Lines, Reach, SMALL, Scrolls, Shade, Type};
use super::{Side, Ui};

#[derive(Default, Debug)]
pub(crate) struct State {
    /// Put the keyboard in the arrow's label, when it is next drawn.
    label: bool,
    /// How much taller the two text areas were dragged.
    desc_more: f32,
    code_more: f32,
}

impl State {
    /// The window asked for the arrow's label to be typed.
    pub(crate) fn focus_label(&mut self) {
        self.label = true;
    }
}

const CODE: Type = Type::new(Face::Mono, 14.0, 20.3);
const AUTO_TIP: &str = "Forget the points and let the line find its own way";
const LINKS_TIP: &str = "List them in the outline, to jump to what they join";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Name,
    Kind,
    Desc,
    Code,
    Label,
    Line,
    Tail,
    Head,
    Auto,
    Swap,
    Count,
    Aligns,
    Swatches,
    Links,
    Fly,
    Dup,
    Wrap,
}

fn parts(properties: &Properties, state: &State) -> Vec<(Part, f32)> {
    use Part::{
        Aligns, Auto, Code, Count, Desc, Dup, Fly, Head, Kind, Label, Line, Links, Name, Swap,
        Swatches, Tail, Wrap,
    };
    let field = 20.3 + 3.0 + 40.0;
    let mut out = Vec::new();
    if properties.one.is_some() {
        out.push((Name, field));
        out.push((Kind, field));
        out.push((Desc, 23.3 + 62.4 + state.desc_more));
        out.push((Code, 23.3 + 76.9 + state.code_more));
    }
    if let Some(arrow) = &properties.arrow {
        out.extend([(Label, field), (Line, field), (Tail, field), (Head, field)]);
        if arrow.steered {
            out.push((Auto, 40.0));
        }
        out.push((Swap, 40.0));
    }
    if properties.many.is_some() {
        out.push((Count, 23.2));
        out.push((Aligns, 76.0));
    }
    out.push((Swatches, 28.0));
    // Rows with nothing in them still have their gap, as today's empty rows do.
    out.push((
        Links,
        if properties.links.is_some() {
            40.0
        } else {
            0.0
        },
    ));
    out.push((Fly, if properties.zoom_and_icon { 40.0 } else { 0.0 }));
    out.push((Dup, 40.0));
    if properties.duplicate_and_wrap {
        out.push((Wrap, 40.0));
    }
    out
}

fn colour(c: Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

pub(crate) fn show(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let Some(properties) = editor.properties() else {
        ui.props.label = false;
        return;
    };
    let ctx = layer.ctx().clone();
    let parts = parts(&properties, &ui.props);
    let content: f32 = parts.iter().map(|properties| properties.1).sum::<f32>()
        + 10.0 * (parts.len() as f32 - 1.0)
        + 28.0;
    let screen = ctx.content_rect();
    let narrow = screen.width() <= 760.0;
    let most = if narrow {
        screen.height() * 0.44
    } else {
        screen.height() - 150.0
    };
    let height = (content + 2.0).min(most).max(60.0);
    let outer = if narrow {
        Rect::from_min_size(
            pos2(12.0, screen.bottom() - 134.0 - height),
            vec2(screen.width() - 24.0, height),
        )
    } else {
        Rect::from_min_size(pos2(screen.right() - 282.0, 64.0), vec2(270.0, height))
    };
    ui.kit.panel(layer, outer, 8, "panel", Shade::Flat);
    kit::describe(layer, outer, "panel-node", Role::Complementary, "Selection");
    let inner = outer.shrink(1.0);
    let scroll = Id::unique("ig-props");
    // Something else selected starts from the top.
    let of = editor
        .store()
        .selected()
        .first()
        .map_or(0, egui::util::hash);
    if ctx.data_mut(|d| {
        let was = d.get_temp::<u64>(scroll.with("of"));
        d.insert_temp(scroll.with("of"), of);
        was != Some(of)
    }) {
        ui.kit.rewind(&ctx, scroll);
    }
    let (list, offset) = ui.kit.scroll(layer, inner, scroll, content, Scrolls::Panel);
    let palette = ui.kit.palette;
    let left = outer.left() + 15.0;
    let width = outer.width() - 30.0;
    let mut y = outer.top() + 15.0 - offset;

    if ui.props.label && properties.arrow.is_some() {
        ui.props.label = false;
        ui.kit.focus_next = Some(kit::id("elabel"));
        let len = properties
            .arrow
            .as_ref()
            .map_or(0, |arrow| arrow.label.chars().count());
        kit::select_all(&ctx, kit::id("elabel"), len);
    }

    for (part, h) in parts {
        let r = Rect::from_min_size(pos2(left, y), vec2(width, h));
        y += h + 10.0;
        // Where the control of a labelled field goes.
        let under = Rect::from_min_max(pos2(left, r.top() + 23.3), r.max);
        let label = |words: &str, of: Id| {
            let size = kit::text(&list, r.min, words, SMALL, palette.dim, width);
            let at = Rect::from_min_size(r.min, size);
            if list.interact(at, of.with("label"), Sense::CLICK).clicked() {
                list.memory_mut(|m| m.request_focus(of));
            }
        };
        let half = |i: usize| {
            let w = (width - 8.0) / 2.0;
            Rect::from_min_size(pos2(left + i as f32 * (w + 8.0), r.top()), vec2(w, h))
        };
        let button = |ui: &mut Ui, at: Rect, key: &str, b: Button<'_>| {
            let response = ui.kit.button(&list, at, kit::id(key), b);
            ui.kit.follow(&ctx, scroll, inner, &response);
            response.clicked()
        };
        match part {
            Part::Name | Part::Label => {
                let (key, words, now) = match (&properties.one, &properties.arrow) {
                    (_, Some(arrow)) if part == Part::Label => {
                        ("elabel", "Label", arrow.label.clone())
                    }
                    (Some(one), _) => ("fname", "Name", one.name.clone()),
                    _ => continue,
                };
                label(words, kit::id(key));
                let mut text = now;
                let response = ui
                    .kit
                    .field(&list, under, kit::id(key), &mut text, "", words);
                ui.kit.follow(&ctx, scroll, inner, &response);
                if response.changed() {
                    editor.run(match part {
                        Part::Label => Command::SetLabel(text),
                        _ => Command::SetName(text),
                    });
                }
                if response.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                    ui.surrender = true;
                }
            }
            Part::Kind => {
                let Some(one) = &properties.one else { continue };
                label("Type", kit::id("fkind"));
                let all: Vec<_> = infinigram_editor::kind_options().collect();
                let names: Vec<&str> = all.iter().map(|k| k.1).collect();
                let now = all.iter().position(|k| k.0 == one.kind).unwrap_or(0);
                if let Some(i) = ui
                    .kit
                    .select(&list, under, kit::id("fkind"), &names, now, "Type")
                {
                    editor.run(Command::SetKind(all[i].0));
                }
            }
            Part::Desc | Part::Code => {
                let Some(one) = &properties.one else { continue };
                let code = part == Part::Code;
                let (key, words, font, mut text) = if code {
                    ("fcode", "Code or notes inside", CODE, one.code.clone())
                } else {
                    ("fdesc", "Description", BODY, one.description.clone())
                };
                label(words, kit::id(key));
                let area = Area {
                    id: kit::id(key),
                    hint: "",
                    name: words,
                    font,
                    lines: if code { Lines::Scroll } else { Lines::Wrap },
                };
                let response = ui.kit.area(&list, under, &mut text, area);
                ui.kit.follow(&ctx, scroll, inner, &response);
                let drag = ui.kit.grip(&list, under, kit::id(key));
                let more = if code {
                    &mut ui.props.code_more
                } else {
                    &mut ui.props.desc_more
                };
                *more = (*more + drag).clamp(0.0, 400.0);
                if response.changed() {
                    editor.run(if code {
                        Command::SetCode(text)
                    } else {
                        Command::SetDescription(text)
                    });
                }
            }
            Part::Line => {
                let Some(arrow) = &properties.arrow else {
                    continue;
                };
                label("Line", kit::id("eline"));
                let now = usize::from(arrow.dashed);
                if let Some(i) = ui.kit.select(
                    &list,
                    under,
                    kit::id("eline"),
                    &["Solid", "Dashed"],
                    now,
                    "Line",
                ) {
                    editor.run(Command::SetDashed(i == 1));
                }
            }
            Part::Tail | Part::Head => {
                let Some(arrow) = &properties.arrow else {
                    continue;
                };
                let tail = part == Part::Tail;
                let (key, title, end) = if tail {
                    ("etail", &arrow.tail_title, arrow.tail)
                } else {
                    ("ehead", &arrow.head_title, arrow.head)
                };
                label(title, kit::id(key));
                let names: Vec<&str> = END_NAMES.iter().map(|e| e.name).collect();
                let now = END_NAMES.iter().position(|e| e.end == end).unwrap_or(0);
                if let Some(i) = ui
                    .kit
                    .select(&list, under, kit::id(key), &names, now, title)
                {
                    let end: End = END_NAMES[i].end;
                    editor.run(if tail {
                        Command::SetTail(end)
                    } else {
                        Command::SetHead(end)
                    });
                }
            }
            Part::Auto => {
                if button(ui, r, "eauto", Button::new("Automatic path").tip(AUTO_TIP)) {
                    editor.run(Command::AutomaticPath);
                }
            }
            Part::Swap => {
                if button(ui, r, "eswap", Button::new("Swap direction")) {
                    editor.run(Command::SwapDirection);
                }
            }
            Part::Count => {
                let words = properties.many.as_deref().unwrap_or_default();
                kit::text(&list, r.min, words, BODY, palette.ink, width);
                kit::describe(&list, r, "count", Role::Paragraph, words);
            }
            Part::Aligns => {
                kit::describe(&list, r, "aligns", Role::Group, "Line up");
                let w = (width - 12.0) / 4.0;
                for (i, align) in Align::ALL.into_iter().enumerate() {
                    let at = Rect::from_min_size(
                        pos2(
                            left + (i % 4) as f32 * (w + 4.0),
                            r.top() + (i / 4) as f32 * 40.0,
                        ),
                        vec2(w, 36.0),
                    );
                    let mut b = Button::new("").name(align.title()).tip(align.title());
                    b.icon = Some(align.icon());
                    if button(ui, at, &format!("align{i}"), b) {
                        editor.run(Command::Align(align));
                    }
                }
            }
            Part::Swatches => swatches(ui, &list, editor, &properties, r),
            Part::Links => {
                if let Some(words) = &properties.links
                    && button(ui, r, "blinks", Button::new(words).tip(LINKS_TIP))
                {
                    ui.show_side(Some(Side::Outline));
                }
            }
            Part::Fly => {
                if properties.zoom_and_icon {
                    if button(ui, half(0), "fly", Button::new("Zoom in"))
                        && let Some(&n) = editor.store().selected().first()
                    {
                        editor.run(Command::FlyInto(n));
                    }
                    if button(ui, half(1), "bicon", Button::new("Icon")) {
                        editor.run(Command::PickIcon);
                    }
                }
            }
            Part::Dup => {
                if properties.duplicate_and_wrap {
                    if button(ui, half(0), "bdup", Button::new("Duplicate")) {
                        editor.run(Command::Duplicate);
                    }
                    if button(ui, half(1), "del", Button::new("Delete")) {
                        editor.run(Command::Delete);
                    }
                } else if button(ui, r, "del", Button::new("Delete")) {
                    editor.run(Command::Delete);
                }
            }
            Part::Wrap => {
                if button(ui, r, "bgroup", Button::new(properties.wrap_label)) {
                    editor.run(Command::Group);
                }
            }
        }
    }
    ui.kit.scrollbar(layer, inner, scroll, content);
}

fn swatches(ui: &mut Ui, layer: &Egui, editor: &mut Editor, properties: &Properties, r: Rect) {
    kit::describe(layer, r, "swatches", Role::Group, "Colour");
    let palette = ui.kit.palette;
    let dark = palette.dark;
    let step = (r.width() - 28.0) / COLORS.len() as f32;
    let all = iter::once(None).chain(COLORS.iter().map(|swatch| Some(swatch.color)));
    for (i, c) in all.enumerate() {
        let at = Rect::from_min_size(pos2(r.left() + step * i as f32, r.top()), vec2(28.0, 28.0));
        let key = kit::id("swatch").with(i);
        let response = ui.kit.control(layer, at, key, Reach::Press);
        let fill = match c.and_then(Pick::shades) {
            Some(s) => colour(Color::hex(if dark { s.fill_dark } else { s.fill_light })),
            None => palette.white,
        };
        let border = if response.hovered() {
            palette.ink
        } else {
            palette.dim
        };
        let painter = layer.painter();
        painter.circle(at.center(), 13.5, fill, Stroke::new(1.0, border));
        if properties.color == c || ui.kit.ringed(&response) {
            painter.circle_stroke(at.center(), 17.5, Stroke::new(3.0, palette.hot));
        }
        let name = c.map_or_else(
            || "Default colour".to_owned(),
            |c| format!("{c:?}").to_lowercase(),
        );
        let pressed = properties.color == c;
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, pressed, &name));
        let tip = if c.is_none() { "Default" } else { &name };
        ui.kit.title(&response, tip);
        if response.clicked() {
            editor.run(Command::SetColor(c));
        }
    }
}
