//! A case of `scene/views.json`, set up.

use infinigram_core::model::{BoxId, Diagram};
use infinigram_scene::{Camera, Mark, Marks, Style, Theme, View};
use serde_json::Value;

pub fn id(d: &Diagram, v: &Value) -> BoxId {
    d.find(super::str(v))
        .unwrap_or_else(|| panic!("no box {v}"))
}

#[derive(Debug, Clone)]
pub struct Setup {
    pub d: Diagram,
    pub selected: Vec<BoxId>,
    pub marks: Option<Marks>,
    pub view: View,
    pub style: Style,
}

pub fn setup(c: &Value) -> Setup {
    let d = super::scene_diagram(super::str(&c["diagram"]));
    let cam = Camera {
        box_id: id(&d, &c["camera"]["box"]),
        x: super::num(&c["camera"]["x"]),
        y: super::num(&c["camera"]["y"]),
        scale: super::num(&c["camera"]["k"]),
    };
    let mut view = View::at(super::num(&c["W"]), super::num(&c["H"]), cam);
    view.inset = super::num(&c["inset"]);
    let mut style = Style::new(if c["theme"] == "dark" {
        Theme::Dark
    } else {
        Theme::Light
    });
    style.read_only = c["readOnly"] == true;
    let marks = c["marks"].as_array().map(|all| {
        let mut marks = Marks::default();
        for m in all {
            let mark = match super::str(&m[1]) {
                "add" => Mark::Add,
                "change" => Mark::Change,
                "move" => Mark::Move,
                "delete" => Mark::Delete,
                other => panic!("mark {other}"),
            };
            marks.set(super::str(&m[0]).into(), mark);
        }
        marks
    });
    Setup {
        selected: super::list(&c["selected"])
            .iter()
            .map(|v| id(&d, v))
            .collect(),
        marks,
        view,
        style,
        d,
    }
}
