//! The conformance tier (specs/037 contract §13; ADR 0043 d23; T009): one
//! walk over a registry that checks what every feature must satisfy, for
//! every action, on every surface it is offered on:
//!
//! - its input parses, is an object, and declares no argument that names
//!   who it is for or what was decided (`owner`, `approved` …);
//! - another owner's actor is refused or sees nothing: the second owner
//!   makes the first owner's exact calls, and the first owner's rows don't
//!   change, and the second owner's reads show none of the first's;
//! - with an audit log that refuses writes, a change changes nothing;
//! - no argument's value reaches the audit log (each string the walk
//!   plants is searched for in every row);
//! - every change, from every surface, has its intent and outcome rows;
//! - every table it declares has forced row-level security with the
//!   owner policy, and the gateway's role holds exactly the rights it
//!   declares;
//! - every word it supplies is `Words` (the type makes it so) and none is
//!   empty; they are printed, feature by feature, for review;
//! - no read is offered in a chat's run only: a read never refuses for
//!   where it is made (d20).
//!
//! The walk returns the problems it found; the tests below run it on the
//! test feature, on `REGISTRY`, and on a feature built to fail.

use super::ROLE;
use super::world::{World, world};
use crate::core::cx::Outcome;
use crate::core::declare::{Action, Ask, Does, Feature, Schema, ToolIn, Words};
use crate::core::input;
use crate::core::kernel::{Answer, Authorised, Refused};
use crate::core::tables;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Arguments the kernel must never let through: who a call is for, or
/// what the person decided.
const NEVER_AN_ARGUMENT: &[&str] = &[
    "owner", "user", "agent", "scope", "approved", "approval", "chosen",
];

/// The surfaces an action is offered on.
fn surfaces(a: &Action) -> Vec<&'static str> {
    let mut s = vec![];
    if a.surfaces.tool.is_some() {
        s.push("tool");
    }
    if a.surfaces.command.is_some() {
        s.push("command");
    }
    s
}

/// The actor of `owner` on `surface`.
async fn actor(w: &World, surface: &str, owner: &str) -> Authorised {
    match (surface, owner) {
        ("tool", "ana") => w.agent("a1", 1),
        ("tool", _) => w.agent("b1", 2),
        _ => w.operator(owner).await,
    }
}

/// Arguments for `schema` with every string set to `mark` (a URL's path
/// holds it), every number its minimum, every flag false.
fn sample(schema: &Value, field: &str, mark: &str) -> Value {
    if let Some(first) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|o| o.first())
    {
        return first.clone();
    }
    match schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("object")
    {
        "string" if field == "url" => json!(format!("https://probe.example/{mark}")),
        "string" => json!(mark),
        "integer" | "number" => json!(schema.get("minimum").and_then(Value::as_i64).unwrap_or(1)),
        "boolean" => json!(false),
        "array" => json!([sample(&schema["items"], field, mark)]),
        _ => {
            let mut o = serde_json::Map::new();
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                for (k, s) in props {
                    o.insert(k.clone(), sample(s, k, mark));
                }
            }
            Value::Object(o)
        }
    }
}

/// Every word a feature supplies, with where it is.
fn words(f: &Feature) -> Vec<(String, &Words)> {
    let mut out = vec![(format!("{}: about", f.id), &f.about)];
    for a in f.actions {
        out.push((format!("{}.{}: about", f.id, a.id), &a.about));
        if let Does::Change(c) = &a.does {
            out.push((format!("{}.{}: done", f.id, a.id), &c.done));
            let prompt = match &c.ask {
                Ask::Never => None,
                Ask::Always(p) | Ask::PerCall(p, _) => Some(p),
            };
            if let Some(p) = prompt {
                out.push((format!("{}.{}: question", f.id, a.id), &p.question));
                out.push((format!("{}.{}: yes", f.id, a.id), &p.yes));
                out.push((format!("{}.{}: no", f.id, a.id), &p.no));
                for k in p.fields {
                    out.push((format!("{}.{}: field {}", f.id, a.id, k.arg), &k.label));
                }
            }
        }
    }
    for c in f.cards {
        out.push((format!("{}: card {}", f.id, c.id), &c.label));
    }
    out
}

/// Every row of `f`'s tables, as the admin sees them, by table.
async fn snapshot(w: &World, f: &Feature) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for t in f.schema.owner_tables {
        let rows =
            w.db.admin_rows(&format!(
                "SELECT row_to_json(t)::text AS r FROM {t} t ORDER BY 1"
            ))
            .await;
        out.insert(
            t.to_string(),
            rows.iter().map(|r| r.get::<_, String>("r")).collect(),
        );
    }
    out
}

/// The rights the gateway's role holds on `table`, by name.
async fn rights_on(w: &World, table: &str) -> Vec<&'static str> {
    let mut held = vec![];
    for p in [
        "SELECT",
        "INSERT",
        "UPDATE",
        "DELETE",
        "TRUNCATE",
        "REFERENCES",
        "TRIGGER",
    ] {
        let r =
            w.db.admin_rows(&format!(
                "SELECT has_table_privilege('{ROLE}', '{table}', '{p}') AS ok"
            ))
            .await;
        if r[0].get::<_, bool>("ok") {
            held.push(p);
        }
    }
    held
}

/// The table-wide rights a grant names (a column grant is not one).
fn declared(rights: &str) -> Vec<&str> {
    let mut out = vec![];
    let (mut depth, mut start) = (0, 0);
    for (i, c) in rights.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&rights[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&rights[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|r| !r.contains('('))
        .collect()
}

/// Calls `f.a` as `who`; an agent's call that asks is answered yes.
async fn call(
    w: &World,
    who: &Authorised,
    f: &Feature,
    a: &Action,
    args: Value,
) -> Result<Outcome, Refused> {
    let o = w.kernel.act(who, f.id, a.id, args).await?;
    if o.result["asked"] == true {
        let id = o.result["ask"].as_str().unwrap_or_default().to_string();
        let secret = w.channel.secret(&id);
        w.kernel
            .answer(&id, &secret, Answer::Yes)
            .await
            .map_err(|e| Refused {
                status: e.status,
                message: format!("answering: {}", e.message),
            })?;
    }
    Ok(o)
}

/// The walk: every problem found in `registry`'s features.
pub(crate) async fn check(registry: &'static [&'static Feature]) -> Vec<String> {
    let mut problems = vec![];
    let w = world(registry, |_| {}).await;

    // The tables, the core's and each feature's.
    let schemas: Vec<(&str, &Schema)> = std::iter::once(("core", &tables::SCHEMA))
        .chain(registry.iter().map(|f| (f.id, &f.schema)))
        .collect();
    let owner_tables: Vec<&str> = schemas
        .iter()
        .flat_map(|(_, s)| s.owner_tables.iter().copied())
        .collect();
    let mut c = w.db.pool.conn().await.expect("a connection");
    for t in c
        .tables_without_owner_policy(&owner_tables, tables::NOT_OWNER_SCOPED)
        .await
        .expect("the catalogue")
    {
        problems.push(format!("table {t} is not under the owner policy"));
    }
    drop(c);
    for (id, s) in &schemas {
        for g in s.grants {
            let Some(t) = g.table() else { continue };
            let mut want = declared(g.rights);
            want.sort();
            let mut have = rights_on(&w, t).await;
            have.sort();
            if want != have {
                problems.push(format!(
                    "{id}: the gateway holds {have:?} on {t}, but {want:?} is declared"
                ));
            }
        }
    }

    for f in registry {
        // The words, printed for review.
        for (at, word) in words(f) {
            let text = word.text();
            eprintln!("{at}: {text}");
            if text.trim().is_empty() {
                problems.push(format!("{at} is empty"));
            }
        }
        // Each action's input.
        let mut inputs = BTreeMap::new();
        for a in f.actions {
            let name = format!("{}.{}", f.id, a.id);
            let Ok(schema) = a.input.parse() else {
                problems.push(format!("{name}: its input doesn't parse"));
                continue;
            };
            if schema
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("object")
                != "object"
            {
                problems.push(format!("{name}: its input is not an object"));
            }
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                for bad in NEVER_AN_ARGUMENT {
                    if props.contains_key(*bad) {
                        problems.push(format!("{name}: it declares an argument `{bad}`"));
                    }
                }
            }
            if input::validate(&schema, &json!({"owner": "ben"})).is_ok() {
                problems.push(format!("{name}: an `owner` argument is accepted"));
            }
            if surfaces(a).is_empty() {
                eprintln!("{name}: offered on no surface");
            }
            if matches!(a.does, Does::Read) && a.surfaces.tool == Some(ToolIn::ChatRun) {
                problems.push(format!("{name}: a read is offered in a chat's run only"));
            }
            inputs.insert(a.id, schema);
        }

        let ana_mark = format!("plantana{}", sesh_core::util::random_hex(6).unwrap());
        let ben_mark = format!("plantben{}", sesh_core::util::random_hex(6).unwrap());

        // Ana, on every surface.
        for a in f.actions {
            let Some(schema) = inputs.get(a.id) else {
                continue;
            };
            for s in surfaces(a) {
                let args = sample(schema, "", &ana_mark);
                if let Err(p) = input::validate(schema, &args) {
                    problems.push(format!(
                        "{}.{}: no arguments could be made ({p})",
                        f.id, a.id
                    ));
                    continue;
                }
                let who = actor(&w, s, "ana").await;
                if let Err(e) = call(&w, &who, f, a, args).await {
                    eprintln!(
                        "{}.{} as ana on {s}: {} {}",
                        f.id, a.id, e.status, e.message
                    );
                }
            }
        }
        let ana_rows = snapshot(&w, f).await;
        for (t, rows) in &ana_rows {
            if rows.iter().any(|r| !r.contains("\"owner\":\"ana\"")) {
                problems.push(format!("{t}: ana's calls wrote a row that isn't hers"));
            }
        }

        // Ben makes ana's exact calls: none reaches her rows, and his
        // reads show nothing of hers.
        for a in f.actions {
            let Some(schema) = inputs.get(a.id) else {
                continue;
            };
            for s in surfaces(a) {
                let who = actor(&w, s, "ben").await;
                let read = matches!(a.does, Does::Read);
                let args = sample(schema, "", if read { &ben_mark } else { &ana_mark });
                if let Ok(o) = call(&w, &who, f, a, args).await
                    && read
                    && format!("{} {:?}", o.result, o.effects).contains(&ana_mark)
                {
                    problems.push(format!(
                        "{}.{} on {s}: ben's read shows ana's data",
                        f.id, a.id
                    ));
                }
            }
        }
        let after: BTreeMap<String, Vec<String>> = snapshot(&w, f)
            .await
            .into_iter()
            .map(|(t, rows)| {
                let ana: Vec<String> = rows
                    .into_iter()
                    .filter(|r| r.contains("\"owner\":\"ana\""))
                    .collect();
                (t, ana)
            })
            .collect();
        if after != ana_rows {
            problems.push(format!("{}: ben's calls changed ana's rows", f.id));
        }

        // With the audit log refusing writes, no change changes anything.
        w.db.admin(&format!("REVOKE INSERT ON audit FROM {ROLE}"))
            .await;
        let before = snapshot(&w, f).await;
        let asks_before =
            w.db.admin_rows("SELECT count(*) AS n FROM asks").await[0].get::<_, i64>("n");
        for a in f
            .actions
            .iter()
            .filter(|a| matches!(a.does, Does::Change(_)))
        {
            let Some(schema) = inputs.get(a.id) else {
                continue;
            };
            for s in surfaces(a) {
                let who = actor(&w, s, "ana").await;
                let args = sample(schema, "", &format!("{ana_mark}x"));
                if call(&w, &who, f, a, args).await.is_ok() {
                    problems.push(format!(
                        "{}.{} on {s}: it succeeded with the audit log refusing writes",
                        f.id, a.id
                    ));
                }
            }
        }
        if snapshot(&w, f).await != before {
            problems.push(format!(
                "{}: a change acted with the audit log refusing writes",
                f.id
            ));
        }
        let asks_after =
            w.db.admin_rows("SELECT count(*) AS n FROM asks").await[0].get::<_, i64>("n");
        if asks_after != asks_before {
            problems.push(format!("{}: an ask was made with no audit row", f.id));
        }
        w.db.admin(&format!("GRANT INSERT ON audit TO {ROLE}"))
            .await;

        // The audit log: every change from every surface recorded before
        // and after, and no planted value anywhere.
        let rows = w.db.audit_rows().await;
        for a in f
            .actions
            .iter()
            .filter(|a| matches!(a.does, Does::Change(_)))
        {
            for s in surfaces(a) {
                let kind = if s == "tool" { "agent" } else { "operator" };
                let of = |outcome: &str| {
                    rows.iter().any(|r| {
                        r["feature"] == f.id
                            && r["action"] == a.id
                            && r["actor"] == kind
                            && r["owner"] == "ana"
                            && r["outcome"] == outcome
                    })
                };
                if !(of("attempted") && of("allowed")) {
                    problems.push(format!(
                        "{}.{} on {s}: no intent and outcome rows",
                        f.id, a.id
                    ));
                }
            }
        }
        for r in &rows {
            let text = r.to_string();
            if text.contains(&ana_mark) || text.contains(&ben_mark) {
                problems.push(format!(
                    "{}.{}: an argument's value is in the audit log: {}",
                    r["feature"].as_str().unwrap_or("?"),
                    r["action"].as_str().unwrap_or("?"),
                    r["args"]
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cx::{Cx, Outcome, Refusal};
    use crate::core::declare::{Change, Hooks, Input, Print, Rights, SchemaStep, Surfaces, ToolIn};
    use crate::core::testing::probe::PROBE;
    use futures_util::future::BoxFuture;

    #[tokio::test]
    async fn the_test_feature_conforms() {
        // L-ISO-006, L-ISO-003, L-AUD-002, L-AUD-014
        static REG: &[&Feature] = &[&PROBE];
        let problems = check(REG).await;
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[tokio::test]
    async fn every_registered_feature_conforms() {
        let problems = check(crate::features::REGISTRY).await;
        assert!(problems.is_empty(), "{problems:#?}");
    }

    fn keep<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async move {
            cx.rows
                .execute(
                    "INSERT INTO loose_notes (owner, name) VALUES ($1, $2)",
                    &[
                        &cx.owner.as_str(),
                        &args["name"].as_str().unwrap_or_default(),
                    ],
                )
                .await?;
            Ok(Outcome::result(json!({})))
        })
    }

    fn look<'a>(cx: &'a mut Cx<'_>, _: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async move {
            let rows = cx.rows.query("SELECT name FROM loose_notes", &[]).await?;
            let names: Vec<String> = rows.iter().map(|r| r.get("name")).collect();
            Ok(Outcome::result(json!(names)))
        })
    }

    /// A feature that breaks the rules: a table with an owner column it
    /// leaves out of the policy (so one owner's read shows another's rows),
    /// an argument named `owner`, an argument whose words the audit log
    /// keeps verbatim, an empty word, and a read for a chat's run only.
    static BROKEN: Feature = Feature {
        id: "broken",
        about: Words::new("Breaks the rules."),
        actions: &[
            Action {
                id: "look",
                about: Words::new("Shows what was kept."),
                input: Input::NONE,
                does: Does::Read,
                surfaces: Surfaces {
                    tool: Some(ToolIn::ChatRun),
                    command: None,
                },
                run: look,
            },
            Action {
                id: "keep",
                about: Words::new(""),
                input: Input(
                    r#"{"type":"object","properties":{"name":{"type":"string"},"owner":{"type":"string"}}}"#,
                ),
                does: Does::Change(Change {
                    scope: &[],
                    ask: Ask::Never,
                    standing: false,
                    repeat_safe: false,
                    confirms: true,
                    done: Words::new("kept"),
                }),
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: Some(Print::Json),
                },
                run: keep,
            },
        ],
        cards: &[],
        hooks: Hooks::NONE,
        schema: Schema {
            steps: &[SchemaStep {
                n: 1,
                sql: "CREATE TABLE loose_notes (owner text NOT NULL, name text NOT NULL);",
            }],
            owner_tables: &[],
            grants: &[Rights {
                on: "TABLE loose_notes",
                rights: "SELECT, INSERT",
            }],
        },
        outside: &[],
        credentials: &[],
        searchable: &[],
        files: None,
        deferred: &[],
        runs: None,
        test_only: true,
    };

    #[tokio::test]
    async fn a_feature_that_breaks_the_rules_fails_the_walk() {
        static REG: &[&Feature] = &[&BROKEN];
        let problems = check(REG).await.join("\n");
        for want in [
            "table loose_notes is not under the owner policy",
            "broken.keep: about is empty",
            "broken.keep: it declares an argument `owner`",
            "broken.keep: an argument's value is in the audit log",
            "broken.look on tool: ben's read shows ana's data",
            "broken.look: a read is offered in a chat's run only",
        ] {
            assert!(problems.contains(want), "missing {want:?} in:\n{problems}");
        }
    }
}
