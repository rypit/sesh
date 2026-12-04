//! An action's arguments, checked against its declared input (specs/037
//! contract §3, §4 step 3): the JSON Schema subset sesh declares.
//!
//! Supported: `type` object (properties, required, no other keys), string
//! (minLength, maxLength), integer and number (minimum, maximum), boolean,
//! array (items, maxItems), and `enum`. An argument the input doesn't
//! name is refused: nothing an agent adds (`owner`, `approved`, `chosen`)
//! reaches a handler or the gate.

use serde_json::Value;

/// The first problem found: where (for the caller, which wrote it) and a
/// fixed word for what (for the audit log, which keeps no argument).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub at: String,
    pub what: &'static str,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.at, self.what)
    }
}

/// Checks `value` against `schema`.
pub fn validate(schema: &Value, value: &Value) -> Result<(), Problem> {
    check(schema, value, "input")
}

fn problem(at: &str, what: &'static str) -> Result<(), Problem> {
    Err(Problem {
        at: at.to_string(),
        what,
    })
}

fn check(schema: &Value, value: &Value, at: &str) -> Result<(), Problem> {
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        return if options.contains(value) {
            Ok(())
        } else {
            problem(at, "is not one of the allowed values")
        };
    }
    let ty = schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("object");
    let num = |k: &str| schema.get(k).and_then(Value::as_f64);
    match ty {
        "object" => {
            let Some(obj) = value.as_object() else {
                return problem(at, "must be an object");
            };
            let props = schema.get("properties").and_then(Value::as_object);
            if let Some(required) = schema.get("required").and_then(Value::as_array) {
                for r in required.iter().filter_map(Value::as_str) {
                    if !obj.contains_key(r) {
                        return problem(&format!("{at}.{r}"), "is required");
                    }
                }
            }
            for (k, v) in obj {
                match props.and_then(|p| p.get(k)) {
                    Some(s) => check(s, v, &format!("{at}.{k}"))?,
                    None => return problem(&format!("{at}.{k}"), "is not allowed"),
                }
            }
            Ok(())
        }
        "string" => {
            let Some(s) = value.as_str() else {
                return problem(at, "must be a string");
            };
            let len = s.chars().count() as f64;
            if num("minLength").is_some_and(|m| len < m) {
                return problem(at, "is too short");
            }
            if num("maxLength").is_some_and(|m| len > m) {
                return problem(at, "is too long");
            }
            Ok(())
        }
        "integer" | "number" => {
            let Some(n) = value.as_f64() else {
                return problem(at, "must be a number");
            };
            if ty == "integer" && n.fract() != 0.0 {
                return problem(at, "must be an integer");
            }
            if num("minimum").is_some_and(|m| n < m) || num("maximum").is_some_and(|m| n > m) {
                return problem(at, "is out of range");
            }
            Ok(())
        }
        "boolean" => {
            if value.is_boolean() {
                Ok(())
            } else {
                problem(at, "must be true or false")
            }
        }
        "array" => {
            let Some(items) = value.as_array() else {
                return problem(at, "must be an array");
            };
            if num("maxItems").is_some_and(|m| items.len() as f64 > m) {
                return problem(at, "has too many items");
            }
            if let Some(item_schema) = schema.get("items") {
                for (i, item) in items.iter().enumerate() {
                    check(item_schema, item, &format!("{at}[{i}]"))?;
                }
            }
            Ok(())
        }
        _ => problem(at, "has a type the gateway doesn't support"),
    }
}

/// A TypeScript type for `schema`.
pub fn typescript(schema: &Value) -> String {
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        return options
            .iter()
            .map(|o| o.to_string())
            .collect::<Vec<_>>()
            .join(" | ");
    }
    match schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("object")
    {
        "string" => "string".into(),
        "integer" | "number" => "number".into(),
        "boolean" => "boolean".into(),
        "array" => {
            let inner = schema
                .get("items")
                .map(typescript)
                .unwrap_or_else(|| "unknown".into());
            format!("Array<{inner}>")
        }
        "object" => {
            let required: Vec<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|r| r.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let Some(props) = schema.get("properties").and_then(Value::as_object) else {
                return "Record<string, never>".into();
            };
            let fields: Vec<String> = props
                .iter()
                .map(|(k, v)| {
                    let opt = if required.contains(&k.as_str()) {
                        ""
                    } else {
                        "?"
                    };
                    format!("{k}{opt}: {}", typescript(v))
                })
                .collect();
            format!("{{ {} }}", fields.join("; "))
        }
        _ => "unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({"type": "object", "required": ["query"], "properties": {
            "query": {"type": "string", "minLength": 1, "maxLength": 5},
            "limit": {"type": "integer", "minimum": 1, "maximum": 20},
            "units": {"enum": ["c", "f"]},
            "tags": {"type": "array", "maxItems": 2, "items": {"type": "string"}},
            "flag": {"type": "boolean"}
        }})
    }

    #[test]
    fn accepts_valid_input() {
        validate(
            &schema(),
            &json!({"query": "rain", "limit": 3, "units": "c", "tags": ["a"], "flag": true}),
        )
        .unwrap();
    }

    #[test]
    fn rejects_each_kind_of_bad_input_without_echoing_a_value() {
        for (bad, why) in [
            (json!({}), "is required"),
            (json!({"query": ""}), "is too short"),
            (json!({"query": "toolong"}), "is too long"),
            (json!({"query": "a", "limit": 2.5}), "must be an integer"),
            (json!({"query": "a", "limit": 99}), "is out of range"),
            (
                json!({"query": "a", "units": "k"}),
                "is not one of the allowed values",
            ),
            (
                json!({"query": "a", "tags": ["a", "b", "c"]}),
                "has too many items",
            ),
            (json!({"query": "a", "tags": [1]}), "must be a string"),
            (
                json!({"query": "a", "flag": "yes"}),
                "must be true or false",
            ),
            (json!({"query": "a", "owner": "ben"}), "is not allowed"),
            (json!({"query": "a", "approved": true}), "is not allowed"),
            (json!("query"), "must be an object"),
        ] {
            let p = validate(&schema(), &bad).unwrap_err();
            assert_eq!(p.what, why, "{bad}");
            for value in ["toolong", "ben", "yes", "k"] {
                assert!(!p.to_string().contains(value), "{p} echoes {value}");
            }
        }
    }
}
