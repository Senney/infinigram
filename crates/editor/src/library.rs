//! Adding things: from the library of shapes and icons, pictures and icon libraries, and tables from SQL. Ported
//! from the panel on the left in `src/panels.ts` and from `src/edit.ts`.

use infinigram_core::library::{LIBRARY, LibraryItem};
use infinigram_core::model::{Asset, BoxId, BoxPatch, Kind, Op, Shape, UNIT};
use infinigram_core::{convert, icons, kinds, library, model, schema, shapes, sql, util};
use infinigram_draw::Pt;

use crate::editor::BLOCKED;
use crate::field::Typed;
use crate::{Editor, Effect, Panel, make};

/// A heading in the library with what is under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// The heading.
    pub title: &'static str,
    /// What can be picked. A picture has [`LibraryItem::src`], the others an icon to show.
    pub items: Vec<LibraryItem>,
}

/// What the library panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    /// Set while an icon is picked for a box, with a "No icon" button that runs [`crate::Command::RemoveIcon`].
    pub prompt: Option<String>,
    /// The groups.
    pub sections: Vec<Section>,
    /// Said under them when there are more icons than are listed.
    pub more: Option<String>,
    /// Whether the "Add your own…" button is shown.
    pub add_own: bool,
    /// Said when there is nothing at all.
    pub nothing: Option<&'static str>,
}

/// A file that was chosen or dropped to become icons. Diagram files are the window's own to open, and SQL goes to
/// [`Editor::import_sql`].
#[derive(Clone, Debug)]
pub enum Incoming {
    /// A text file: an SVG picture or an Excalidraw library. Anything else is refused with a notice.
    Text {
        /// The file's name.
        file: String,
        /// What is in it.
        text: String,
    },
    /// Another picture, made ready by the window: named with [`Editor::picture_name`], and scaled down to 1024
    /// pixels, as WebP, when larger than that or when its data URL is 400,000 characters or more.
    Picture(Asset),
}

/// The height over width of the box for a picture, leaving room for its name.
fn icon_ratio(ratio: Option<f64>) -> f64 {
    util::clamp(ratio.unwrap_or(1.0) + 0.25, 0.5, 1.8)
}

fn nice(name: &str) -> String {
    let mut chars = name.chars();
    let first = chars.next().map(char::to_uppercase);
    first
        .into_iter()
        .flatten()
        .chain(chars)
        .collect::<String>()
        .replace('-', " ")
}

/// What a picture or icon is listed as.
fn own(name: &str, img: &str, asset: &Asset) -> LibraryItem {
    LibraryItem {
        name: name.to_owned(),
        kind: Kind::Component,
        icon: None,
        img: Some(img.to_owned()),
        src: Some(asset.src.to_string()),
        shape: Some(Shape::Icon),
        color: None,
        ratio: Some(icon_ratio(asset.ratio)),
        plain: false,
    }
}

impl Editor {
    /// The library, narrowed to what was typed in its search field.
    pub fn shelf(&self, query: &str) -> Shelf {
        const ICONS: usize = 90;
        let d = self.store.diagram();
        let q = query.trim().to_lowercase();
        let picking = self.icon_for.filter(|&n| d.contains(n));
        let mut shelf = Shelf {
            prompt: picking.map(|n| {
                let name = &d[n].name;
                let name = if name.is_empty() { "this box" } else { name };
                format!("Pick an icon for {name}.")
            }),
            ..Shelf::default()
        };
        let section = |sections: &mut Vec<Section>, title, items: Vec<LibraryItem>| {
            if !items.is_empty() {
                sections.push(Section { title, items });
            }
        };
        let yours = d
            .assets()
            .iter()
            .filter(|(_, a)| q.is_empty() || a.name.to_lowercase().contains(&q))
            .map(|(img, a)| own(&a.name, img, a))
            .collect();
        section(&mut shelf.sections, "Your icons", yours);
        if picking.is_none() {
            for &(title, rows) in LIBRARY {
                let items = rows
                    .iter()
                    .filter(|r| q.is_empty() || r.label.to_lowercase().contains(&q))
                    .map(|r| r.item(title))
                    .collect();
                section(&mut shelf.sections, title, items);
            }
        }
        if !q.is_empty() || picking.is_some() {
            let mut hits: Vec<(u8, &str)> = icons::all()
                .iter()
                .filter_map(|i| {
                    let how = if i.name == q {
                        0
                    } else if i.name.starts_with(&q) {
                        1
                    } else if i.name.contains(&q) {
                        2
                    } else if i.words.contains(&q) {
                        3
                    } else {
                        return None;
                    };
                    Some((how, i.name))
                })
                .collect();
            hits.sort_by_key(|&(how, _)| how);
            let items = hits
                .iter()
                .take(ICONS)
                .map(|&(_, k)| LibraryItem {
                    name: nice(k),
                    kind: Kind::Component,
                    icon: Some(k.to_owned()),
                    img: None,
                    src: None,
                    shape: Some(Shape::Icon),
                    color: None,
                    ratio: Some(1.0),
                    plain: false,
                })
                .collect();
            section(&mut shelf.sections, "Icons", items);
            if hits.len() > ICONS {
                let over = hits.len() - ICONS;
                shelf.more = Some(format!("{over} more. Type more to narrow it down."));
            }
        } else {
            shelf.add_own = true;
        }
        if shelf.sections.is_empty() && shelf.prompt.is_none() && !shelf.add_own {
            shelf.nothing = Some("Nothing matches that.");
        }
        shelf
    }

    /// Picks the box that an icon is being picked for, or with `None` gives that up, as when the library closes.
    pub(crate) fn set_icon_for(&mut self, n: Option<BoxId>) {
        self.icon_for = n;
        if n.is_some() {
            self.effect(Effect::OpenPanel(Panel::Library));
        }
        self.redraw();
    }

    /// The library was closed or left: no icon is being picked any more.
    pub fn close_library(&mut self) {
        self.set_icon_for(None);
    }

    /// Whether an icon is being picked for a box.
    pub fn picking_icon(&self) -> bool {
        self.icon_for.is_some()
    }

    fn give_icon(&mut self, n: BoxId, icon: Option<String>, img: Option<String>) {
        self.set_icon_for(None);
        if self.store.diagram().contains(n) {
            self.set_box(n, BoxPatch::new().icon(icon).img(img), None);
        }
    }

    pub(crate) fn remove_icon(&mut self) {
        if let Some(n) = self.icon_for {
            self.give_icon(n, None, None);
        }
    }

    /// Something in the library was clicked: it becomes the icon being picked, or is added near the middle.
    pub fn pick_item(&mut self, item: &LibraryItem) {
        self.close_edit(Typed::Keep);
        if let Some(n) = self.icon_for {
            let icon = item.img.is_none().then(|| item.icon.clone()).flatten();
            self.give_icon(n, icon, item.img.clone());
            return;
        }
        self.stop();
        let at = self.free_spot();
        self.place(item, None, at);
        if self.view.w <= 900.0 {
            self.effect(Effect::ClosePanel(Panel::Library));
        }
    }

    /// Something was dragged from the library and let go on the canvas.
    pub fn drop_item(&mut self, item: &LibraryItem, at: Pt) {
        if self.icon_for.is_some() {
            return;
        }
        self.close_edit(Typed::Keep);
        self.stop();
        self.place(item, None, at);
        self.effect(Effect::FocusCanvas);
    }

    /// Adds a box for something from the library, with its picture if that is new.
    fn place(&mut self, item: &LibraryItem, asset: Option<Asset>, at: Pt) {
        let d = self.store.diagram();
        let p = self.view.room(d, at.x, at.y, |_| false);
        let s = self.view.space(d, p);
        let pw = shapes::shape_of(item.shape)
            .placed
            .or(kinds::kind_of(item.kind).placed)
            .unwrap_or(170.0);
        let ph = pw * item.ratio.unwrap_or(0.76);
        let (w, h) = (pw / s.k, ph / s.k);
        let mut n = make::tree(
            item.kind,
            (at.x - s.x) / s.k - w / 2.0,
            (at.y - s.y) / s.k - h / 2.0,
            w,
            h,
        );
        n.name.clone_from(&item.name);
        n.shape = item.shape;
        if !item.plain {
            n.icon.clone_from(&item.icon);
        }
        n.img.clone_from(&item.img);
        n.color = item.color;
        if p != d.root() {
            n.x = util::clamp(n.x, 0.0, (UNIT - w).max(0.0));
            n.y = util::clamp(n.y, 0.0, (d[p].interior_h() - h).max(0.0));
        }
        let id = n.id.clone();
        let mut ops = Vec::new();
        if let (Some(asset), Some(img)) = (asset, &item.img) {
            ops.push(Op::asset(img.as_str(), Some(asset)));
        }
        ops.push(Op::add(d[p].id.clone(), n));
        self.change(ops, None);
        self.select_ids([&*id]);
    }

    /// Somewhere near the middle of the window with nothing in the way.
    fn free_spot(&self) -> Pt {
        let d = self.store.diagram();
        let (w, h, inset) = (self.view.w, self.view.h, self.view.inset);
        let (x0, y0) = ((w + inset) / 2.0, h / 2.0);
        for i in 0..60 {
            let a = f64::from(i) * 2.4;
            let far = 26.0 * f64::from(i).sqrt() * 2.0;
            let (x, y) = (x0 + a.cos() * far * 1.5, y0 + a.sin() * far);
            if x < inset + 100.0 || y < 130.0 || x > w - 100.0 || y > h - 140.0 {
                continue;
            }
            let room = self.view.room(d, x, y, |_| false);
            let free = !d.kids(room).iter().any(|&k| {
                let r = self.view.rect(d, k);
                x + 90.0 > r.x && x - 90.0 < r.right() && y + 70.0 > r.y && y - 70.0 < r.bottom()
            });
            if free {
                return Pt { x, y };
            }
        }
        Pt { x: x0, y: y0 }
    }

    /// The name a picture gets from its file.
    pub fn picture_name(file: &str) -> String {
        let name = match file.rsplit_once('.') {
            Some((name, end))
                if !end.is_empty()
                    && end.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                name
            }
            _ => file,
        };
        if name.is_empty() {
            "Picture".into()
        } else {
            name.into()
        }
    }

    /// Adds pictures and icon libraries to "Your icons". With `at`, where they were dropped or pasted, the pictures
    /// are placed there too.
    pub fn add_pictures(&mut self, files: Vec<Incoming>, at: Option<Pt>) {
        if self.store.suggesting() {
            return self.notice(BLOCKED);
        }
        self.close_edit(Typed::Keep);
        let mut n = 0;
        for file in files {
            let picture = match file {
                Incoming::Picture(asset) => asset,
                Incoming::Text { file, text } => {
                    let lower = file.to_lowercase();
                    if lower.ends_with(".excalidrawlib") {
                        match convert::excalidraw_icons(&text) {
                            Ok(list) => {
                                n += list.len();
                                let ops = list
                                    .into_iter()
                                    .map(|a| Op::asset(model::uid(), Some(a)))
                                    .collect();
                                self.change(ops, None);
                            }
                            Err(e) => self.notice(e),
                        }
                        continue;
                    }
                    if !lower.ends_with(".svg") {
                        self.notice(format!(
                            "{file} is not a picture, an icon library, a database schema or a diagram."
                        ));
                        continue;
                    }
                    match convert::clean_svg(&text) {
                        Ok(svg) => Asset::new(Self::picture_name(&file), svg.src, Some(svg.ratio)),
                        Err(e) => {
                            self.notice(e);
                            continue;
                        }
                    }
                }
            };
            let id = model::uid();
            match at {
                Some(at) => {
                    let item = own(&picture.name, &id, &picture);
                    let step = 30.0 * n as f64;
                    let at = Pt {
                        x: at.x + step,
                        y: at.y + step,
                    };
                    self.place(&item, Some(picture), at);
                }
                None => self.change(vec![Op::asset(id, Some(picture))], None),
            }
            n += 1;
        }
        if n == 0 {
            return;
        }
        if self.view.w > 900.0 || at.is_none() {
            self.effect(Effect::OpenPanel(Panel::Library));
        }
        if at.is_none() {
            self.notice(format!(
                "Added {n} {} to Your icons.",
                library::plural("icon", n)
            ));
        }
        self.redraw();
    }

    /// Adds the tables of some SQL as a database box. The error is what to say in the window that asked.
    pub fn import_sql(&mut self, sql: &str, name: &str) -> Result<(), String> {
        if self.store.suggesting() {
            return Err("Accept or reject the suggested changes first.".into());
        }
        self.close_edit(Typed::Keep);
        let name = match name.trim() {
            "" => "Database",
            name => name,
        };
        let (mut tree, edges) = schema::schema_to_box(&sql::parse_sql(sql), name)?;
        let d = self.store.diagram();
        let p = self.here();
        let root = p == d.root();
        let tall = if root {
            infinigram_scene::extent(d, p).h
        } else {
            d[p].interior_h()
        };
        let empty = d.kids(p).is_empty();
        // Beside what is there already on the open canvas; in a free spot inside a box.
        let most: f64 = if empty { 420.0 } else { 260.0 };
        let w = most.min(tall * 0.6 * tree.w / tree.h);
        let h = w * tree.h / tree.w;
        let e = infinigram_scene::extent(d, p);
        let mut x = (UNIT - w) / 2.0;
        let mut y = (d[p].interior_h() - h) / 2.0;
        if !empty && root {
            x = e.x + e.w + 20.0;
            y = e.y + (e.h - h) / 2.0;
        } else if !empty {
            let s = self.view.space(d, p);
            let free = self.free_spot();
            x = util::clamp((free.x - s.x) / s.k - w / 2.0, 0.0, UNIT - w);
            y = util::clamp((free.y - s.y) / s.k - h / 2.0, 0.0, (tall - h).max(0.0));
        }
        (tree.x, tree.y, tree.w, tree.h) = (x, y, w, h);
        let id = tree.id.clone();
        let (tables, relationships) = (tree.kids.len(), edges.len());
        let mut ops = vec![Op::add(d[p].id.clone(), tree)];
        ops.extend(edges.into_iter().map(Op::eadd));
        self.change(ops, None);
        self.select(&[], None);
        self.stop();
        if let Some(n) = self.store.diagram().find(&id) {
            self.takeoff(n);
        }
        self.notice(format!(
            "Added {tables} tables and {relationships} relationships."
        ));
        Ok(())
    }
}
