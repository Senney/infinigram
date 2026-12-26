//! Turns a schema into boxes.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::model::{EdgeData, End, Tree, UNIT};
use crate::sql::Schema;
use crate::{layout, model, util};

const ROW_H: f64 = 72.0;
const HEAD: f64 = 84.0;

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

/// Makes a database box of tables, columns and allowed values, with an arrow for each foreign key.
pub fn schema_to_box(schema: &Schema, name: &str) -> Result<(Tree, Vec<EdgeData>), String> {
    let Schema { tables, keys } = schema;
    if tables.is_empty() {
        return Err("No CREATE TABLE statements were found in that.".into());
    }
    let foreign: HashSet<(&str, &str)> = keys
        .iter()
        .map(|k| (k.from.as_str(), k.column.as_str()))
        .collect();
    let mut boxes: Vec<Tree> = Vec::with_capacity(tables.len());
    // By name, the place of each table's box.
    let mut table_at: HashMap<&str, usize> = HashMap::new();
    // By "table.column", the id of the column's box.
    let mut columns = HashMap::new();
    // By table and column.
    let mut key_columns = HashMap::new();
    for t in tables {
        let inner = HEAD + t.columns.len().max(1) as f64 * ROW_H + 24.0;
        let h = f64::max((200.0 * inner) / UNIT, 50.0);
        let mut table = tree(json!({
            "id": model::uid(), "kind": "table", "name": t.name, "desc": "", "code": "", "kids": [],
            "x": 0, "y": 0, "w": 200, "h": h,
        }));
        let height = table.interior_h();
        let top = f64::min(70.0, height * 0.2) + 14.0;
        let row = (height - top - 20.0) / t.columns.len().max(1) as f64;
        let pks = t.columns.iter().filter(|c| c.pk).count();
        for (i, c) in t.columns.iter().enumerate() {
            let is_foreign = foreign.contains(&(t.name.as_str(), c.name.as_str()));
            let flags: Vec<&str> = [c.pk.then_some("PK"), is_foreign.then_some("FK")]
                .into_iter()
                .flatten()
                .collect();
            let flags = flags.join(", ");
            let desc: Vec<&str> = [c.kind.as_str(), flags.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            let mut col = tree(json!({
                "id": model::uid(), "kind": "column", "name": c.name, "desc": desc.join(", "), "code": "", "kids": [],
                "x": 40, "y": top + i as f64 * row, "w": 920, "h": row - 8.0,
            }));
            if !c.values.is_empty() {
                // Zooming into a column shows the values it can take.
                let ch = col.interior_h();
                let n = c.values.len();
                let across = f64::max(1.0, f64::floor(if ch > 200.0 { 4.0 } else { 8.0 }));
                let cols = (across as usize).min(n);
                let rows = n.div_ceil(cols);
                let hd = f64::min(70.0, ch * 0.2) + 4.0;
                let w = (UNIT - 20.0 * (cols + 1) as f64) / cols as f64;
                let h = util::clamp(
                    (ch - hd - 4.0 * (rows + 1) as f64) / rows as f64,
                    1.0,
                    f64::MAX,
                );
                col.kids = c
                    .values
                    .iter()
                    .enumerate()
                    .map(|(j, v)| {
                        tree(json!({
                            "id": model::uid(), "kind": "state", "name": v, "desc": "", "code": "", "kids": [],
                            "shape": "pill",
                            "x": 20.0 + (j % cols) as f64 * (w + 20.0),
                            "y": hd + 4.0 + (j / cols) as f64 * (h + 4.0),
                            "w": w, "h": h,
                        }))
                    })
                    .collect();
            }
            let key = format!("{}.{}", t.name, c.name);
            columns.insert(key.clone(), col.id.clone());
            key_columns
                .entry((t.name.as_str(), c.name.as_str()))
                .or_insert(KeyColumn {
                    unique: c.unique || (c.pk && pks == 1),
                    required: c.required,
                });
            table.kids.push(col);
        }
        table_at.insert(&t.name, boxes.len());
        boxes.push(table);
    }

    let sizes: Vec<(f64, f64)> = boxes.iter().map(|b| (b.w, b.h)).collect();
    let links: Vec<(usize, usize)> = keys
        .iter()
        .filter_map(|k| {
            Some((
                *table_at.get(k.from.as_str())?,
                *table_at.get(k.to.as_str())?,
            ))
        })
        .collect();
    let plan = layout::arrange(&sizes, &links, 1.5, true);
    let fit = (UNIT - 80.0) / plan.w;
    let height = f64::max(plan.h * fit + 134.0, 420.0);
    let pad = (height - 94.0 - plan.h * fit) / 2.0;
    let mut db = tree(json!({
        "id": model::uid(), "kind": "database", "name": name, "desc": format!("{} tables", tables.len()), "code": "",
        "kids": [], "shape": "cylinder", "x": 0, "y": 0, "w": UNIT, "h": height,
    }));
    let ids: Vec<_> = boxes.iter().map(|b| b.id.clone()).collect();
    for (mut b, at) in boxes.into_iter().zip(&plan.at) {
        b.data.x = 40.0 + at.x * fit;
        b.data.y = 94.0 + pad / 2.0 + at.y * fit;
        b.data.w *= fit;
        b.data.h *= fit;
        db.kids.push(b);
    }

    let edges = keys
        .iter()
        .filter(|k| k.from != k.to)
        .filter_map(|k| {
            let from = columns.get(&format!("{}.{}", k.from, k.column))?;
            let to = match columns.get(&format!("{}.{}", k.to, k.target)) {
                Some(id) => id,
                None => &ids[*table_at.get(k.to.as_str())?],
            };
            let &KeyColumn { unique, required } =
                key_columns.get(&(k.from.as_str(), k.column.as_str()))?;
            let mut e = EdgeData::new(model::uid(), from.clone(), to.clone()).with_label("");
            e.tail = Some(if unique { End::ZeroOne } else { End::ZeroMany });
            e.head = Some(if required { End::One } else { End::ZeroOne });
            Some(e)
        })
        .collect();
    Ok((db, edges))
}
