//! Turns a schema into boxes.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::layout::{Direction, Link};
use crate::model::{EdgeData, End, Tree, UNIT};
use crate::sql::Schema;
use crate::{layout, model, util};
use infinigram_draw::Size;

const ROW_H: f64 = 72.0;
const HEAD: f64 = 84.0;

/// The text had no tables in it. The message is for the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoTables;

impl fmt::Display for NoTables {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("No CREATE TABLE statements were found in that.")
    }
}

impl Error for NoTables {}

/// How the column of a foreign key limits the arrow that starts at it.
struct KeyColumn {
    /// No two rows share its value, so at most one row points from it.
    unique: bool,
    /// Every row has to point somewhere.
    required: bool,
}

/// A box with a new id. The fields come out in the order they are given, as the file keeps it.
fn tree(fields: Value) -> Tree {
    serde_json::from_value(fields).expect("a box made here is valid")
}

/// A database box, and the arrows inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaBox {
    /// The box, with its tables and their columns.
    pub tree: Tree,
    /// An arrow for each foreign key.
    pub edges: Vec<EdgeData>,
}

/// Makes a database box of tables, columns and allowed values, with an arrow for each foreign key.
///
/// # Errors
///
/// When the schema has no tables.
pub fn schema_to_box(schema: &Schema, name: &str) -> Result<SchemaBox, NoTables> {
    let Schema { tables, keys } = schema;
    if tables.is_empty() {
        return Err(NoTables);
    }
    let foreign: HashSet<(&str, &str)> = keys
        .iter()
        .map(|key| (key.from.as_str(), key.column.as_str()))
        .collect();
    let mut boxes: Vec<Tree> = Vec::with_capacity(tables.len());
    // By name, the place of each table's box.
    let mut table_at: HashMap<&str, usize> = HashMap::new();
    // By "table.column", the id of the column's box.
    let mut columns = HashMap::new();
    // By table and column.
    let mut key_columns = HashMap::new();
    for table_in in tables {
        let inner = HEAD + table_in.columns.len().max(1) as f64 * ROW_H + 24.0;
        let h = f64::max((200.0 * inner) / UNIT, 50.0);
        let mut table = tree(json!({
            "id": model::uid(), "kind": "table", "name": table_in.name, "desc": "", "code": "", "kids": [],
            "x": 0, "y": 0, "w": 200, "h": h,
        }));
        let height = table.interior_h();
        let top = f64::min(70.0, height * 0.2) + 14.0;
        let row = (height - top - 20.0) / table_in.columns.len().max(1) as f64;
        let pks = table_in.columns.iter().filter(|column| column.pk).count();
        for (i, column) in table_in.columns.iter().enumerate() {
            let is_foreign = foreign.contains(&(table_in.name.as_str(), column.name.as_str()));
            let flags: Vec<&str> = [column.pk.then_some("PK"), is_foreign.then_some("FK")]
                .into_iter()
                .flatten()
                .collect();
            let flags = flags.join(", ");
            let desc: Vec<&str> = [column.kind.as_str(), flags.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            let mut column_box = tree(json!({
                "id": model::uid(), "kind": "column", "name": column.name, "desc": desc.join(", "), "code": "", "kids": [],
                "x": 40, "y": top + i as f64 * row, "w": 920, "h": row - 8.0,
            }));
            if !column.values.is_empty() {
                // Zooming into a column shows the values it can take.
                let inside_h = column_box.interior_h();
                let n = column.values.len();
                let across = f64::max(1.0, f64::floor(if inside_h > 200.0 { 4.0 } else { 8.0 }));
                let cols = (across as usize).min(n);
                let rows = n.div_ceil(cols);
                let header = f64::min(70.0, inside_h * 0.2) + 4.0;
                let w = (UNIT - 20.0 * (cols + 1) as f64) / cols as f64;
                let h = util::clamp(
                    (inside_h - header - 4.0 * (rows + 1) as f64) / rows as f64,
                    1.0,
                    f64::MAX,
                );
                column_box.kids = column
                    .values
                    .iter()
                    .enumerate()
                    .map(|(j, v)| {
                        tree(json!({
                            "id": model::uid(), "kind": "state", "name": v, "desc": "", "code": "", "kids": [],
                            "shape": "pill",
                            "x": 20.0 + (j % cols) as f64 * (w + 20.0),
                            "y": header + 4.0 + (j / cols) as f64 * (h + 4.0),
                            "w": w, "h": h,
                        }))
                    })
                    .collect();
            }
            let key = format!("{}.{}", table_in.name, column.name);
            columns.insert(key, Arc::clone(&column_box.id));
            key_columns
                .entry((table_in.name.as_str(), column.name.as_str()))
                .or_insert(KeyColumn {
                    unique: column.unique || (column.pk && pks == 1),
                    required: column.required,
                });
            table.kids.push(column_box);
        }
        table_at.insert(&table_in.name, boxes.len());
        boxes.push(table);
    }

    let sizes: Vec<Size> = boxes.iter().map(|b| Size { w: b.w, h: b.h }).collect();
    let links: Vec<Link> = keys
        .iter()
        .filter_map(|key| {
            Some(Link {
                from: *table_at.get(key.from.as_str())?,
                to: *table_at.get(key.to.as_str())?,
            })
        })
        .collect();
    let plan = layout::arrange(&sizes, &links, 1.5, Direction::Across);
    let fit = (UNIT - 80.0) / plan.w;
    let height = f64::max(plan.h * fit + 134.0, 420.0);
    let pad = (height - 94.0 - plan.h * fit) / 2.0;
    let mut database = tree(json!({
        "id": model::uid(), "kind": "database", "name": name, "desc": format!("{} tables", tables.len()), "code": "",
        "kids": [], "shape": "cylinder", "x": 0, "y": 0, "w": UNIT, "h": height,
    }));
    let ids: Vec<_> = boxes.iter().map(|b| Arc::clone(&b.id)).collect();
    for (mut b, at) in boxes.into_iter().zip(&plan.at) {
        b.data.x = 40.0 + at.x * fit;
        b.data.y = 94.0 + pad / 2.0 + at.y * fit;
        b.data.w *= fit;
        b.data.h *= fit;
        database.kids.push(b);
    }

    let edges = keys
        .iter()
        .filter(|key| key.from != key.to)
        .filter_map(|key| {
            let from = columns.get(&format!("{}.{}", key.from, key.column))?;
            let to = match columns.get(&format!("{}.{}", key.to, key.target)) {
                Some(id) => id,
                None => &ids[*table_at.get(key.to.as_str())?],
            };
            let &KeyColumn { unique, required } =
                key_columns.get(&(key.from.as_str(), key.column.as_str()))?;
            let mut edge =
                EdgeData::new(model::uid(), Arc::clone(from), Arc::clone(to)).with_label("");
            edge.tail = Some(if unique { End::ZeroOne } else { End::ZeroMany });
            edge.head = Some(if required { End::One } else { End::ZeroOne });
            Some(edge)
        })
        .collect();
    Ok(SchemaBox {
        tree: database,
        edges,
    })
}
