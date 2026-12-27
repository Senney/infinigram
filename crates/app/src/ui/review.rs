//! The bar of a suggestion that is waiting, above the tools.

use egui::accesskit::{Live, Role};
use egui::{CursorIcon, Id, Rect, Ui as Egui, WidgetInfo, pos2, vec2};
use infinigram_editor::{Command, Editor};

use super::Ui;
use super::kit::{self, Button, Face, Look, Reach, Scrolls, Shade, Type};

#[derive(Default, Debug)]
pub(crate) struct State {
    /// The list of changes is unfolded.
    open: bool,
}

const TITLE: Type = Type::new(Face::Bold, 16.0, 23.2);
const WHY: Type = Type::new(Face::Sans, 16.0, 23.2);
const LIST: Type = Type::new(Face::Sans, 15.0, 21.75);

pub(crate) fn show(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let Some(bar) = editor.review_bar() else {
        return;
    };
    let ctx = layer.ctx().clone();
    let screen = ctx.content_rect();
    let width = 560f32.min(screen.width() - 24.0);
    // Inside the border and the padding.
    let inner_w = width - 32.0;
    let palette = ui.kit.palette;
    let tall = |s: &str, font: Type, wrap: f32| {
        if s.is_empty() {
            0.0
        } else {
            kit::galley(layer, s, font, palette.ink, wrap).size().y
        }
    };
    let title_h = tall(&bar.title, TITLE, inner_w);
    let why_h = tall(&bar.why, WHY, inner_w);
    let lines: Vec<f32> = if ui.review.open {
        bar.lines
            .iter()
            .map(|l| tall(l, LIST, inner_w - 24.0))
            .collect()
    } else {
        Vec::new()
    };
    let list_h = if ui.review.open {
        6.0 + lines.iter().sum::<f32>()
    } else {
        0.0
    };
    let details = LIST.line + list_h;
    let content = 12.0 + title_h + why_h + 8.0 + details + 8.0 + 40.0 + 12.0;
    let height = (content + 4.0).min(screen.height() * 0.45);
    let outer = Rect::from_min_size(
        pos2(
            screen.center().x - width / 2.0,
            screen.bottom() - 76.0 - height,
        ),
        vec2(width, height),
    );
    // As today, flying leaves room for the bar as it first shows, with the list closed.
    editor.set_review_height(f64::from(content - list_h + 4.0));
    ui.kit.panel(layer, outer, 8, "review", Shade::Cast);
    kit::boxed(layer.painter(), outer, 8, palette.panel, palette.ink, 2.0);
    kit::describe(
        layer,
        outer,
        "review-node",
        Role::Region,
        "Suggested changes",
    );

    let inner = outer.shrink(2.0);
    let scroll = Id::unique("ig-review");
    let (list, offset) = ui.kit.scroll(layer, inner, scroll, content, Scrolls::Panel);
    let left = outer.left() + 16.0;
    let mut y = outer.top() + 14.0 - offset;
    kit::text(
        &list,
        pos2(left, y),
        &bar.title,
        TITLE,
        palette.ink,
        inner_w,
    );
    kit::text(
        &list,
        pos2(left, y + title_h),
        &bar.why,
        WHY,
        palette.ink,
        inner_w,
    );
    let said = Rect::from_min_size(pos2(left, y), vec2(inner_w, title_h + why_h));
    let words = format!("{} {}", bar.title, bar.why);
    let status = kit::describe(&list, said, "rtext", Role::Status, &words);
    ctx.accesskit_node_builder(status, |n| n.set_live(Live::Polite));
    y += title_h + why_h + 8.0;

    let count_w = kit::width(&list, &bar.count, LIST);
    let summary = Rect::from_min_size(pos2(left, y), vec2(count_w + 16.0, LIST.line));
    let response = ui
        .kit
        .control(&list, summary, kit::id("rcount"), Reach::Press);
    ui.kit.follow(&ctx, scroll, inner, &response);
    kit::triangle(
        list.painter(),
        pos2(left + 5.0, summary.center().y),
        10.0,
        ui.review.open,
        palette.dim,
    );
    kit::text(
        &list,
        pos2(left + 16.0, y),
        &bar.count,
        LIST,
        palette.dim,
        f32::INFINITY,
    );
    if ui.kit.ringed(&response) {
        kit::ring(list.painter(), summary, 3, palette.hot);
    }
    let open = ui.review.open;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &bar.count));
    ctx.accesskit_node_builder(response.id, |n| n.set_expanded(open));
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        ui.review.open = !open;
        ctx.request_repaint();
    }
    y += LIST.line;
    if open {
        y += 6.0;
        for (i, (line, h)) in bar.lines.iter().zip(&lines).enumerate() {
            let r = Rect::from_min_size(pos2(left, y), vec2(inner_w, *h));
            y = r.bottom();
            if r.bottom() < inner.top() || r.top() > inner.bottom() {
                continue;
            }
            // The number ends a space before the words, in the figures of a list.
            let mark = format!("{}.", i + 1);
            let width = mark.len() as f32 * LIST.size * 1300.0 / 2048.0;
            let middle = pos2(left + 20.0 - width / 2.0, r.top() + LIST.line / 2.0);
            kit::tabular(&list, middle, &mark, LIST, palette.ink);
            kit::text(
                &list,
                r.min + vec2(24.0, 0.0),
                line,
                LIST,
                palette.ink,
                inner_w - 24.0,
            );
            kit::describe(&list, r, &format!("rline{i}"), Role::ListItem, line);
        }
    }
    y += 8.0;

    let mut buttons = vec![(
        "rshow",
        if bar.shown { "Hide" } else { "Show" },
        if bar.shown {
            Command::HideSuggestion
        } else {
            Command::ShowSuggestion
        },
    )];
    if bar.next {
        buttons.push(("rnext", "Next change", Command::NextChange));
    }
    buttons.push(("rno", "Reject", Command::Reject));
    buttons.push(("ryes", "Accept", Command::Accept));
    let n = buttons.len() as f32;
    let w = (inner_w - 8.0 * (n - 1.0)) / n;
    for (i, (key, words, command)) in buttons.into_iter().enumerate() {
        let at = Rect::from_min_size(pos2(left + i as f32 * (w + 8.0), y), vec2(w, 40.0));
        let look = if key == "ryes" { Look::Go } else { Look::Plain };
        let response = ui
            .kit
            .button(&list, at, kit::id(key), Button::new(words).look(look));
        ui.kit.follow(&ctx, scroll, inner, &response);
        if response.clicked() {
            editor.run(command);
            ctx.request_repaint();
        }
    }
    ui.kit.scrollbar(layer, inner, scroll, content);
}
