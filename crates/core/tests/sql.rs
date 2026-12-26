//! Replays `recordings/sql.json`, and feeds the reader odd and large input.

mod compare_json;

use std::collections::HashMap;
use std::time::Instant;

use compare_json::Rng;
use infinigram_core::schema::SchemaBox;
use infinigram_core::sql::Schema;
use infinigram_core::{schema, sql};
use serde_json::{Value, json};

fn as_json(s: &Schema) -> Value {
    json!({
        "tables": s.tables.iter().map(|t| json!({
            "name": t.name,
            "columns": t.columns.iter().map(|c| json!({
                "name": c.name, "type": c.kind, "pk": c.pk, "required": c.required, "unique": c.unique,
                "values": c.values.to_vec(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "keys": s.keys.iter()
            .map(|k| json!({"from": k.from, "column": k.column, "to": k.to, "target": k.target}))
            .collect::<Vec<_>>(),
    })
}

fn rename(n: &mut Value, ids: &mut HashMap<String, String>) {
    let new = format!("n{}", ids.len() + 1);
    ids.insert(n["id"].as_str().expect("a string").to_owned(), new.clone());
    n["id"] = json!(new);
    for k in n["kids"].as_array_mut().expect("a list") {
        rename(k, ids);
    }
}

fn boxes(schema: &Schema, name: &str) -> Result<(Value, Value), String> {
    let SchemaBox { tree: db, edges } =
        schema::schema_to_box(schema, name).map_err(|error| error.to_string())?;
    let mut db = serde_json::to_value(&db).expect("it can be written as JSON");
    let mut ids = HashMap::new();
    rename(&mut db, &mut ids);
    let mut edges = serde_json::to_value(&edges).expect("it can be written as JSON");
    for (i, e) in edges.as_array_mut().expect("a list").iter_mut().enumerate() {
        e["id"] = json!(format!("e{}", i + 1));
        for end in ["from", "to"] {
            e[end] = json!(ids[e[end].as_str().expect("a string")]);
        }
    }
    Ok((db, edges))
}

#[test]
fn recorded_schemas() {
    let (_, cases) = compare_json::recording("sql.json");
    let mut wrong = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().expect("a string");
        let schema = sql::parse_sql(c["sql"].as_str().expect("a string"));
        if let Some(d) = compare_json::differ(&as_json(&schema), &c["schema"], "schema") {
            wrong.push(format!("{name}: {d}"));
            continue;
        }
        let got = match boxes(&schema, c["given"].as_str().unwrap_or("Database")) {
            Ok((db, edges)) => json!({"box": db, "edges": edges}),
            Err(e) => json!({"error": e}),
        };
        let want = match c.get("error") {
            Some(e) => json!({"error": e}),
            None => json!({"box": c["box"], "edges": c["edges"]}),
        };
        if let Some(d) = compare_json::differ(&got, &want, "") {
            wrong.push(format!("{name}: {d}"));
        }
    }
    compare_json::report(cases.len(), wrong);
}

#[test]
fn odd_input_does_not_panic() {
    const PIECES: &[&str] = &[
        "CREATE ",
        "TABLE ",
        "ALTER ",
        "ADD ",
        "TYPE ",
        "AS ",
        "ENUM",
        "IF ",
        "PRIMARY ",
        "FOREIGN ",
        "KEY ",
        "REFERENCES ",
        "CHECK ",
        "CONSTRAINT ",
        "UNIQUE ",
        "IN ",
        "NOT ",
        "NULL ",
        "GO ",
        "INDEX ",
        "COLUMN ",
        "a",
        "b",
        "key",
        " ",
        "(",
        ")",
        ",",
        ";",
        ".",
        "'",
        "\"",
        "`",
        "[",
        "]",
        "$",
        "$$",
        "$a$",
        "--",
        "#",
        "/*",
        "*/",
        "\\",
        "\n",
        "é",
        "😀",
        "\u{2028}",
        "1",
        "2.5",
        "=",
    ];
    let mut r = Rng(7);
    for _ in 0..20000 {
        let text = r.text(PIECES, 60);
        let schema = sql::parse_sql(&text);
        let _ = schema::schema_to_box(&schema, "Database");
        let _ = sql::parse_sql(&format!("CREATE TABLE a ({text}); ALTER TABLE a {text}"));
    }
}

/// Text that would make a reader which looks ahead again and again take many minutes.
#[test]
fn time_grows_with_length() {
    use std::fmt::Write as _;

    let mut schema = String::new();
    let mut i = 0;
    while schema.len() < 5_000_000 {
        writeln!(
            schema,
            "CREATE TABLE shop.t{i} (id bigint PRIMARY KEY, parent_id bigint NOT NULL REFERENCES t{}(id), \
             state varchar(20) DEFAULT 'new' CHECK (state IN ('new', 'old')), note text);",
            i / 2
        )
        .expect("a String takes all that is written");
        i += 1;
    }
    let start = Instant::now();
    let read = sql::parse_sql(&schema);
    assert_eq!((read.tables.len(), read.keys.len()), (i, i));
    println!("5 MB schema of {i} tables: {:?}", start.elapsed());

    let n = 1_000_000;
    let hard = [
        format!("'{}", "\\'".repeat(n)),
        "[a".repeat(n),
        (0..200_000).fold(String::new(), |mut tags, i| {
            write!(tags, "$t{i}$ ").expect("a String takes all that is written");
            tags
        }),
        "/* ".repeat(n),
        format!("CREATE TABLE a ({}(x))", "CHECK ".repeat(n)),
        format!("CREATE TABLE a (b c {}(x))", "CHECK ".repeat(n)),
        format!("CREATE TABLE a (b c {})", "REFERENCES . ".repeat(n / 4)),
        format!(
            "CREATE TABLE a (b c {})",
            ". REFERENCES . . . ".repeat(n / 8)
        ),
        format!("CREATE TABLE a ({})", "b int, ".repeat(n / 4)),
        format!(
            "CREATE TABLE a (CHECK ({} IN ('x')), {})",
            "z ".repeat(n / 4),
            "b int, ".repeat(n / 8)
        ),
        format!(
            "CREATE TABLE a ({} PRIMARY KEY (b))",
            "b int REFERENCES a, ".repeat(n / 8)
        ),
        "CREATE TABLE ".repeat(n / 4),
        "(".repeat(n),
    ];
    for text in hard {
        let start = Instant::now();
        sql::parse_sql(&text);
        let took = start.elapsed();
        assert!(took.as_secs() < 10, "{took:?} for {}…", &text[..40]);
    }
}
