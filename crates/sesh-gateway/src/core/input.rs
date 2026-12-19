//! An action's arguments (specs/037 contract §3, §4 step 3): a Rust type
//! the action declares ([`Args`]), its JSON Schema derived from that type
//! ([`schema_of`], in the subset below), the arguments checked against the
//! schema and then deserialised into the type, both by the kernel before
//! the handler runs. One type, so what the agent is shown and what the
//! handler reads cannot disagree; a type whose schema uses anything the
//! gateway doesn't check is refused ([`subset`]), by the conformance walk.
//! An agent's tool list shows that schema without a text's and a list's
//! bounds ([`listed`]; ADR 0048): the same shape, less said, and the
//! kernel checks the whole of it all the same.
//!
//! Supported: `type` object (properties, required, no other keys), string
//! (minLength, maxLength), integer and number (minimum, maximum), boolean,
//! array (items, maxItems), and `enum`; and one list of types, of plain
//! values only (a spreadsheet's cell: text, a number or true/false,
//! [`Cell`]), each checked as its own type. An argument the input doesn't
//! name is refused: nothing an agent adds (`owner`, `approved`, `chosen`)
//! reaches a handler or the gate.

use super::cx::{Cx, Outcome, Refusal};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};

/// An action's argument type: deserialised from its checked arguments,
/// its schema derived from it. Derive both, with
/// `#[serde(deny_unknown_fields)]`, and bound each string, number and
/// list with `#[schemars(length(..))]`, `range(..)`.
pub trait Args: serde::de::DeserializeOwned + schemars::JsonSchema {}
impl<T: serde::de::DeserializeOwned + schemars::JsonSchema> Args for T {}

/// No arguments.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

/// A typed handler, as a feature writes it.
pub type TypedFn<T> = for<'a, 'c> fn(&'a mut Cx<'c>, T) -> BoxFuture<'a, Result<Outcome, Refusal>>;

/// The types a list of types may name: plain values only.
const PLAIN: &[&str] = &["string", "number", "integer", "boolean"];

/// One plain value an agent supplies where text, a number or true/false
/// may stand (a spreadsheet's cell). Its schema is the one list of types
/// the subset holds; text is at most `CELL_CHARS` characters, and stays
/// text whatever it starts with.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// The most characters of one cell's text.
pub const CELL_CHARS: u32 = 32_767;

impl schemars::JsonSchema for Cell {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Cell".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": ["string", "number", "boolean"],
            "maxLength": CELL_CHARS,
        })
    }
}

/// The keywords sesh's subset holds, beside `type` and `enum`.
const KEPT: &[&str] = &[
    "properties",
    "required",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "items",
    "maxItems",
    "description",
];
/// The keywords a derived schema carries that check nothing here: what a
/// value may be is said by the rest, and the type's own deserialising.
const DROPPED: &[&str] = &[
    "$schema",
    "title",
    "format",
    "default",
    "additionalProperties",
];

/// `T`'s schema in sesh's subset: derived, every sub-schema inline.
pub fn schema_of<T: schemars::JsonSchema>() -> Result<Value, String> {
    let schema = schemars::generate::SchemaSettings::draft07()
        .with(|s| {
            s.inline_subschemas = true;
            s.meta_schema = None;
        })
        .into_generator()
        .into_root_schema_for::<T>();
    let mut v = subset(schema.to_value(), "input")?;
    // The type's own doc comment is the author's, not the agent's: an
    // action's words are its `about`.
    if let Some(o) = v.as_object_mut() {
        o.remove("description");
    }
    Ok(v)
}

/// A derived schema in sesh's subset: what checks nothing dropped, an
/// optional value's `null` dropped (an argument is left out, never null),
/// and anything the gateway can't check refused, naming where.
pub fn subset(v: Value, at: &str) -> Result<Value, String> {
    let Value::Object(o) = v else {
        return Err(format!("{at} is not a schema"));
    };
    let mut out = Map::new();
    for (k, v) in o {
        match k.as_str() {
            k if DROPPED.contains(&k) => {}
            "type" => {
                let t = match v {
                    Value::String(t) => t,
                    Value::Array(ts) => {
                        let ts: Vec<&str> = ts
                            .iter()
                            .filter_map(Value::as_str)
                            .filter(|t| *t != "null")
                            .collect();
                        match ts.as_slice() {
                            [one] => one.to_string(),
                            // Several plain values: each is checked as
                            // itself, and nothing in them is a schema.
                            many if !many.is_empty() && many.iter().all(|t| PLAIN.contains(t)) => {
                                out.insert("type".into(), json!(many));
                                continue;
                            }
                            _ => return Err(format!("{at} may be of several types")),
                        }
                    }
                    _ => return Err(format!("{at}'s type is not a name")),
                };
                out.insert("type".into(), Value::String(t));
            }
            "enum" => {
                let opts: Vec<Value> = v
                    .as_array()
                    .ok_or_else(|| format!("{at}'s enum is not a list"))?
                    .iter()
                    .filter(|x| !x.is_null())
                    .cloned()
                    .collect();
                out.insert("enum".into(), Value::Array(opts));
            }
            "properties" => {
                let mut props = Map::new();
                for (name, p) in v.as_object().cloned().unwrap_or_default() {
                    props.insert(name.clone(), subset(p, &format!("{at}.{name}"))?);
                }
                out.insert(k, Value::Object(props));
            }
            "items" => {
                out.insert(k, subset(v, &format!("{at}[]"))?);
            }
            k if KEPT.contains(&k) => {
                out.insert(k.to_string(), v);
            }
            other => {
                return Err(format!(
                    "{at} uses `{other}`, which the gateway doesn't check"
                ));
            }
        }
    }
    if out.contains_key("enum") {
        out.remove("type");
    }
    Ok(Value::Object(out))
}

/// The bounds an agent's tool list leaves out (ADR 0048): a text's
/// length and a list's. The kernel checks them all the same.
const UNLISTED: &[&str] = &["minLength", "maxLength", "maxItems"];

/// A schema as an agent's tool lists it (specs/047 FR-001; ADR 0048):
/// `schema` without a text's and a list's bounds, at every depth, and
/// otherwise the same. It only ever leaves a bound out, so what is
/// listed is always something [`validate`] accepts in shape. Only the
/// tool list uses it: arguments are checked against `schema` itself.
pub fn listed(schema: &Value) -> Value {
    let Value::Object(o) = schema else {
        return schema.clone();
    };
    let mut out = Map::new();
    for (k, v) in o {
        match k.as_str() {
            k if UNLISTED.contains(&k) => {}
            // An argument's name is never a keyword, whatever it is.
            "properties" => {
                let props = v.as_object().cloned().unwrap_or_default();
                out.insert(
                    k.clone(),
                    Value::Object(props.iter().map(|(n, p)| (n.clone(), listed(p))).collect()),
                );
            }
            "items" => {
                out.insert(k.clone(), listed(v));
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// The schema of a typed handler's arguments.
pub fn schema_from<T: Args>(_: TypedFn<T>) -> Result<Value, String> {
    schema_of::<T>()
}

/// Whether `args` deserialise into a typed handler's arguments: the fixed
/// word for what went wrong, never a value.
pub fn take_from<T: Args>(_: TypedFn<T>, args: &Value) -> Result<(), Problem> {
    serde_json::from_value::<T>(args.clone())
        .map(|_| ())
        .map_err(|_| Problem {
            at: "input".into(),
            what: "doesn't fit the action's arguments",
            bound: None,
        })
}

/// A typed handler's arguments, deserialised (the kernel has checked them).
pub fn args_for<T: Args>(_: TypedFn<T>, args: Value) -> Result<T, Refusal> {
    serde_json::from_value(args).map_err(|_| {
        Refusal::Invalid(crate::core::declare::Words::new(
            "The arguments don't fit this action.",
        ))
    })
}

/// A typed check, as a feature writes it (`Change::check`).
pub type TypedCheck<T> = for<'a, 'c> fn(&'a mut Cx<'c>, T) -> BoxFuture<'a, Result<(), Refusal>>;

/// A typed check's arguments, deserialised (the kernel has checked them).
pub fn check_args_for<T: Args>(_: TypedCheck<T>, args: Value) -> Result<T, Refusal> {
    serde_json::from_value(args).map_err(|_| {
        Refusal::Invalid(crate::core::declare::Words::new(
            "The arguments don't fit this action.",
        ))
    })
}

/// A change's check as the declaration holds it, from a typed function:
/// `check: Some(checked!(check_add))`.
#[macro_export]
macro_rules! checked {
    ($f:path) => {{
        let check: $crate::core::declare::Check =
            |cx, args| match $crate::core::input::check_args_for($f, args) {
                Ok(a) => $f(cx, a),
                Err(r) => Box::pin(async move { Err(r) }),
            };
        check
    }};
}
pub use crate::checked;

/// A typed "does this call ask?", as a feature writes it (`Ask::Reading`).
pub type TypedAsks<T> = for<'a, 'c> fn(&'a mut Cx<'c>, T) -> BoxFuture<'a, Result<bool, Refusal>>;

/// Its arguments, deserialised (the kernel has checked them).
pub fn asks_args_for<T: Args>(_: TypedAsks<T>, args: Value) -> Result<T, Refusal> {
    serde_json::from_value(args).map_err(|_| {
        Refusal::Invalid(crate::core::declare::Words::new(
            "The arguments don't fit this action.",
        ))
    })
}

/// Whether a change's call asks, as the declaration holds it, from a typed
/// function of the handler's arguments' type:
/// `ask: Ask::Reading(PROMPT, asks!(first_login))`.
#[macro_export]
macro_rules! asks {
    ($f:path) => {{
        let asks: $crate::core::declare::Asks =
            |cx, args| match $crate::core::input::asks_args_for($f, args) {
                Ok(a) => $f(cx, a),
                Err(r) => Box::pin(async move { Err(r) }),
            };
        asks
    }};
}
pub use crate::asks;

/// A typed "what does this listed row change now?" (`Listing::before`).
pub type TypedBefore<T> =
    for<'a, 'c> fn(&'a mut Cx<'c>, T) -> BoxFuture<'a, Result<crate::core::declare::Now, Refusal>>;

/// Its arguments, deserialised (the kernel has checked them).
pub fn before_args_for<T: Args>(_: TypedBefore<T>, args: Value) -> Result<T, Refusal> {
    serde_json::from_value(args).map_err(|_| {
        Refusal::Invalid(crate::core::declare::Words::new(
            "The arguments don't fit this action.",
        ))
    })
}

/// A listing's reader, as the declaration holds it, from a typed
/// function of the handler's arguments' type: `before: before!(now_of)`.
#[macro_export]
macro_rules! before {
    ($f:path) => {{
        let before: $crate::core::declare::Before =
            |cx, args| match $crate::core::input::before_args_for($f, args) {
                Ok(a) => $f(cx, a),
                Err(r) => Box::pin(async move { Err(r) }),
            };
        before
    }};
}
pub use crate::before;

/// A typed "what is this ask about?", as a feature writes it
/// (`Prompt::about`).
pub type TypedAbout<T> =
    for<'a, 'c> fn(
        &'a mut Cx<'c>,
        T,
    ) -> BoxFuture<'a, Result<Vec<crate::core::declare::Described>, Refusal>>;

/// Its arguments, deserialised (the kernel has checked them).
pub fn about_args_for<T: Args>(_: TypedAbout<T>, args: Value) -> Result<T, Refusal> {
    serde_json::from_value(args).map_err(|_| {
        Refusal::Invalid(crate::core::declare::Words::new(
            "The arguments don't fit this action.",
        ))
    })
}

/// What an ask is about, as the declaration holds it, from a typed
/// function of the handler's arguments' type:
/// `about: Some(about!(about_cancel))`.
#[macro_export]
macro_rules! about {
    ($f:path) => {{
        let about: $crate::core::declare::About =
            |cx, args| match $crate::core::input::about_args_for($f, args) {
                Ok(a) => $f(cx, a),
                Err(r) => Box::pin(async move { Err(r) }),
            };
        about
    }};
}
pub use crate::about;

/// A typed handler as the declaration holds it: its schema, the check
/// that arguments fit its type, and the handler behind every surface,
/// all from the one function, so they cannot disagree.
///
/// `run: typed!(actions::remember)`, where `remember` is
/// `fn(&mut Cx, Remember) -> BoxFuture<…>` and `Remember: Args`.
#[macro_export]
macro_rules! typed {
    ($f:path) => {
        $crate::core::declare::Run {
            schema: || $crate::core::input::schema_from($f),
            take: |args| $crate::core::input::take_from($f, args),
            handler: |cx, args| match $crate::core::input::args_for($f, args) {
                Ok(a) => $f(cx, a),
                Err(r) => Box::pin(async move { Err(r) }),
            },
        }
    };
}
pub use crate::typed;

/// The first problem found: where (for the caller, which wrote it), a
/// fixed word for what (for the audit log, which keeps no argument) and,
/// for a text or a list past its bound, the bound (for the caller, whose
/// tool list doesn't show it: ADR 0048 d5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub at: String,
    pub what: &'static str,
    pub bound: Option<Bound>,
}

/// A text's or a list's bound, as the action's type declares it: a
/// number of the schema's, never anything of an argument's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    AtLeastChars(u64),
    AtMostChars(u64),
    AtMostItems(u64),
}

impl std::fmt::Display for Bound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let chars = |n: &u64| if *n == 1 { "character" } else { "characters" };
        match self {
            Bound::AtLeastChars(n) => write!(f, "at least {n} {}", chars(n)),
            Bound::AtMostChars(n) => write!(f, "at most {n} {}", chars(n)),
            Bound::AtMostItems(n) => write!(f, "at most {n}"),
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.at, self.what)?;
        match &self.bound {
            Some(b) => write!(f, ": {b}"),
            None => Ok(()),
        }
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
        bound: None,
    })
}

fn past(at: &str, what: &'static str, bound: Bound) -> Result<(), Problem> {
    Err(Problem {
        at: at.to_string(),
        what,
        bound: Some(bound),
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
    if let Some(ts) = schema.get("type").and_then(Value::as_array) {
        // A plain value of one of the types listed, checked as that type.
        let of = match value {
            Value::String(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
            Value::Number(_) => "number",
            _ => return problem(at, "must be text, a number or true or false"),
        };
        let named = |t: &str| ts.iter().any(|x| x == t);
        let ty = match of {
            "integer" if !named("integer") => "number",
            t => t,
        };
        if !named(ty) {
            return problem(at, "is not of a type it may be");
        }
        let mut one = schema.clone();
        one["type"] = json!(ty);
        return check(&one, value, at);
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
            if let Some(m) = num("minLength").filter(|m| len < *m) {
                return past(at, "is too short", Bound::AtLeastChars(m as u64));
            }
            if let Some(m) = num("maxLength").filter(|m| len > *m) {
                return past(at, "is too long", Bound::AtMostChars(m as u64));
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
            if let Some(m) = num("maxItems").filter(|m| items.len() as f64 > *m) {
                return past(at, "has too many items", Bound::AtMostItems(m as u64));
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

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Find {
        /// The question.
        #[schemars(length(min = 1, max = 5))]
        query: String,
        #[schemars(range(min = 1, max = 20))]
        limit: Option<u32>,
        units: Option<Units>,
        #[schemars(length(max = 2))]
        tags: Vec<String>,
        #[serde(default)]
        flag: bool,
    }

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[allow(dead_code)]
    enum Units {
        C,
        F,
    }

    #[test]
    fn an_actions_schema_is_derived_from_its_type_in_the_subset() {
        let s = schema_of::<Find>().unwrap();
        assert_eq!(
            s,
            json!({"type": "object", "required": ["query", "tags"], "properties": {
                "query": {"type": "string", "minLength": 1, "maxLength": 5, "description": "The question."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20},
                "units": {"enum": ["c", "f"]},
                "tags": {"type": "array", "maxItems": 2, "items": {"type": "string"}},
                "flag": {"type": "boolean"}
            }})
        );
        // What the schema lets through, the type takes; what it refuses
        // never reaches the type.
        let ok = json!({"query": "rain", "limit": 3, "units": "c", "tags": ["a"]});
        validate(&s, &ok).unwrap();
        serde_json::from_value::<Find>(ok).unwrap();
        for bad in [
            json!({"query": "rain", "tags": [], "limit": null}),
            json!({"query": "rain", "tags": [], "units": "k"}),
            json!({"query": "rain", "tags": [], "owner": "ben"}),
        ] {
            assert!(validate(&s, &bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_cell_is_text_a_number_or_true_or_false_each_checked_as_itself() {
        #[derive(serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Sheet {
            #[schemars(length(max = 3))]
            rows: Vec<Vec<Cell>>,
        }
        let s = schema_of::<Sheet>().unwrap();
        assert_eq!(
            s["properties"]["rows"]["items"]["items"],
            json!({"type": ["string", "number", "boolean"], "maxLength": CELL_CHARS})
        );
        let ok = json!({"rows": [["=SUM(A1)", 3, 2.5, true]]});
        validate(&s, &ok).unwrap();
        let sheet: Sheet = serde_json::from_value(ok).unwrap();
        assert_eq!(
            sheet.rows[0],
            [
                Cell::Text("=SUM(A1)".into()),
                Cell::Number(3.0),
                Cell::Number(2.5),
                Cell::Bool(true)
            ],
            "text stays text, whatever it starts with"
        );
        for bad in [
            json!({"rows": [[null]]}),
            json!({"rows": [[{"f": "x"}]]}),
            json!({"rows": [[["nested"]]]}),
            json!({"rows": [["x".repeat(CELL_CHARS as usize + 1)]]}),
        ] {
            assert!(validate(&s, &bad).is_err(), "{bad}");
        }
        // Only plain values may be listed together.
        let mixed = json!({"type": ["string", "object"]});
        assert!(subset(mixed, "x").is_err());
    }

    #[test]
    fn a_type_the_gateway_cant_check_is_refused_naming_where() {
        #[derive(serde::Deserialize, schemars::JsonSchema)]
        #[allow(dead_code)]
        struct Loose {
            #[schemars(regex(pattern = "^a"))]
            name: String,
        }
        #[derive(serde::Deserialize, schemars::JsonSchema)]
        #[allow(dead_code)]
        #[serde(untagged)]
        enum Either {
            A(String),
            B(u32),
        }
        #[derive(serde::Deserialize, schemars::JsonSchema)]
        #[allow(dead_code)]
        struct Holds {
            either: Either,
        }
        let e = schema_of::<Loose>().unwrap_err();
        assert!(e.contains("input.name uses `pattern`"), "{e}");
        let e = schema_of::<Holds>().unwrap_err();
        assert!(e.contains("input.either uses `anyOf`"), "{e}");
        assert_eq!(schema_of::<NoArgs>().unwrap(), json!({"type": "object"}));
    }

    #[test]
    fn the_listed_schema_leaves_out_text_and_list_bounds_and_nothing_else() {
        // specs/047 FR-001; ADR 0048 d1, d4
        let full = json!({"type": "object", "required": ["query"], "properties": {
            "query": {"type": "string", "minLength": 1, "maxLength": 5, "description": "The question."},
            "limit": {"type": "integer", "minimum": 1, "maximum": 20},
            "units": {"enum": ["c", "f"]},
            "tags": {"type": "array", "maxItems": 2, "items": {"type": "string", "maxLength": 3}},
            "rows": {"type": "array", "maxItems": 9, "items": {"type": "array", "maxItems": 4,
                "items": {"type": ["string", "number", "boolean"], "maxLength": CELL_CHARS}}},
            "parts": {"type": "array", "items": {"type": "object", "properties": {
                "text": {"type": "string", "maxLength": 7}}}},
            // An argument may be named as a keyword is: it is an argument.
            "maxLength": {"type": "integer", "minimum": 1},
            "flag": {"type": "boolean"}}});
        assert_eq!(
            listed(&full),
            json!({"type": "object", "required": ["query"], "properties": {
                "query": {"type": "string", "description": "The question."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20},
                "units": {"enum": ["c", "f"]},
                "tags": {"type": "array", "items": {"type": "string"}},
                "rows": {"type": "array", "items": {"type": "array",
                    "items": {"type": ["string", "number", "boolean"]}}},
                "parts": {"type": "array", "items": {"type": "object", "properties": {
                    "text": {"type": "string"}}}},
                "maxLength": {"type": "integer", "minimum": 1},
                "flag": {"type": "boolean"}}})
        );
        assert_eq!(
            listed(&json!({"type": "object"})),
            json!({"type": "object"})
        );
    }

    #[test]
    fn a_broken_text_or_list_bound_is_named_with_its_number_and_no_value() {
        // specs/047 FR-004; ADR 0048 d5
        for (bad, says) in [
            (
                json!({"query": ""}),
                "input.query is too short: at least 1 character",
            ),
            (
                json!({"query": "toolong"}),
                "input.query is too long: at most 5 characters",
            ),
            (
                json!({"query": "a", "tags": ["a", "b", "c"]}),
                "input.tags has too many items: at most 2",
            ),
            (
                json!({"query": "a", "limit": 99}),
                "input.limit is out of range",
            ),
        ] {
            assert_eq!(validate(&schema(), &bad).unwrap_err().to_string(), says);
        }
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
