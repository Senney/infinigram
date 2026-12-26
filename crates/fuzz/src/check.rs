//! What has to be true of every picture, whatever is in it.

use std::cell::OnceCell;
use std::error::Error;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Once};
use std::{fmt, panic, thread};

use infinigram_core::model::{BoxId, BoxPatch, Diagram, EdgeId, Op, UNIT};
use infinigram_core::shapes;
use infinigram_draw::svg::SvgSurface;
use infinigram_gpu::{Canvas, Image, Offscreen, Pace};
use infinigram_scene::{
    Flight, Layout, Mark, Marks, Motion, Painter, Positions, Style, Theme, View,
};
use resvg::{tiny_skia, usvg};

use crate::call::{self, Call, FACES, Form, Notes, Paint, Step};
use crate::case::{Act, Case};
use crate::look;

/// What went wrong with a case.
pub struct Failure {
    /// The rule that was broken. A case keeps failing in the same way if this stays the same.
    pub rule: String,
    /// The details, for a person.
    pub why: String,
    /// The two pictures that should have been alike.
    pub pair: Option<Box<[Image; 2]>>,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "broke \"{}\": {}", self.rule, self.why)
    }
}

impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Error for Failure {}

type Checked = Result<(), Failure>;

fn failed<T>(rule: impl Into<String>, why: impl Into<String>) -> Result<T, Failure> {
    Err(Failure {
        rule: rule.into(),
        why: why.into(),
        pair: None,
    })
}

/// As much stack as a main thread has, as deep diagrams are walked on it.
const CASE_STACK: usize = 8 << 20;

/// Where a panic came from, and what it said.
struct Panicked {
    at: String,
    why: String,
}

thread_local! {
    /// Set on a thread that runs a case: where its panics are noted, instead of being printed.
    static NOTES: OnceCell<Sender<Panicked>> = const { OnceCell::new() };
}

/// Makes panics on the threads that run cases be noted, and leaves all others as they were.
fn watch_panics() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            NOTES.with(|notes| match notes.get() {
                Some(notes) => {
                    let at = info
                        .location()
                        .map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
                    // The receiver is only gone once the case is over.
                    let _ = notes.send(Panicked {
                        at,
                        why: info.to_string(),
                    });
                }
                None => before(info),
            });
        }));
    });
}

/// Tries a case. The first rule it breaks comes back.
///
/// # Errors
/// The rule that the case broke.
///
/// # Panics
/// When no thread can be started.
pub fn check(case: &Case) -> Checked {
    watched(|| run(case))
}

/// Runs a case on a thread of its own, so that one that panics is found and the next can still be tried.
fn watched(run: impl FnOnce() -> Checked + Send) -> Checked {
    watch_panics();
    let (note, noted) = mpsc::channel();
    let done = thread::scope(|scope| {
        thread::Builder::new()
            .name("case".into())
            .stack_size(CASE_STACK)
            .spawn_scoped(scope, move || {
                NOTES.with(|notes| notes.set(note).expect("a new thread has none yet"));
                run()
            })
            .expect("a thread for the case")
            .join()
    });
    done.unwrap_or_else(|_| {
        let last = noted.try_iter().last();
        let (at, why) = last.map_or_else(Default::default, |p| (p.at, p.why));
        failed(format!("no panic, {at}"), why)
    })
}

fn run(case: &Case) -> Checked {
    match case {
        Case::Drawing { w, h, scale, calls } => drawing(*w, *h, *scale, calls),
        Case::Scene {
            w,
            h,
            scale,
            dark,
            diagram,
            steps,
        } => match Diagram::from_json(&diagram.to_string()) {
            Ok(diagram) => scene(diagram, *w, *h, *scale, *dark, steps),
            // Refusing a file is fine.
            Err(_) => Ok(()),
        },
    }
}

/// What a drawing looks like, or a scene after its steps, for a person.
#[must_use]
pub fn picture(case: &Case) -> Option<Image> {
    let (w, h, scale, dark, diagram, steps) = match case {
        Case::Drawing { w, h, scale, calls } => {
            return draw(&mut open(), *w, *h, *scale, calls).ok();
        }
        Case::Scene {
            w,
            h,
            scale,
            dark,
            diagram,
            steps,
        } => (w, h, scale, dark, diagram, steps),
    };
    let diagram = Diagram::from_json(&diagram.to_string()).ok()?;
    let mut watcher = Watcher::new(diagram, *w, *h, *dark);
    for step in steps {
        watcher.act(step);
    }
    let (w, h) = (watcher.view.w, watcher.view.h);
    let view = View::at(w, h, watcher.view.camera);
    let calls = watcher.paint(&view, &mut Painter::default());
    draw(&mut watcher.screen, w, h, *scale, &calls).ok()
}

fn open() -> Offscreen {
    Offscreen::shared().expect("a graphics adapter, if only a software one")
}

fn draw(on: &mut Offscreen, w: f64, h: f64, scale: f64, calls: &[Call]) -> Result<Image, Failure> {
    match on.render(w, h, scale, |c| call::replay(calls, c)) {
        Ok(image) => Ok(image),
        Err(e) => failed("a picture can be made", e.to_string()),
    }
}

// ---------- pictures ----------

/// How far a channel may be off before it counts, of 255.
const OFF: i32 = 70;
/// How many pixels may be off.
const FEW: usize = 8;

fn same_look(rule: &str, a: &Image, b: &Image, few: usize) -> Checked {
    let look::Strangers {
        count: n,
        middle: at,
    } = look::strangers(a, b, OFF);
    if n > few {
        return Err(Failure {
            rule: rule.into(),
            why: format!("{n} pixels differ, around {at:?}"),
            pair: Some(Box::new([a.clone(), b.clone()])),
        });
    }
    Ok(())
}

fn drawing(w: f64, h: f64, scale: f64, calls: &[Call]) -> Checked {
    if !(1.0..=2000.0).contains(&w) || !(1.0..=2000.0).contains(&h) || !(0.5..=3.0).contains(&scale)
    {
        return Ok(());
    }
    let mut screen = open();
    // Paths start with a place, and each piece goes on from there, as the scene makes them.
    let whole = calls.iter().all(|c| match c {
        Call::Shape {
            form: Form::Path(steps),
            ..
        } => {
            matches!(steps.first(), Some(Step::Move(_) | Step::Arc(..)))
                && steps[1..].iter().all(|s| !matches!(s, Step::Move(_)))
        }
        _ => true,
    });
    if !whole {
        return Ok(());
    }
    let one = draw(&mut screen, w, h, scale, calls)?;
    pictures_agree(&mut screen, w, h, scale, calls, &one)
}

/// The same calls drawn in other ways have to look alike.
fn pictures_agree(
    screen: &mut Offscreen,
    w: f64,
    h: f64,
    scale: f64,
    calls: &[Call],
    one: &Image,
) -> Checked {
    // Slivers of a window have nothing to compare.
    if w < 40.0 || h < 40.0 {
        return Ok(());
    }
    let again = draw(screen, w, h, scale, calls)?;
    if again.rgba != one.rgba {
        return failed("drawing twice gives the same", "");
    }
    // Small letters are too fine to compare pixel by pixel, so each text is looked at by itself.
    let (words, mut calls): (Vec<Call>, Vec<Call>) = calls
        .iter()
        .filter(|c| !odd(c))
        .cloned()
        .partition(|c| matches!(c, Call::Text { .. }));
    // Thin lines on top of each other add up to more or less, depending on where in a pixel they fall.
    for c in &mut calls {
        if let Call::Shape { pen: Some(pen), .. } = c {
            pen.width = pen.width.max(2.0 / scale);
        }
    }
    let ways = three_ways(screen, w, h, scale, &calls)?;
    let [still, small, moving] = &ways;
    same_look("small and large look alike", still, small, FEW)?;
    // While moving, icons are scaled from kept ones, which is allowed to look a little different.
    same_look("moving and still look alike", still, moving, 30)?;
    // Another renderer altogether. Not for text: it places and thickens letters in its own way.
    let calls = for_the_other(&calls);
    let ours = draw(screen, w, h, scale, &calls)?;
    let theirs = other_renderer(screen, w, h, &calls, ours.width, ours.height)?;
    same_look(
        "as another renderer draws the exported SVG",
        &ours,
        &theirs,
        FEW,
    )?;
    for word in words.iter().take(12) {
        text_agrees(screen, w, h, scale, word)?;
    }
    Ok(())
}

/// Whether a line is thicker than what it goes around, or its gaps are thinner than its ends. Every renderer makes
/// something else of those, and the app draws none.
fn odd(call: &Call) -> bool {
    let Call::Shape { form, pen, .. } = call else {
        return false;
    };
    let wide = pen.as_ref().map_or(0.0, |p| p.width);
    let round = pen.as_ref().is_some_and(|p| p.round);
    // The radius at the pointed ends of an ellipse.
    let tight = |r: &[f64; 2]| {
        let (least, most) = (r[0].min(r[1]), r[0].max(r[1]));
        least < 1.0 || least * least / most < wide
    };
    let bent = match form {
        Form::Rect(_) => false,
        Form::Round(r, _) => r[2].min(r[3]) < wide,
        Form::Ellipse(_, r) => tight(r),
        Form::Path(steps) => {
            let short = |s: &[Step]| match s {
                [Step::Move(a) | Step::Line(a), Step::Line(b)] => {
                    !round && (a[0] - b[0]).hypot(a[1] - b[1]) < wide
                }
                _ => false,
            };
            // Nearly straight back, where renderers cut the corner off at different lengths.
            let back = |s: &[Step]| match s {
                [Step::Move(a) | Step::Line(a), Step::Line(b), Step::Line(c)] => {
                    let (p, q) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                    let far = p[0].hypot(p[1]) * q[0].hypot(q[1]);
                    !round && p[0] * q[0] + p[1] * q[1] < -0.95 * far
                }
                _ => false,
            };
            steps.windows(2).any(short)
                || steps.windows(3).any(back)
                || steps
                    .iter()
                    .any(|s| matches!(s, Step::Arc(_, r, ..) if tight(r)))
        }
    };
    let dash = pen.as_ref().and_then(|p| p.dash);
    let close = dash
        .is_some_and(|diagram| diagram[0].min(diagram[1]) < if round { wide * 1.5 } else { 1.0 });
    bent || close
}

/// Leaves out what the other renderer does in its own way: what is thinner than a pixel, and enlarging coarse pictures.
fn for_the_other(calls: &[Call]) -> Vec<Call> {
    let mut calls = calls.to_vec();
    calls.retain(|c| match c {
        Call::Picture { src, at, .. } => {
            !src.starts_with("data:image/png") && at[2].min(at[3]) >= 3.0
        }
        Call::Shape {
            form: Form::Rect(r) | Form::Round(r, _),
            ..
        } => r[2].min(r[3]) >= 1.0,
        _ => true,
    });
    // Round corners are a hair longer for one than for the other, and dashes shift by as much.
    for c in &mut calls {
        if let Call::Shape {
            pen: Some(pen),
            form,
            ..
        } = c
            && !matches!(form, Form::Rect(_))
        {
            pen.dash = None;
        }
    }
    calls
}

/// Drawn once at rest, once three times as large and made smaller, and once as while the view moves. The large one
/// takes other ways through the code: outlines and triangles instead of kept pixels.
fn three_ways(
    screen: &mut Offscreen,
    w: f64,
    h: f64,
    scale: f64,
    calls: &[Call],
) -> Result<[Image; 3], Failure> {
    let still = draw(screen, w, h, scale, calls)?;
    let (pw, ph) = (f64::from(still.width), f64::from(still.height));
    let large = draw(screen, pw / scale, ph / scale, scale * 3.0, calls)?;
    screen.canvas.begin(w, h, scale, Pace::Moving);
    call::replay(calls, &mut screen.canvas);
    screen.canvas.finish();
    match screen.read_back() {
        Ok(moving) => Ok([still, look::shrunk(&large, 3), moving]),
        Err(e) => failed("a picture can be made", e.to_string()),
    }
}

/// One text has the same amount of ink in the same place, however it is drawn.
fn text_agrees(screen: &mut Offscreen, w: f64, h: f64, scale: f64, word: &Call) -> Checked {
    let mut word = word.clone();
    let Call::Text {
        paint,
        px,
        text,
        at,
        ..
    } = &mut word
    else {
        return Ok(());
    };
    *paint = Paint {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 1.0,
    };
    // In the middle, so that the edge of the window does not cut it.
    *at = [w / 2.0 + at[0].fract(), h / 2.0 + at[1].fract()];
    let (px, text) = (*px * scale, text.clone());
    if px < 8.0 {
        return Ok(());
    }
    let ways = three_ways(screen, w, h, scale, &[word])?;
    let looks = ways.each_ref().map(ink);
    let still = looks[0];
    for (other, name) in looks[1..]
        .iter()
        .zip(["small and large", "moving and still"])
    {
        let near = 2.0 + px * 0.04;
        let edges = still
            .edges
            .iter()
            .zip(other.edges)
            .all(|(a, b)| (a - b).abs() <= near);
        let enough =
            (still.amount - other.amount).abs() <= 0.2 * still.amount.max(other.amount) + px * 4.0;
        if !edges || !enough {
            return failed(
                format!("{name} text look alike"),
                format!("{text:?} at {px}: ink and edges {still:?} and {other:?}"),
            );
        }
    }
    Ok(())
}

/// How much of a picture is painted.
#[derive(Clone, Copy, Debug)]
struct Ink {
    /// In whole pixels.
    amount: f64,
    /// Left, top, right and bottom.
    edges: [f64; 4],
}

fn ink(p: &Image) -> Ink {
    let (mut sum, mut at) = (0.0, [f64::MAX, f64::MAX, 0.0, 0.0]);
    for (i, c) in p.rgba.as_chunks::<4>().0.iter().enumerate() {
        sum += f64::from(c[3]) / 255.0;
        if c[3] > 60 {
            let (x, y) = (i as u32 % p.width, i as u32 / p.width);
            let (x, y) = (f64::from(x), f64::from(y));
            at = [at[0].min(x), at[1].min(y), at[2].max(x), at[3].max(y)];
        }
    }
    Ink {
        amount: sum,
        edges: if at[0] > at[2] { [0.0; 4] } else { at },
    }
}

fn svg_of(measure: &mut Canvas, w: f64, h: f64, calls: &[Call]) -> String {
    let sizes: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            Call::Picture { id, src, .. } => {
                use infinigram_draw::Surface as _;
                Some((id.clone(), measure.picture_size(id, src)?))
            }
            _ => None,
        })
        .collect();
    let mut svg = SvgSurface::new(w, h, measure);
    for (id, size) in sizes {
        svg.set_picture_size(id, size);
    }
    call::replay(calls, &mut svg);
    svg.into_svg("")
}

/// It moves what is just outside its picture onto the edge, so it gets some room around.
const ROOM: u32 = 2;

fn other_renderer(
    screen: &mut Offscreen,
    w: f64,
    h: f64,
    calls: &[Call],
    pw: u32,
    ph: u32,
) -> Result<Image, Failure> {
    // The scene never stretches a picture and has no very sharp corners, but made-up drawings do.
    let svg = svg_of(&mut screen.canvas, w, h, calls)
        .replace("<image ", "<image preserveAspectRatio=\"none\" ")
        .replacen("<svg ", "<svg stroke-miterlimit=\"10\" ", 1);
    let tree =
        match usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()) {
            Ok(tree) => tree,
            Err(e) => return failed("the exported SVG can be read", e.to_string()),
        };
    let (wide, high) = (pw + ROOM * 2, ph + ROOM * 2);
    let mut to = tiny_skia::Pixmap::new(wide, high).expect("a size above zero");
    let fit =
        tiny_skia::Transform::from_scale((f64::from(pw) / w) as f32, (f64::from(ph) / h) as f32)
            .post_translate(ROOM as f32, ROOM as f32);
    resvg::render(&tree, fit, &mut to.as_mut());
    let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
    let rows = to.pixels().chunks(wide as usize);
    for row in rows.skip(ROOM as usize).take(ph as usize) {
        for p in &row[ROOM as usize..(ROOM + pw) as usize] {
            let c = p.demultiply();
            rgba.extend([c.red(), c.green(), c.blue(), c.alpha()]);
        }
    }
    Ok(Image {
        width: pw,
        height: ph,
        rgba,
    })
}

// ---------- scenes ----------

/// Beyond this, single precision is more than a sixteenth of a pixel off.
const FAR: f64 = 1e6;

/// Whether a call is so plainly off to one side of the window that it does not matter how exactly it is placed.
fn unseen(call: &Call) -> bool {
    let points: Vec<[f64; 2]> = match call {
        Call::Text { at, .. } => vec![*at],
        Call::Shape {
            form: Form::Path(steps),
            ..
        } => steps
            .iter()
            .flat_map(|s| match *s {
                Step::Move(p) | Step::Line(p) => vec![p],
                Step::Quad(c, p) | Step::Corner(c, p, _) => vec![c, p],
                Step::Arc(c, r, ..) => vec![[c[0] - r[0], c[1] - r[1]], [c[0] + r[0], c[1] + r[1]]],
                Step::Close => vec![],
            })
            .collect(),
        _ => return false,
    };
    [0, 1]
        .iter()
        .any(|&i| points.iter().all(|p| p[i] < -1e5) || points.iter().all(|p| p[i] > 1e5))
}

fn sound(calls: &[Call], far: f64) -> Checked {
    let mut deep = 0;
    for call in calls {
        let mut bad = None;
        let far = if unseen(call) { f64::INFINITY } else { far };
        call::numbers(call, |what, v| {
            let good = match what {
                "alpha" => (0.0..=1.0).contains(&v),
                "size" => v >= 0.0 && v.is_finite(),
                _ => v.is_finite(),
            };
            if !good {
                bad = Some(format!("{what} {v}"));
            } else if v.abs() > far && bad.is_none() {
                bad = Some(format!("far: {what} {v}"));
            }
        });
        if let Some(bad) = bad {
            let rule = if bad.starts_with("far") {
                "numbers stay near the window"
            } else {
                "numbers are sound"
            };
            return failed(rule, format!("{bad} in {call:?}"));
        }
        match call {
            Call::Clip(_) => deep += 1,
            Call::Unclip => deep -= 1,
            _ => {}
        }
        if deep < 0 {
            return failed("clips end once", "");
        }
    }
    if deep != 0 {
        return failed("clips end", "");
    }
    Ok(())
}

fn same_calls(rule: &str, a: &[Call], b: &[Call], by: f64) -> Checked {
    if a.len() != b.len() {
        let at = a.iter().zip(b).position(|(a, b)| !call::alike(a, b, by));
        let at = at.unwrap_or_else(|| a.len().min(b.len()));
        return failed(
            rule,
            format!(
                "{} calls and {}, first {:?} and {:?}",
                a.len(),
                b.len(),
                a.get(at),
                b.get(at)
            ),
        );
    }
    for (a, b) in a.iter().zip(b) {
        if !call::alike(a, b, by) {
            return failed(rule, format!("{a:?} and {b:?}"));
        }
    }
    Ok(())
}

/// Whether arrows took the same ways. Where two are equally good the last bits decide, which is known and harmless.
fn same_ways(a: &Layout, b: &Layout) -> bool {
    a.arrows.len() == b.arrows.len()
        && a.labels.len() == b.labels.len()
        && a.arrows.iter().zip(&b.arrows).all(|(p, q)| {
            let (p, q) = (a.points(p), b.points(q));
            p.len() == q.len()
                && p.iter()
                    .zip(q)
                    .all(|(p, q)| (p.x - q.x).abs() < 0.01 && (p.y - q.y).abs() < 0.01)
        })
        && a.labels.iter().zip(&b.labels).all(|(p, q)| {
            let (r, s) = (p.spot.rect, q.spot.rect);
            (r.x - s.x).abs() < 0.01 && (r.y - s.y).abs() < 0.01 && p.spot.up == q.spot.up
        })
}

struct Watcher {
    diagram: Diagram,
    view: View,
    style: Style,
    picked: Vec<BoxId>,
    arrow: Option<EdgeId>,
    marks: Marks,
    painter: Painter,
    screen: Offscreen,
}

fn scene(diagram: Diagram, w: f64, h: f64, scale: f64, dark: bool, steps: &[Act]) -> Checked {
    if !(1.0..=2000.0).contains(&w) || !(1.0..=2000.0).contains(&h) || !(0.5..=3.0).contains(&scale)
    {
        return Ok(());
    }
    let mut watcher = Watcher::new(diagram, w, h, dark);
    let mut calls = watcher.frame()?;
    for step in steps {
        watcher.act(step);
        calls = watcher.frame()?;
        // Drawn for real too, so that what the canvas keeps from one frame to the next is of many of them.
        draw(
            &mut watcher.screen,
            watcher.view.w,
            watcher.view.h,
            scale,
            &calls,
        )?;
    }
    watcher.held_elsewhere(&calls)?;
    watcher.words_in_their_box(&calls)?;
    let (w, h) = (watcher.view.w, watcher.view.h);
    let kept = draw(&mut watcher.screen, w, h, scale, &calls)?;
    let mut fresh = open();
    let clean = draw(&mut fresh, w, h, scale, &calls)?;
    // Pictures and strokes are kept from nearly the same size and place, so those may differ by a shade.
    same_look("a canvas in use draws as a new one", &kept, &clean, FEW)?;
    pictures_agree(&mut fresh, w, h, scale, &calls, &clean)
}

impl Watcher {
    fn new(diagram: Diagram, w: f64, h: f64, dark: bool) -> Self {
        Self {
            view: View::new(&diagram, w, h),
            diagram,
            style: Style::new(if dark { Theme::Dark } else { Theme::Light }),
            picked: Vec::new(),
            arrow: None,
            marks: Marks::default(),
            painter: Painter::default(),
            screen: open(),
        }
    }

    fn paint(&mut self, view: &View, painter: &mut Painter) -> Vec<Call> {
        let mut notes = Notes {
            calls: Vec::new(),
            measure: &mut self.screen.canvas,
        };
        let marks = (!self.marks.is_empty()).then_some(&self.marks);
        let scene = view.scene(&self.diagram, &self.picked, self.arrow, marks);
        painter.paint(&mut notes, &scene, &self.style);
        notes.calls
    }

    /// Draws what is on screen now, and checks it.
    fn frame(&mut self) -> Result<Vec<Call>, Failure> {
        let mut painter = std::mem::take(&mut self.painter);
        let nothing = View::at(1.0, 1.0, self.view.camera);
        let view = std::mem::replace(&mut self.view, nothing);
        let mut fresh = Painter::default();
        let calls = self.paint(&view, &mut painter);
        let anew = self.paint(&view, &mut fresh);
        (self.painter, self.view) = (painter, view);
        let layout = self.painter.layout();
        sound(&calls, FAR)?;
        if same_ways(layout, fresh.layout()) {
            same_calls("a painter in use draws as a new one", &calls, &anew, 0.011)?;
        }
        self.arrows_meet_boxes()?;

        // What is asked about a picture besides drawing it.
        let (w, h) = (self.view.w, self.view.h);
        for (x, y) in [(0.5, 0.5), (0.2, 0.3), (0.9, 0.7)] {
            self.view.hit(&self.diagram, w * x, h * y);
            self.view.hit_edge(layout, w * x, h * y);
            self.view.room(&self.diagram, w * x, h * y, |_| false);
        }
        self.view.here(&self.diagram);
        let over = self
            .view
            .marks(&self.diagram, layout, &self.picked, self.arrow, None);
        let mut notes = Notes {
            calls: Vec::new(),
            measure: &mut self.screen.canvas,
        };
        infinigram_scene::paint_overlay(&mut notes, &over, self.style.theme, w, h);
        let marks = notes.calls;
        // These are also drawn around boxes outside the window, where it does not matter how exactly.
        sound(&marks, f64::from(f32::MAX))?;
        Ok(calls)
    }

    /// Every arrow is made of level and upright pieces, and starts and ends at its boxes.
    fn arrows_meet_boxes(&self) -> Checked {
        let (diagram, layout) = (&self.diagram, self.painter.layout());
        let mut at = Positions::default();
        at.reset(diagram, self.view.camera, self.view.w, self.view.h);
        for a in &layout.arrows {
            let pts = layout.points(a);
            let id = &diagram[a.edge].id;
            if pts.len() < 2 {
                return failed("an arrow has two ends", format!("{id}"));
            }
            let (Some((from, to)), Some(top)) = (diagram.ends(a.edge), diagram.edge_top(a.edge))
            else {
                continue;
            };
            if pts
                .windows(2)
                .any(|p| (p[0].x - p[1].x).abs() > 0.01 && (p[0].y - p[1].y).abs() > 0.01)
            {
                return failed("arrows run level and upright", format!("{id}: {pts:?}"));
            }
            for (end, n) in [(pts[0], from), (pts[pts.len() - 1], to)] {
                let r = at.anchor(diagram, n, top).rect;
                let off = (r.x - end.x)
                    .max(end.x - r.right())
                    .max(r.y - end.y)
                    .max(end.y - r.bottom());
                // Far outside the window paths are cut off.
                let cut = end.x <= -3999.0
                    || end.y <= -3999.0
                    || end.x >= self.view.w + 3999.0
                    || end.y >= self.view.h + 3999.0;
                if off > 1.0 && !cut {
                    return failed(
                        "arrows end at their boxes",
                        format!("{id}: {end:?} is {off} from {r:?}"),
                    );
                }
            }
        }
        Ok(())
    }

    /// The same view held in the units of the box around the camera's has to look the same.
    fn held_elsewhere(&mut self, calls: &[Call]) -> Checked {
        let Some(p) = self.diagram.up(self.view.camera.box_id) else {
            return Ok(());
        };
        // A box that sticks out of the one around it is cut off there. From the inside there is nothing to show that.
        let b = &self.diagram[self.view.camera.box_id];
        let (right, bottom) = (b.x + b.w, b.y + b.h);
        let fits =
            b.x >= 0.0 && b.y >= 0.0 && right <= UNIT && bottom <= self.diagram[p].interior_h();
        if p != self.diagram.root() && !fits {
            return Ok(());
        }
        let camera = infinigram_scene::out_of(&self.diagram, self.view.camera);
        let view = View::at(self.view.w, self.view.h, camera);
        let mut painter = Painter::default();
        let other = self.paint(&view, &mut painter);
        let mut first = Painter::default();
        let now = View::at(self.view.w, self.view.h, self.view.camera);
        self.paint(&now, &mut first);
        if same_ways(first.layout(), painter.layout())
            && same_ways(first.layout(), self.painter.layout())
        {
            // The drawing begins at another box, so only the pictures can be compared.
            let (w, h) = (self.view.w, self.view.h);
            let here = draw(&mut self.screen, w, h, 1.0, calls)?;
            let there = draw(&mut self.screen, w, h, 1.0, &other)?;
            return same_look("a view looks the same however it is held", &here, &there, 0);
        }
        Ok(())
    }

    /// With one box and nothing else, everything written belongs to it and has to stay in it.
    fn words_in_their_box(&mut self, calls: &[Call]) -> Checked {
        use infinigram_draw::Ruler as _;

        let diagram = &self.diagram;
        let &[n] = diagram.kids(diagram.root()) else {
            return Ok(());
        };
        if !diagram.kids(n).is_empty() || diagram[n].kind.is_words() || !self.marks.is_empty() {
            return Ok(());
        }
        let r = self.view.rect(diagram, n);
        let mut lines: Vec<[f64; 4]> = Vec::new();
        for call in calls {
            let Call::Text {
                text,
                face,
                px,
                at,
                align,
                ..
            } = call
            else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            let wide = self.screen.canvas.width(text, FACES[*face], *px);
            let x = at[0] - wide * f64::from(*align) / 2.0;
            let line = [x, at[1] - px * 0.36, x + wide, at[1] + px * 0.36];
            let over = (r.x - line[0])
                .max(line[2] - r.right())
                .max(r.y - line[1])
                .max(line[3] - r.bottom());
            if over > 1.0 {
                let kind = if diagram[n].kind.is_leaf() {
                    "note"
                } else if shapes::shape_of(diagram[n].shape).center {
                    "shape"
                } else {
                    "box"
                };
                return failed(
                    format!("words stay in their {kind}"),
                    format!("{text:?} sticks out by {over:.1} of {r:?}"),
                );
            }
            for other in &lines {
                let across = line[2].min(other[2]) - line[0].max(other[0]);
                let down = line[3].min(other[3]) - line[1].max(other[1]);
                if across > 1.0 && down > px * 0.15 {
                    return failed(
                        "words do not cover each other",
                        format!("{text:?}, by {across:.1} and {down:.1}"),
                    );
                }
            }
            lines.push(line);
        }
        Ok(())
    }

    fn act(&mut self, act: &Act) {
        let find = |diagram: &Diagram, id: &str| diagram.find(id).filter(|&n| n != diagram.root());
        let diagram = &mut self.diagram;
        let view = &mut self.view;
        match act {
            Act::Zoom(x, y, by) => {
                if *by > 0.0 {
                    view.zoom_at(diagram, x * view.w, y * view.h, *by);
                }
            }
            Act::Pan(x, y) => view.pan(diagram, *x, *y),
            Act::Frame(id, by) => {
                if let Some(n) = diagram.find(id)
                    && *by > 0.0
                {
                    view.look(diagram, view.frame(diagram, n));
                    view.zoom_at(diagram, view.w / 2.0, view.h / 2.0, *by);
                }
            }
            Act::Fly(id, part) => {
                if let Some(n) = diagram.find(id) {
                    let mut flight = Flight::new(diagram, view, n, Motion::Animated);
                    let mut t = 0.0;
                    // Long flights go in stages, none longer than 2.6 seconds.
                    while !flight.tick(diagram, view, t) && t < part * 6000.0 {
                        t += 50.0;
                    }
                }
            }
            Act::Resize(w, h) => {
                if (1.0..=2000.0).contains(w) && (1.0..=2000.0).contains(h) {
                    view.resize(diagram, w.round(), h.round());
                }
            }
            Act::Pick(ids) => {
                self.arrow = None;
                self.picked = ids.iter().filter_map(|id| find(diagram, id)).collect();
            }
            Act::Arrow(id) => {
                self.picked.clear();
                self.arrow = diagram.find_edge(id);
            }
            Act::Mark(id, what) => {
                let mark =
                    [Mark::Add, Mark::Change, Mark::Move, Mark::Delete][usize::from(what % 4)];
                self.marks.set(id.as_str().into(), mark);
            }
            Act::Dark(dark) => {
                self.style = Style::new(if *dark { Theme::Dark } else { Theme::Light });
            }
            Act::Rename(id, name) => self.change(id, |_, id| {
                vec![Op::set(id, BoxPatch::new().name(name.clone()))]
            }),
            Act::Move(id, x, y) => {
                self.change(id, |_, id| vec![Op::set(id, BoxPatch::new().x(*x).y(*y))]);
            }
            Act::Size(id, w, h) => {
                if *w > 0.0 && *h > 0.0 {
                    self.change(id, |_, id| vec![Op::set(id, BoxPatch::new().w(*w).h(*h))]);
                }
            }
            Act::Delete(id) => self.change(id, |diagram, id| {
                let n = diagram.find(id).expect("it was found");
                let mut ops: Vec<Op> = diagram
                    .touching(&[n])
                    .iter()
                    .map(|&e| Op::delete_edge(Arc::clone(&diagram[e].id)))
                    .collect();
                ops.push(Op::delete(id));
                ops
            }),
        }
    }

    fn change(&mut self, id: &str, ops: impl FnOnce(&Diagram, &str) -> Vec<Op>) {
        if self
            .diagram
            .find(id)
            .is_none_or(|n| n == self.diagram.root())
        {
            return;
        }
        let ops = ops(&self.diagram, id);
        if self.diagram.apply(ops).is_ok() {
            self.view.changed(&self.diagram);
            let diagram = &self.diagram;
            self.picked.retain(|&n| diagram.contains(n));
            self.arrow = self.arrow.filter(|&e| diagram.edges().contains(&e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_comes_back_with_where_it_was() {
        let Err(failure) = watched(|| panic!("on purpose")) else {
            panic!("a panic is a failure");
        };
        assert!(
            failure
                .rule
                .starts_with("no panic, crates/fuzz/src/check.rs:"),
            "{}",
            failure.rule
        );
        assert!(failure.why.contains("on purpose"), "{}", failure.why);
        assert!(watched(|| Ok(())).is_ok());
    }
}
