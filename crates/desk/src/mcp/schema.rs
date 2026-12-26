//! Holds the arguments of a call against the schema of its tool.

use serde_json::{Map, Value, json};

pub(super) fn type_name(value: &Value) -> &'static str {
    match value {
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
            let checked = check(choice, value, at, &mut tried);
            if tried.is_empty() {
                return checked;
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
        let tag = |choice: &Value| choice["properties"]["do"]["const"].clone();
        if let Some(choice) = choices
            .iter()
            .find(|choice| map.get("do") == Some(&tag(choice)))
        {
            return check(choice, value, at, issues);
        }
        let all: Vec<String> = choices
            .iter()
            .filter_map(|choice| tag(choice).as_str().map(|text| format!("'{text}'")))
            .collect();
        issues.push(format!(
            "{}: Invalid discriminator value. Expected {}",
            below("do"),
            all.join(" | ")
        ));
        return Value::Null;
    }
    if let Some(options) = schema["enum"].as_array() {
        if let Some(checked) = value.filter(|checked| options.contains(checked)) {
            return checked.clone();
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
            let properties = schema["properties"].as_object().into_iter().flatten();
            for (key, inner) in properties {
                let given = map.get(key);
                if given.is_none()
                    && !required.is_some_and(|keys| keys.iter().any(|name| name == key))
                {
                    continue;
                }
                let checked = check(inner, given, &below(key), issues);
                kept.insert(key.clone(), checked);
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
                .filter(|&limit| (list.len() as u64) < limit)
            {
                fault(format!("Too small: expected array to have >={min} items"));
                return Value::Null;
            }
            if let Some(max) = schema["maxItems"]
                .as_u64()
                .filter(|&limit| list.len() as u64 > limit)
            {
                fault(format!("Too big: expected array to have <={max} items"));
                return Value::Null;
            }
            let each = list.iter().enumerate();
            each.map(|(i, item)| {
                check(&schema["items"], Some(item), &below(&i.to_string()), issues)
            })
            .collect()
        }
        Some("string") => {
            let Some(text) = value.and_then(Value::as_str) else {
                fault(wrong("string"));
                return Value::Null;
            };
            if let Some(constant) = schema.get("const") {
                return constant.clone();
            }
            let length = text.chars().count() as u64;
            if let Some(min) = schema["minLength"].as_u64().filter(|&limit| length < limit) {
                fault(format!(
                    "Too small: expected string to have >={min} characters"
                ));
            }
            if let Some(max) = schema["maxLength"].as_u64().filter(|&limit| length > limit) {
                fault(format!(
                    "Too big: expected string to have <={max} characters"
                ));
            }
            json!(text)
        }
        Some("boolean") => {
            if let Some(flag) = value.and_then(Value::as_bool) {
                json!(flag)
            } else {
                fault(wrong("boolean"));
                Value::Null
            }
        }
        Some(kind @ ("number" | "integer")) => {
            let Some(number) = value.and_then(Value::as_f64) else {
                fault(wrong("number"));
                return Value::Null;
            };
            let under = schema["minimum"].as_f64().filter(|&limit| number < limit);
            let over = schema["maximum"].as_f64().filter(|&limit| number > limit);
            if let Some(min) = under {
                fault(format!("Too small: expected number to be >={min}"));
            } else if let Some(max) = over {
                fault(format!("Too big: expected number to be <={max}"));
            } else if kind == "integer" && number.fract() != 0.0 {
                fault("Invalid input: expected int, received number".to_owned());
            }
            // Whole numbers are written without a point, as JavaScript writes them.
            if number.fract() == 0.0 && number.abs() < 9e15 {
                json!(number as i64)
            } else {
                json!(number)
            }
        }
        _ => Value::Null,
    }
}
