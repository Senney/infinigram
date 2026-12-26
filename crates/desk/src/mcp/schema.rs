//! Holds the arguments of a call against the schema of its tool.

use serde_json::{Map, Value, json};

pub(super) fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Holds a value against a schema, of the few kinds used here. Gives back what goes on to the app: only the keys that
/// the schema names, in its order. Faults are added to `issues`, worded as the TypeScript server words them.
pub(super) fn check(
    schema: &Value,
    value: Option<&Value>,
    at: &str,
    issues: &mut Vec<String>,
) -> Value {
    let mut fault = |why: String| {
        issues.push(if at.is_empty() {
            why
        } else {
            format!("{at}: {why}")
        });
    };
    let below = |key: &str| {
        if at.is_empty() {
            key.to_owned()
        } else {
            format!("{at}.{key}")
        }
    };
    let got = value.map_or("undefined", type_name);
    let wrong = |expected: &str| format!("Invalid input: expected {expected}, received {got}");

    if let Some(choices) = schema["anyOf"].as_array() {
        for choice in choices {
            let mut tried = Vec::new();
            let v = check(choice, value, at, &mut tried);
            if tried.is_empty() {
                return v;
            }
        }
        fault("Invalid input".to_owned());
        return Value::Null;
    }
    if let Some(choices) = schema["oneOf"].as_array() {
        let Some(map) = value.and_then(Value::as_object) else {
            fault(wrong("object"));
            return Value::Null;
        };
        let tag = |c: &Value| c["properties"]["do"]["const"].clone();
        if let Some(choice) = choices.iter().find(|c| map.get("do") == Some(&tag(c))) {
            return check(choice, value, at, issues);
        }
        let all: Vec<String> = choices
            .iter()
            .filter_map(|c| tag(c).as_str().map(|s| format!("'{s}'")))
            .collect();
        issues.push(format!(
            "{}: Invalid discriminator value. Expected {}",
            below("do"),
            all.join(" | ")
        ));
        return Value::Null;
    }
    if let Some(options) = schema["enum"].as_array() {
        if let Some(v) = value.filter(|v| options.contains(v)) {
            return v.clone();
        }
        let all: Vec<String> = options.iter().map(Value::to_string).collect();
        fault(format!("Invalid option: expected one of {}", all.join("|")));
        return Value::Null;
    }
    match schema["type"].as_str() {
        Some("object") => {
            let Some(map) = value.and_then(Value::as_object) else {
                fault(wrong("object"));
                return Value::Null;
            };
            let mut kept = Map::new();
            let required = schema["required"].as_array();
            for (key, inner) in schema["properties"].as_object().into_iter().flatten() {
                let given = map.get(key);
                if given.is_none() && !required.is_some_and(|r| r.iter().any(|k| k == key)) {
                    continue;
                }
                let v = check(inner, given, &below(key), issues);
                kept.insert(key.clone(), v);
            }
            Value::Object(kept)
        }
        Some("array") => {
            let Some(list) = value.and_then(Value::as_array) else {
                fault(wrong("array"));
                return Value::Null;
            };
            if let Some(min) = schema["minItems"]
                .as_u64()
                .filter(|&m| (list.len() as u64) < m)
            {
                fault(format!("Too small: expected array to have >={min} items"));
                return Value::Null;
            }
            if let Some(max) = schema["maxItems"]
                .as_u64()
                .filter(|&m| list.len() as u64 > m)
            {
                fault(format!("Too big: expected array to have <={max} items"));
                return Value::Null;
            }
            let each = list.iter().enumerate();
            each.map(|(i, v)| check(&schema["items"], Some(v), &below(&i.to_string()), issues))
                .collect()
        }
        Some("string") => {
            let Some(s) = value.and_then(Value::as_str) else {
                fault(wrong("string"));
                return Value::Null;
            };
            if let Some(c) = schema.get("const") {
                return c.clone();
            }
            let n = s.chars().count() as u64;
            if let Some(min) = schema["minLength"].as_u64().filter(|&m| n < m) {
                fault(format!(
                    "Too small: expected string to have >={min} characters"
                ));
            }
            if let Some(max) = schema["maxLength"].as_u64().filter(|&m| n > m) {
                fault(format!(
                    "Too big: expected string to have <={max} characters"
                ));
            }
            json!(s)
        }
        Some("boolean") => match value.and_then(Value::as_bool) {
            Some(b) => json!(b),
            None => {
                fault(wrong("boolean"));
                Value::Null
            }
        },
        Some(kind @ ("number" | "integer")) => {
            let Some(n) = value.and_then(Value::as_f64) else {
                fault(wrong("number"));
                return Value::Null;
            };
            let under = schema["minimum"].as_f64().filter(|&m| n < m);
            let over = schema["maximum"].as_f64().filter(|&m| n > m);
            if let Some(min) = under {
                fault(format!("Too small: expected number to be >={min}"));
            } else if let Some(max) = over {
                fault(format!("Too big: expected number to be <={max}"));
            } else if kind == "integer" && n.fract() != 0.0 {
                fault("Invalid input: expected int, received number".to_owned());
            }
            // Whole numbers are written without a point, as JavaScript writes them.
            if n.fract() == 0.0 && n.abs() < 9e15 {
                json!(n as i64)
            } else {
                json!(n)
            }
        }
        _ => Value::Null,
    }
}
