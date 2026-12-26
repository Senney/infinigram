//! Adding things: from the library of shapes and icons, pictures and icon libraries, and tables from SQL. Ported
//! from the panel on the left in `src/panels.ts` and from `src/edit.ts`.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use infinigram_core::library::{Category, LIBRARY, LibraryItem};
use infinigram_core::model::{Asset, BoxId, BoxPatch, Kind, Op, Shape, UNIT};
use infinigram_core::schema::{NoTables, SchemaBox};
use infinigram_core::{convert, icons, library, model, schema, shapes, sql, util};
use infinigram_draw::Pt;

use crate::editor::BLOCKED;
use crate::field::Typed;
use crate::{Editor, Effect, Panel, make};

/// Why some SQL was not added. The message is what to say in the window that asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImportError {
    /// Suggested changes are on screen.
    Suggesting,
    /// There is no table to read.
    NoTables(NoTables),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Suggesting => f.write_str("Accept or reject the suggested changes first."),
            Self::NoTables(error) => error.fmt(f),
        }
    }
}

impl Error for ImportError {}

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
#[derive(Clone, Debug, PartialEq)]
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
fn own(name: &str, image: &str, asset: &Asset) -> LibraryItem {
    LibraryItem {
        name: name.to_owned(),
        kind: Kind::Component,
        icon: None,
        image: Some(image.to_owned()),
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
        let diagram = self.store.diagram();
        let query = query.trim().to_lowercase();
        let picking = self.icon_for.filter(|&node| diagram.contains(node));
        let mut shelf = Shelf {
            prompt: picking.map(|node| {
                let name = &diagram[node].name;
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
        let yours = diagram
            .assets()
            .iter()
            .filter(|(_, a)| query.is_empty() || a.name.to_lowercase().contains(&query))
            .map(|(img, a)| own(&a.name, img, a))
            .collect();
        section(&mut shelf.sections, "Your icons", yours);
        if picking.is_none() {
            for &Category {
                heading: title,
                rows,
            } in LIBRARY
            {
                let items = rows
                    .iter()
                    .filter(|r| query.is_empty() || r.label.to_lowercase().contains(&query))
                    .map(|r| r.item(title))
                    .collect();
                section(&mut shelf.sections, title, items);
            }
        }
        if !query.is_empty() || picking.is_some() {
            let mut hits: Vec<(u8, &str)> = icons::all()
                .iter()
                .filter_map(|i| {
                    let how = if i.name == query {
                        0
                    } else if i.name.starts_with(&query) {
                        1
                    } else if i.name.contains(&query) {
                        2
                    } else if i.words.contains(&query) {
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
                    image: None,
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
    pub(crate) fn set_icon_for(&mut self, node: Option<BoxId>) {
        self.icon_for = node;
        if node.is_some() {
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

    fn give_icon(&mut self, node: BoxId, icon: Option<String>, img: Option<String>) {
        self.set_icon_for(None);
        if self.store.diagram().contains(node) {
            self.set_box(node, BoxPatch::new().icon(icon).image(img), None);
        }
    }

    pub(crate) fn remove_icon(&mut self) {
        if let Some(node) = self.icon_for {
            self.give_icon(node, None, None);
        }
    }

    /// Something in the library was clicked: it becomes the icon being picked, or is added near the middle.
    pub fn pick_item(&mut self, item: &LibraryItem) {
        self.close_edit(Typed::Keep);
        if let Some(node) = self.icon_for {
            let icon = item.image.is_none().then(|| item.icon.clone()).flatten();
            self.give_icon(node, icon, item.image.clone());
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
        let diagram = self.store.diagram();
        let parent = self.view.room(diagram, at.x, at.y, |_| false);
        let space = self.view.space(diagram, parent);
        let pw = shapes::shape_of(item.shape)
            .placed
            .or_else(|| item.kind.definition().placed)
            .unwrap_or(170.0);
        let ph = pw * item.ratio.unwrap_or(0.76);
        let (w, h) = (pw / space.scale, ph / space.scale);
        let mut node = make::tree(
            item.kind,
            (at.x - space.x) / space.scale - w / 2.0,
            (at.y - space.y) / space.scale - h / 2.0,
            w,
            h,
        );
        node.name.clone_from(&item.name);
        node.shape = item.shape;
        if !item.plain {
            node.icon.clone_from(&item.icon);
        }
        node.image.clone_from(&item.image);
        node.color = item.color;
        if parent != diagram.root() {
            node.x = util::clamp(node.x, 0.0, (UNIT - w).max(0.0));
            node.y = util::clamp(node.y, 0.0, (diagram[parent].interior_h() - h).max(0.0));
        }
        let id = Arc::clone(&node.id);
        let mut ops = Vec::new();
        if let (Some(asset), Some(img)) = (asset, &item.image) {
            ops.push(Op::asset(img.as_str(), Some(asset)));
        }
        ops.push(Op::add(Arc::clone(&diagram[parent].id), node));
        self.change(ops, None);
        self.select_ids([&*id]);
    }

    #[expect(
        clippy::manual_midpoint,
        reason = "the sum is rounded as it always was"
    )]
    /// Somewhere near the middle of the window with nothing in the way.
    fn free_spot(&self) -> Pt {
        let diagram = self.store.diagram();
        let (w, h, inset) = (self.view.w, self.view.h, self.view.inset);
        let (x0, y0) = ((w + inset) / 2.0, h / 2.0);
        for i in 0..60 {
            let angle = f64::from(i) * 2.4;
            let far = 26.0 * f64::from(i).sqrt() * 2.0;
            let (x, y) = (x0 + angle.cos() * far * 1.5, y0 + angle.sin() * far);
            if x < inset + 100.0 || y < 130.0 || x > w - 100.0 || y > h - 140.0 {
                continue;
            }
            let room = self.view.room(diagram, x, y, |_| false);
            let free = !diagram.kids(room).iter().any(|&k| {
                let r = self.view.rect(diagram, k);
                x + 90.0 > r.x && x - 90.0 < r.right() && y + 70.0 > r.y && y - 70.0 < r.bottom()
            });
            if free {
                return Pt { x, y };
            }
        }
        Pt { x: x0, y: y0 }
    }

    /// The name a picture gets from its file.
    #[must_use]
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
        let mut added = 0;
        for file in files {
            let picture = match file {
                Incoming::Picture(asset) => asset,
                Incoming::Text { file, text } => {
                    let lower = file.to_lowercase();
                    if lower.ends_with(".excalidrawlib") {
                        match convert::excalidraw_icons(&text) {
                            Ok(list) => {
                                added += list.len();
                                let ops = list
                                    .into_iter()
                                    .map(|a| Op::asset(model::uid(), Some(a)))
                                    .collect();
                                self.change(ops, None);
                            }
                            Err(error) => self.notice(error.to_string()),
                        }
                        continue;
                    }
                    #[expect(
                        clippy::case_sensitive_file_extension_comparisons,
                        reason = "the name was made lower case"
                    )]
                    let is_svg = lower.ends_with(".svg");
                    if !is_svg {
                        self.notice(format!(
                            "{file} is not a picture, an icon library, a database schema or a diagram."
                        ));
                        continue;
                    }
                    match convert::clean_svg(&text) {
                        Ok(svg) => Asset::new(Self::picture_name(&file), svg.src, Some(svg.ratio)),
                        Err(error) => {
                            self.notice(error.to_string());
                            continue;
                        }
                    }
                }
            };
            let id = model::uid();
            match at {
                Some(at) => {
                    let item = own(&picture.name, &id, &picture);
                    let step = 30.0 * added as f64;
                    let at = Pt {
                        x: at.x + step,
                        y: at.y + step,
                    };
                    self.place(&item, Some(picture), at);
                }
                None => self.change(vec![Op::asset(id, Some(picture))], None),
            }
            added += 1;
        }
        if added == 0 {
            return;
        }
        if self.view.w > 900.0 || at.is_none() {
            self.effect(Effect::OpenPanel(Panel::Library));
        }
        if at.is_none() {
            self.notice(format!(
                "Added {added} {} to Your icons.",
                library::plural("icon", added)
            ));
        }
        self.redraw();
    }

    /// Adds the tables of some SQL as a database box.
    ///
    /// # Errors
    ///
    /// When suggested changes are on screen, or there is no table to read.
    pub fn import_sql(&mut self, sql: &str, name: &str) -> Result<(), ImportError> {
        if self.store.suggesting() {
            return Err(ImportError::Suggesting);
        }
        self.close_edit(Typed::Keep);
        let name = match name.trim() {
            "" => "Database",
            name => name,
        };
        let SchemaBox { mut tree, edges } =
            schema::schema_to_box(&sql::parse_sql(sql), name).map_err(ImportError::NoTables)?;
        let diagram = self.store.diagram();
        let parent = self.here();
        let root = parent == diagram.root();
        let tall = if root {
            infinigram_scene::extent(diagram, parent).h
        } else {
            diagram[parent].interior_h()
        };
        let empty = diagram.kids(parent).is_empty();
        // Beside what is there already on the open canvas; in a free spot inside a box.
        let most: f64 = if empty { 420.0 } else { 260.0 };
        let w = most.min(tall * 0.6 * tree.w / tree.h);
        let h = w * tree.h / tree.w;
        let taken = infinigram_scene::extent(diagram, parent);
        let mut x = (UNIT - w) / 2.0;
        let mut y = (diagram[parent].interior_h() - h) / 2.0;
        if !empty && root {
            x = taken.x + taken.w + 20.0;
            y = taken.y + (taken.h - h) / 2.0;
        } else if !empty {
            let space = self.view.space(diagram, parent);
            let free = self.free_spot();
            x = util::clamp((free.x - space.x) / space.scale - w / 2.0, 0.0, UNIT - w);
            y = util::clamp(
                (free.y - space.y) / space.scale - h / 2.0,
                0.0,
                (tall - h).max(0.0),
            );
        }
        (tree.x, tree.y, tree.w, tree.h) = (x, y, w, h);
        let id = Arc::clone(&tree.id);
        let (tables, relationships) = (tree.kids.len(), edges.len());
        let mut ops = vec![Op::add(Arc::clone(&diagram[parent].id), tree)];
        ops.extend(edges.into_iter().map(Op::add_edge));
        self.change(ops, None);
        self.select(&[], None);
        self.stop();
        if let Some(node) = self.store.diagram().find(&id) {
            self.takeoff(node);
        }
        self.notice(format!(
            "Added {tables} tables and {relationships} relationships."
        ));
        Ok(())
    }
}
