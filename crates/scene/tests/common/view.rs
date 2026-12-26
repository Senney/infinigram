//! A case of `scene/views.json`, set up.

use infinigram_core::model::{BoxId, Diagram};
use infinigram_scene::{Camera, Mark, Marks, Style, Theme, View};
use serde_json::Value;

use super::*;

pub fn id(d: &Diagram, v: &Value) -> BoxId {
    d.find(str(v)).unwrap_or_else(|| panic!("no box {v}"))
}

pub struct Setup {
    pub d: Diagram,
    pub selected: Vec<BoxId>,
    pub marks: Option<Marks>,
    pub view: View,
    pub style: Style,
}

pub fn setup(c: &Value) -> Setup {
    let d = scene_diagram(str(&c["diagram"]));
    let cam = Camera {
        f: id(&d, &c["camera"]["box"]),
        x: num(&c["camera"]["x"]),
        y: num(&c["camera"]["y"]),
        k: num(&c["camera"]["k"]),
    };
    let mut view = View::at(num(&c["W"]), num(&c["H"]), cam);
    view.inset = num(&c["inset"]);
    let mut style = Style::new(if c["theme"] == "dark" {
        Theme::Dark
    } else {
        Theme::Light
    });
    style.read_only = c["readOnly"] == true;
    let marks = c["marks"].as_array().map(|all| {
        let mut marks = Marks::default();
        for m in all {
            let mark = match str(&m[1]) {
                "add" => Mark::Add,
                "change" => Mark::Change,
                "move" => Mark::Move,
                "delete" => Mark::Delete,
                other => panic!("mark {other}"),
            };
            marks.set(str(&m[0]).into(), mark);
        }
        marks
    });
    Setup {
        selected: list(&c["selected"]).iter().map(|v| id(&d, v)).collect(),
        marks,
        view,
        style,
        d,
    }
}
