//! The outline of the diagram and, under it, the links of the selected box.

use egui::accesskit::Role;
use egui::{Color32, Context, Id, Key, Rect, Sense, Ui as Egui, WidgetInfo, pos2, vec2};
use infinigram_core::links::Way;
use infinigram_editor::{Command, Editor, LinkList, LinkRow, OutlineRow};
use std::fmt::Debug;
use std::hash::Hash;

use super::Ui;
use super::kit::{self, Face, Reach, Scrolls, Shade, Type};

#[derive(Default)]
pub(crate) struct State {
    follow: bool,
    /// Whose links show, to start a new list from its top.
    links_of: String,
}

impl State {
    /// A link was followed: bring the box it led to into view.
    pub fn follow(&mut self) {
        self.follow = true;
    }

    /// The outline was opened.
    pub fn opened(&mut self) {
        self.links_of.clear();
    }
}

const NAME: Type = Type::new(Face::Sans, 15.0, 21.75);
const HERE: Type = Type::new(Face::Bold, 15.0, 21.75);
const KIND: Type = Type::new(Face::Sans, 13.0, 18.85);
const NOTE: Type = Type::new(Face::Sans, 14.0, 20.3);
const ABOUT: Type = Type::new(Face::Sans, 13.0, 16.25);
const ROW: Type = Type::new(Face::Sans, 15.0, 18.75);
const WAY: Type = Type::new(Face::Bold, 14.0, 20.3);

fn row_id(n: impl Hash + Debug) -> Id {
    Id::unique(("ig-row", n))
}

pub(crate) fn show(ui: &mut Ui, g: &Egui, ed: &mut Editor) {
    let ctx = g.ctx().clone();
    let outer = super::shapes::side(ctx.content_rect());
    ui.kit.panel(g, outer, 8, "outline", Shade::Flat);
    kit::describe(g, outer, "outline-node", Role::Complementary, "Outline");
    let inner = outer.shrink(11.0);
    let mut view = inner;

    let links = ed.links();
    if let Some(links) = &links {
        let height = links_height(g, links, inner.width());
        let shown = height.min((inner.height() * 0.5).floor());
        let area = Rect::from_min_max(pos2(inner.left(), inner.bottom() - shown), inner.max);
        view.max.y = area.top() - 8.0;
        list_links(ui, g, ed, links, area, height);
    } else {
        ui.outline.links_of.clear();
    }
    rows(ui, g, ed, view);
}

/// Where each row of the list starts, and how tall it is.
struct Line {
    y: f32,
    h: f32,
}

fn rows(ui: &mut Ui, g: &Egui, ed: &mut Editor, view: Rect) {
    let ctx = g.ctx().clone();
    let outline = ed.outline();
    let mut y = 0.0;
    let lines: Vec<Line> = outline
        .rows
        .iter()
        .map(|row| {
            let h = match row {
                OutlineRow::Box { .. } => 30.0,
                OutlineRow::More { text, .. } => {
                    8.0 + kit::galley(g, text, NOTE, ui.kit.pal.dim, view.width() - 16.0)
                        .size()
                        .y
                }
            };
            let line = Line { y, h };
            y += h;
            line
        })
        .collect();
    let height = y;
    let scroll = Id::unique("ig-rows");
    let place = |i: usize, offset: f32| {
        Rect::from_min_size(
            pos2(view.left(), view.top() + lines[i].y - offset),
            vec2(view.width(), lines[i].h),
        )
    };

    // The arrow keys go through the tree.
    let focused = ctx.memory(|m| m.focused());
    let at = focused.and_then(|f| {
        outline
            .rows
            .iter()
            .position(|r| matches!(r, OutlineRow::Box { n, .. } if row_id(n) == f))
    });
    let mut toggled = None;
    if let Some(at) = at
        && let OutlineRow::Box { n, depth, open, .. } = &outline.rows[at]
    {
        let is_box = |r: &&OutlineRow| matches!(r, OutlineRow::Box { .. });
        let mut to = None;
        if kit::key(&ctx, Key::ArrowDown) {
            to = (at + 1..outline.rows.len()).find(|&i| is_box(&&outline.rows[i]));
        }
        if kit::key(&ctx, Key::ArrowUp) {
            to = (0..at).rev().find(|&i| is_box(&&outline.rows[i]));
        }
        if kit::key(&ctx, Key::Home) {
            to = Some(0);
        }
        if kit::key(&ctx, Key::End) {
            to = (0..outline.rows.len())
                .rev()
                .find(|&i| is_box(&&outline.rows[i]));
        }
        if kit::key(&ctx, Key::ArrowRight) {
            match open {
                Some(false) => toggled = Some(*n),
                Some(true) => to = Some(at + 1),
                None => {}
            }
        }
        if kit::key(&ctx, Key::ArrowLeft) {
            if *open == Some(true) {
                toggled = Some(*n);
            } else {
                to = (0..at).rev().find(
                    |&i| matches!(&outline.rows[i], OutlineRow::Box { depth: d, .. } if d < depth),
                );
            }
        }
        if let Some(to) = to
            && let Some(OutlineRow::Box { n, .. }) = outline.rows.get(to)
        {
            ui.kit.focus_next = Some(row_id(n));
            ui.kit.reveal(&ctx, scroll, view, place(to, 0.0));
            // `reveal` works from where the list is now.
            let offset = offset_of(&ctx, scroll);
            ui.kit.reveal(&ctx, scroll, view, place(to, offset));
        }
    }
    if ui.outline.follow {
        ui.outline.follow = false;
        if let Some(i) = outline
            .rows
            .iter()
            .position(|r| matches!(r, OutlineRow::Box { selected: true, .. }))
        {
            let offset = offset_of(&ctx, scroll);
            ui.kit.reveal(&ctx, scroll, view, place(i, offset));
        }
    }

    let (list, offset) = ui.kit.scroll(g, view, scroll, height, Scrolls::Panel);
    kit::describe(&list, view, "rows-node", Role::Tree, "Outline");
    let pal = ui.kit.pal;
    let first = lines.partition_point(|l| l.y + l.h < offset - 60.0);
    for (i, row) in outline.rows.iter().enumerate().skip(first) {
        if lines[i].y > offset + view.height() + 60.0 {
            break;
        }
        let r = place(i, offset);
        match row {
            OutlineRow::More { text, .. } => {
                kit::text(
                    &list,
                    r.min + vec2(8.0, 4.0),
                    text,
                    NOTE,
                    pal.dim,
                    r.width() - 16.0,
                );
                kit::describe(&list, r, text, Role::Paragraph, text);
            }
            OutlineRow::Box {
                n,
                depth,
                name,
                kind,
                open,
                selected,
                current,
            } => {
                let indent = (*depth).min(9) as f32 * 14.0;
                let over = list.rect_contains_pointer(r);
                if *selected {
                    list.painter().rect_filled(r, 5, pal.ink);
                } else if over {
                    list.painter().rect_filled(r, 5, pal.bg);
                }
                let ink = if *selected { pal.bg } else { pal.ink };
                let twist = Rect::from_min_size(r.min + vec2(indent, 0.0), vec2(24.0, 30.0));
                if let Some(open) = open {
                    let res = list.interact(twist, row_id(n).with("twist"), Sense::CLICK);
                    kit::triangle(
                        list.painter(),
                        twist.center(),
                        7.5,
                        *open,
                        ink.gamma_multiply(0.65),
                    );
                    let label = format!("{} {name}", if *open { "Close" } else { "Open" });
                    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
                    if res.clicked() {
                        toggled = Some(*n);
                    }
                }
                let button = Rect::from_min_max(pos2(twist.right(), r.top()), r.max);
                let key = row_id(n);
                let res = ui.kit.control(&list, button, key, Reach::Arrows);
                ui.kit.follow(&ctx, scroll, view, &res);
                let room = button.width() - 6.0;
                let ty = if *current { HERE } else { NAME };
                let small = ink.gamma_multiply(0.65);
                let text_y = r.center().y - ty.line / 2.0;
                let full = kit::width(&list, name, ty);
                let g_name = kit::elided(&list, name, ty, ink, room);
                list.painter()
                    .galley(pos2(button.left(), text_y), g_name, ink);
                let left = room - full - 7.0;
                if left > 8.0 {
                    // The row where the view is is bold, kind and all.
                    let face = if *current { Face::Bold } else { KIND.face };
                    let kind_type = Type::new(face, KIND.size, KIND.line);
                    let g_kind = kit::elided(&list, kind, kind_type, small, left);
                    // On the same baseline as the name.
                    list.painter().galley(
                        pos2(button.left() + full + 7.0, text_y + 2.0),
                        g_kind,
                        small,
                    );
                }
                if ui.kit.ringed(&res) {
                    kit::ring(list.painter(), button.shrink(5.0), 4, pal.hot);
                }
                res.widget_info(|| {
                    WidgetInfo::selected(Role::Button, true, *selected, format!("{name} {kind}"))
                });
                let (level, open, selected) = (*depth + 1, *open, *selected);
                ctx.accesskit_node_builder(res.id, |node| {
                    node.set_role(Role::TreeItem);
                    node.set_level(level);
                    node.set_selected(selected);
                    if let Some(open) = open {
                        node.set_expanded(open);
                    }
                });
                ui.kit.title(&res, name);
                if res.double_clicked() {
                    ed.go_to(*n);
                    ed.run(Command::Rename);
                    ui.surrender = false;
                } else if res.clicked() {
                    ed.go_to(*n);
                    ui.surrender = true;
                    ctx.request_repaint();
                }
            }
        }
    }
    ui.kit.scrollbar(g, view, scroll, height);
    if let Some(n) = toggled {
        ed.toggle_row(n);
        ctx.request_repaint();
    }
}

fn offset_of(ctx: &Context, list: Id) -> f32 {
    kit::scrolled(ctx, list)
}

/// The parts of the list of links, one under the other.
enum Part<'links> {
    Title(&'links str),
    Way(&'links str, Way),
    Link(&'links LinkRow),
    Note(&'links str),
}

/// A part of the list, with the room above it and its height.
struct Placed<'links> {
    above: f32,
    height: f32,
    part: Part<'links>,
}

/// The parts, each with its room.
fn parts<'links>(g: &Egui, links: &'links LinkList, width: f32) -> Vec<Placed<'links>> {
    let tall = |s: &str, ty: Type, wrap: f32| kit::galley(g, s, ty, Color32::WHITE, wrap).size().y;
    let bold = Type::new(Face::Bold, 15.0, 21.75);
    let placed = |above, height, part| Placed {
        above,
        height,
        part,
    };
    let mut out = vec![placed(
        0.0,
        tall(&links.title, bold, width - 8.0),
        Part::Title(&links.title),
    )];
    let mut margin = 0.0;
    for group in &links.groups {
        out.push(placed(
            8.0_f32.max(margin),
            20.3,
            Part::Way(&group.title, group.way),
        ));
        for (i, row) in group.rows.iter().enumerate() {
            let w = width - 16.0;
            let mut h = tall(&row.name, ROW, w);
            if !row.about.is_empty() {
                h += tall(&row.about, ABOUT, w);
            }
            let above = if i == 0 { 2.0 } else { 0.0 };
            out.push(placed(above, (h + 10.0).max(34.0), Part::Link(row)));
        }
        margin = 0.0;
        if let Some(more) = &group.more {
            out.push(placed(4.0, tall(more, NOTE, width - 8.0), Part::Note(more)));
            margin = 4.0;
        }
    }
    if let Some(none) = &links.none {
        out.push(placed(4.0, tall(none, NOTE, width - 8.0), Part::Note(none)));
    }
    out
}

/// The line, the space under it, and everything in the list.
fn links_height(g: &Egui, links: &LinkList, width: f32) -> f32 {
    9.0 + parts(g, links, width)
        .iter()
        .map(|p| p.above + p.height)
        .sum::<f32>()
}

fn list_links(ui: &mut Ui, g: &Egui, ed: &mut Editor, links: &LinkList, area: Rect, height: f32) {
    let ctx = g.ctx().clone();
    let scroll = Id::unique("ig-links");
    if ui.outline.links_of != links.title {
        ui.outline.links_of.clone_from(&links.title);
        ui.kit.rewind(&ctx, scroll);
    }
    let pal = ui.kit.pal;
    g.painter().rect_filled(
        Rect::from_min_size(area.min, vec2(area.width(), 1.0)),
        0,
        pal.line,
    );
    let view = Rect::from_min_max(area.min + vec2(0.0, 9.0), area.max);
    let (list, offset) = ui.kit.scroll(g, view, scroll, height - 9.0, Scrolls::Panel);
    kit::describe(&list, view, "links-node", Role::Group, "Links");
    let mut y = view.top() - offset;
    let mut ids = Vec::new();
    let mut followed = None;
    for placed in parts(g, links, area.width()) {
        let Placed {
            above,
            height: h,
            part,
        } = placed;
        let r = Rect::from_min_size(pos2(view.left(), y + above), vec2(view.width(), h));
        y = r.bottom();
        if r.bottom() < view.top() - 60.0 || r.top() > view.bottom() + 60.0 {
            continue;
        }
        match part {
            Part::Title(title) => {
                let bold = Type::new(Face::Bold, 15.0, 21.75);
                kit::text(
                    &list,
                    r.min + vec2(4.0, 0.0),
                    title,
                    bold,
                    pal.ink,
                    r.width() - 8.0,
                );
                kit::describe(&list, r, "links-title", Role::Heading, title);
            }
            Part::Way(title, way) => {
                let colour = if way == Way::In { pal.inward } else { pal.hot };
                list.painter().rect_filled(
                    Rect::from_min_size(pos2(r.left() + 4.0, r.center().y - 1.5), vec2(18.0, 3.0)),
                    0,
                    colour,
                );
                kit::text(
                    &list,
                    r.min + vec2(29.0, 0.0),
                    title,
                    WAY,
                    pal.ink,
                    f32::INFINITY,
                );
                kit::describe(&list, r, title, Role::Heading, title);
            }
            Part::Note(words) => {
                kit::text(
                    &list,
                    r.min + vec2(4.0, 0.0),
                    words,
                    NOTE,
                    pal.dim,
                    r.width() - 8.0,
                );
                kit::describe(&list, r, words, Role::Paragraph, words);
            }
            Part::Link(row) => {
                let key = kit::id("link").with(ids.len());
                ids.push(key);
                let res = ui.kit.control(&list, r, key, Reach::Arrows);
                ui.kit.follow(&ctx, scroll, view, &res);
                if res.hovered() {
                    list.painter().rect_filled(r, 6, pal.bg);
                }
                let w = r.width() - 16.0;
                let at = r.min + vec2(8.0, 5.0);
                let used = kit::text(&list, at, &row.name, ROW, pal.ink, w).y;
                if !row.about.is_empty() {
                    kit::text(&list, at + vec2(0.0, used), &row.about, ABOUT, pal.dim, w);
                }
                if ui.kit.ringed(&res) {
                    kit::ring(list.painter(), r.shrink(5.0), 4, pal.hot);
                }
                res.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, format!("{} {}", row.name, row.about))
                });
                ui.kit.title(&res, &row.path);
                if res.clicked() {
                    followed = Some((row.other, res.has_focus()));
                }
            }
        }
    }
    ui.kit.scrollbar(g, view, scroll, height - 9.0);
    ui.kit.walk(&ctx, &ids);
    if let Some((other, held)) = followed {
        ed.stop();
        ed.follow_link(other);
        if held {
            // The list is now that of the other box; its first link takes over the keyboard.
            ui.kit.focus_next = Some(kit::id("link").with(0usize));
        }
        ctx.request_repaint();
    }
}
