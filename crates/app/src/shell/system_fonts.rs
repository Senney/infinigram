//! A font of the system's for characters that the panels' own fonts lack. The canvas does this for itself.

use fontdb::{Database, FaceInfo, ID, Style, Weight};
use std::fmt::{Debug, Formatter};

/// A font file.
#[derive(Clone)]
pub struct SystemFont {
    /// A name by which it is added once only.
    pub name: String,
    /// The file.
    pub data: Vec<u8>,
    /// Which face of the file.
    pub index: u32,
}

impl Debug for SystemFont {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "SystemFont({})", self.name)
    }
}

/// Families that are looked at first: broad ones that today's browser would fall back to.
const PREFERRED: [&str; 14] = [
    "Segoe UI",
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Segoe UI Symbol",
    "PingFang SC",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "Apple Symbols",
    "Noto Sans",
    "Noto Sans CJK SC",
    "Noto Sans Symbols",
    "DejaVu Sans",
    "WenQuanYi Zen Hei",
];

/// The most fonts that are added for one lot of characters.
const MOST: usize = 4;

fn covers(db: &Database, id: ID, wanted: &[char]) -> Vec<char> {
    db.with_face_data(id, |data, index| {
        let Ok(face) = ttf_parser::Face::parse(data, index) else {
            return Vec::new();
        };
        wanted
            .iter()
            .copied()
            .filter(|&c| face.glyph_index(c).is_some())
            .collect()
    })
    .unwrap_or_default()
}

/// Looks for fonts of the system that have these characters. It reads the system's fonts, which takes a while:
/// run it on a thread of its own.
#[must_use]
pub fn find(missing: &[char]) -> Vec<SystemFont> {
    let mut db = Database::new();
    db.load_system_fonts();
    let regular = |f: &&FaceInfo| f.style == Style::Normal && f.weight == Weight::NORMAL;
    let mut order: Vec<ID> = Vec::new();
    for family in PREFERRED {
        order.extend(
            db.faces()
                .filter(regular)
                .filter(|f| f.families.iter().any(|(name, _)| name == family))
                .map(|f| f.id),
        );
    }
    order.extend(db.faces().filter(regular).map(|f| f.id));

    let mut wanted = missing.to_vec();
    let mut found = Vec::new();
    for id in order {
        if wanted.is_empty() || found.len() == MOST {
            break;
        }
        let has = covers(&db, id, &wanted);
        if has.is_empty() {
            continue;
        }
        let Some(name) = db.face(id).map(|f| f.post_script_name.clone()) else {
            continue;
        };
        if let Some(font) = db.with_face_data(id, |data, index| SystemFont {
            name: name.clone(),
            data: data.to_vec(),
            index,
        }) {
            wanted.retain(|c| !has.contains(c));
            found.push(font);
        }
    }
    found
}
