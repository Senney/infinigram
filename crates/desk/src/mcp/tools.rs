//! The list of tools that AI apps are told about.

use infinigram_core::kinds;
use infinigram_core::library::{COLORS, KINDS, LIBRARY};
use serde_json::{Map, Value, json};

/// A schema for text of at most `max` characters.
fn text(max: u32) -> Value {
    json!({ "type": "string", "maxLength": max })
}

fn about(mut schema: Value, description: &str) -> Value {
    schema["description"] = json!(description);
    schema
}

/// An object schema. A key that ends in `?` may be left out.
fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for (key, schema) in fields {
        let name = key.trim_end_matches('?');
        if name == key {
            required.push(name);
        }
        properties.insert(name.to_owned(), schema);
    }
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

/// The list of tools, with their input schemas.
pub(super) fn list() -> Value {
    let a_box = || {
        about(
            text(2000),
            "A box: \"#id\" as other tools print it, a name, or the end of a path such as \"Orders service / Checkout\"",
        )
    };
    let mut types: Vec<&str> = Vec::new();
    let shapes = LIBRARY
        .iter()
        .flat_map(|group| group.rows.iter().map(|row| row.label));
    let kinds = KINDS
        .iter()
        .filter(|listed| kinds::is_suggestable(listed.kind))
        .map(|listed| listed.label);
    let names = shapes.chain(kinds);
    for name in names {
        if !types.contains(&name) {
            types.push(name);
        }
    }
    let mut colors: Vec<Value> = COLORS
        .iter()
        .map(|swatch| json!(swatch.color.as_str()))
        .collect();
    colors.push(json!("none"));

    let kind = || about(text(60), &format!("One of: {}", types.join(", ")));
    let color = || {
        about(
            json!({ "type": "string", "enum": colors }),
            "Leave out unless colour means something in this diagram",
        )
    };
    let icon = || {
        about(
            text(60),
            "A Lucide icon name, such as \"shield-check\". Most types already have a fitting icon",
        )
    };
    let near = || {
        about(
            a_box(),
            "Put it next to this box, which must be in the same place",
        )
    };
    let end = || {
        about(
            json!({ "type": "string", "enum": ["none", "arrow", "open", "triangle", "diamond", "one", "zero-one", "many", "zero-many"] }),
            "triangle: inherits. diamond: made of. one, zero-one, many, zero-many: how many rows, for database relationships",
        )
    };
    let description = || {
        about(
            text(4000),
            "A short line shown under the name. For a column, method or field: its type",
        )
    };
    let code = || {
        about(
            text(40000),
            "Code or longer notes, shown when zoomed in. Only for boxes with nothing inside",
        )
    };
    let name = || json!({ "type": "string", "minLength": 1, "maxLength": 2000 });
    let flag = || json!({ "type": "boolean" });
    let number = || json!({ "type": "number" });
    let route = || {
        about(
            json!({ "type": "array", "maxItems": 40, "items": { "anyOf": [
                object([
                    ("beside", about(a_box(), "A box to pass, or one of the two ends to choose the side where the arrow leaves or arrives")),
                    ("side", json!({ "type": "string", "enum": ["above", "below", "left", "right"] })),
                ]),
                object([("x", number()), ("y", number())]),
            ] } }),
            "The way the line takes, as places it passes in order, from the start of the arrow to its end. Only needed when the automatic path is not good enough. \
             Either a side of a box, which is easiest and the only good way for boxes this same list adds, moves or tidies; or x and y, in the smallest box that holds both ends, which read gives sizes and positions for. \
             The line has level and upright pieces, and gets a corner between two places that are not in line. To fix the whole path, give every corner. An empty list makes it automatic again",
        )
    };
    let action = |name: &str| json!({ "type": "string", "const": name });
    let arrow = || text(100);
    let change = json!({ "oneOf": [
        object([
            ("do", action("add")),
            ("in", about(a_box(), "The box to put it in, or the outermost box for the top level. Can be the key of a box added earlier in this list")),
            ("name", name()),
            ("key?", about(text(60), "A short name of your own, so later changes in this list can refer to this new box")),
            ("type?", kind()),
            ("description?", description()),
            ("code?", code()),
            ("near?", near()),
            ("icon?", icon()),
            ("color?", color()),
        ]),
        object([
            ("do", action("set")),
            ("box", a_box()),
            ("name?", name()),
            ("type?", kind()),
            ("description?", description()),
            ("code?", code()),
            ("icon?", icon()),
            ("color?", color()),
        ]),
        object([
            ("do", action("move")),
            ("box", a_box()),
            ("in", about(a_box(), "The box to move it into")),
            ("near?", near()),
        ]),
        object([
            ("do", action("connect")),
            ("from", a_box()),
            ("to", a_box()),
            ("label?", text(400)),
            ("dashed?", flag()),
            ("tail?", end()),
            ("head?", end()),
            ("path?", route()),
        ]),
        object([
            ("do", action("set_arrow")),
            ("arrow", about(arrow(), "The arrow id, as read prints it")),
            ("label?", text(400)),
            ("dashed?", flag()),
            ("tail?", end()),
            ("head?", end()),
            ("path?", route()),
        ]),
        object([
            ("do", action("delete")),
            ("box?", a_box()),
            ("arrow?", about(arrow(), "An arrow id. Give either this or a box")),
        ]),
        object([
            ("do", action("tidy")),
            ("in", about(a_box(), "Lay out everything directly inside this box again")),
        ]),
    ] });

    let tool = |name: &str, title: &str, description: &str, mut input: Value, hints: Value| {
        input["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
        json!({ "name": name, "title": title, "description": description, "inputSchema": input, "annotations": hints })
    };
    let look = || json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        tool(
            "outline",
            "Read the diagram",
            "Lists the boxes inside a box, level by level, and the arrows among them. Without a box, starts from the whole diagram. Start here.",
            object([
                ("box?", a_box()),
                (
                    "depth?",
                    about(
                        json!({ "type": "integer", "minimum": 1, "maximum": 6 }),
                        "How many levels down. 2 if left out"
                    )
                ),
            ]),
            look(),
        ),
        tool(
            "find",
            "Search the diagram",
            "Finds boxes at any depth by name, description or code, and gives the path to each.",
            object([
                ("text", text(400)),
                (
                    "type?",
                    about(text(60), "Only this type, such as Service, Table or Class")
                ),
            ]),
            look(),
        ),
        tool(
            "read",
            "Read one box",
            "Everything about one box: description, code, what is directly inside and where, every arrow to or from it or between the boxes in it, with arrow ids, the paths arrows were given, and the boxes they pass behind.",
            object([("box", a_box())]),
            look(),
        ),
        tool(
            "picture",
            "See a box",
            "A picture of one box and what is in it. If a suggestion is waiting, the picture includes it, so this is how to check your layout.",
            object([("box?", a_box())]),
            look(),
        ),
        tool(
            "show",
            "Show the person a box",
            "Moves the view in the app to a box, to point something out. Does not change the diagram.",
            object([("box", a_box())]),
            json!({ "readOnlyHint": true, "openWorldHint": false, "idempotentHint": true }),
        ),
        tool(
            "suggest_changes",
            "Suggest changes",
            "Shows the person a set of changes in the app, to accept or reject as a whole. The diagram stays as it is until they accept. If any change does not work, none are shown. The app works out positions.",
            object([
                (
                    "summary",
                    about(
                        text(600),
                        "One or two plain sentences for the person: what this does and why"
                    )
                ),
                (
                    "changes",
                    about(
                        json!({ "type": "array", "minItems": 1, "maxItems": 500, "items": change }),
                        "Carried out in order, except that deletions come last"
                    )
                ),
                (
                    "replace?",
                    about(
                        flag(),
                        "Put this in place of a suggestion that is still waiting"
                    )
                ),
            ]),
            json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }),
        ),
        tool(
            "suggestion_status",
            "Check a suggestion",
            "Whether the person accepted or rejected the latest suggestion.",
            object([(
                "wait_seconds?",
                about(
                    json!({ "type": "number", "minimum": 0, "maximum": 50 }),
                    "Wait up to this long for an answer"
                )
            )]),
            look(),
        ),
        tool(
            "export_html",
            "Export as interactive HTML",
            "Saves the whole open diagram, at every level, as one read-only HTML file that anyone can explore in a browser, offline. Use it only when the person asks for an export. Gives back the path. A waiting suggestion is not included.",
            object([
                (
                    "path?",
                    about(
                        text(1000),
                        "Full path of the file on this computer, ending in .html, in a folder that exists. If left out, a new file in the Downloads folder"
                    )
                ),
                (
                    "replace?",
                    about(
                        flag(),
                        "Export over an earlier export at that path. Other files are never replaced"
                    )
                ),
            ]),
            json!({ "readOnlyHint": false, "destructiveHint": true, "openWorldHint": false }),
        ),
    ])
}
