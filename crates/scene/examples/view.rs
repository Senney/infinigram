//! Renders a view of a diagram to a PNG, with the real fonts, through the graphics crate.
//!
//! ```text
//! view <diagram> [box] [--dark] [--size WIDTHxHEIGHT] [--scale N] [-o out.png]
//! view --case <name in data/tests/pictures.json> [-o out.png]
//! ```
//!
//! A box is framed as "Fit" does it. A case is drawn with its camera, selection and marks, to compare with
//! the TypeScript app's `test/pictures/<name>.png`.

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

use infinigram_core::model::Diagram;
use infinigram_gpu::Offscreen;
use infinigram_scene::{Camera, Painter, Style, Theme, View};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Shot {
    d: Diagram,
    view: View,
    theme: Theme,
    scale: f64,
    selected: Vec<String>,
    edge: Option<String>,
}

fn case(name: &str) -> Result<Shot, Box<dyn Error>> {
    let all: Value = serde_json::from_str(&fs::read_to_string(
        repo().join("recordings/tests/pictures.json"),
    )?)?;
    let c = all["cases"]
        .as_array()
        .and_then(|l| l.iter().find(|c| c["name"] == name))
        .ok_or("no such case")?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let number = |v: &Value| v.as_f64().unwrap_or_default();
    let d = Diagram::from_json(&fs::read_to_string(
        repo().join("recordings").join(text(&c["diagram"])),
    )?)?;
    let cam = Camera {
        f: d.find(&text(&c["camera"]["box"])).ok_or("no camera box")?,
        x: number(&c["camera"]["x"]),
        y: number(&c["camera"]["y"]),
        k: number(&c["camera"]["k"]),
    };
    let view = View::at(number(&c["W"]), number(&c["H"]), cam);
    Ok(Shot {
        view,
        theme: if c["theme"] == "dark" {
            Theme::Dark
        } else {
            Theme::Light
        },
        scale: 1.0,
        selected: c["selected"]
            .as_array()
            .map_or_else(Vec::new, |l| l.iter().map(text).collect()),
        edge: c["edge"].as_str().map(str::to_owned),
        d,
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let (mut free, mut out, mut from_case) = (Vec::new(), "view.png".to_owned(), None);
    let (mut theme, mut scale, mut size) = (Theme::Light, 1.0, (1280.0, 800.0));
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--dark" => theme = Theme::Dark,
            "--scale" => scale = value()?.parse()?,
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("--size is WIDTHxHEIGHT")?;
                size = (w.parse()?, h.parse()?);
            }
            "--case" => from_case = Some(value()?),
            "-o" => out = value()?,
            _ => free.push(a),
        }
    }
    let shot = match from_case {
        Some(name) => case(&name)?,
        None => {
            let path = free.first().ok_or("which diagram?")?;
            let d = Diagram::from_json(&fs::read_to_string(path)?)?;
            let n = match free.get(1) {
                Some(id) => d.find(id).ok_or("no such box")?,
                None => d.root(),
            };
            let (w, h) = size;
            let view = View::at(w, h, infinigram_scene::picture_camera(&d, n, w, h));
            Shot {
                d,
                view,
                theme,
                scale,
                selected: Vec::new(),
                edge: None,
            }
        }
    };
    let Shot {
        d,
        view,
        theme,
        scale,
        selected,
        edge,
    } = shot;
    let selected: Vec<_> = selected.iter().filter_map(|id| d.find(id)).collect();
    let edge = edge.and_then(|id| d.find_edge(&id));

    let mut screen = Offscreen::new()?;
    screen.canvas.set_blocking_pictures(true);
    let mut painter = Painter::default();
    let style = Style::new(theme);
    let (w, h) = (view.w, view.h);
    let image = screen.render(w, h, scale, |canvas| {
        let scene = view.scene(&d, &selected, edge, None);
        let layout = painter.paint(canvas, &scene, &style);
        let over = view.marks(&d, layout, &selected, edge, None);
        infinigram_scene::paint_overlay(canvas, &over, theme, w, h);
    })?;
    image::save_buffer(
        &out,
        &image.rgba,
        image.width,
        image.height,
        image::ExtendedColorType::Rgba8,
    )?;
    println!("{out}: {} by {}", image.width, image.height);
    Ok(())
}
