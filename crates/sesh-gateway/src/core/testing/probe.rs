//! The test feature, `probe` (specs/037 contract §13; T005): one of each
//! kind of action, on its own owner-scoped table, for the kernel and
//! conformance tests. Registered only in tests, never in `REGISTRY`.
//!
//! - `list`: a read, with no owner clause (the policy scopes it).
//! - `add`: a change that never asks; `fail` makes it refuse after it
//!   wrote, so its write must roll back.
//! - `remove`: a change that always asks, with no standing rule.
//! - `send`: a change that asks per call (unless `quiet`), with a
//!   standing rule scoped to the URL's host.
//! - `touch`: a change that never asks and is safe to repeat.
//!
//! Each is a tool and a command.

use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{
    Action, Ask, Change, Does, Feature, Hooks, Input, KeyField, Print, Prompt, Rights, Schema,
    SchemaStep, Surfaces, ToolIn, Words,
};
use crate::core::policy::{Kind, ScopeField, Source};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use sesh_core::FieldKind;

const BOTH: Surfaces = Surfaces {
    tool: Some(ToolIn::AnyRun),
    command: Some(Print::Json),
};

const SITE: ScopeField = ScopeField {
    name: "site",
    kind: Kind::Host,
    source: Source::UrlHost("url"),
};

pub(crate) static PROBE: Feature = Feature {
    id: "probe",
    about: Words::new("Items the kernel's tests keep."),
    actions: &[
        Action {
            id: "list",
            about: Words::new("Lists the items."),
            input: Input::NONE,
            does: Does::Read,
            surfaces: BOTH,
            run: list,
        },
        Action {
            id: "add",
            about: Words::new("Adds an item."),
            input: Input(
                r#"{"type":"object","required":["text"],"properties":{
                    "text":{"type":"string","minLength":1,"maxLength":200},
                    "fail":{"type":"boolean"}}}"#,
            ),
            does: Does::Change(Change {
                scope: &[],
                ask: Ask::Never,
                standing: false,
                repeat_safe: false,
                confirms: true,
                done: Words::new("added"),
            }),
            surfaces: BOTH,
            run: add,
        },
        Action {
            id: "remove",
            about: Words::new("Removes the items with this text."),
            input: Input(
                r#"{"type":"object","required":["text"],"properties":{
                    "text":{"type":"string","minLength":1,"maxLength":200}}}"#,
            ),
            does: Does::Change(Change {
                scope: &[],
                ask: Ask::Always(Prompt {
                    question: Words::new("Remove these items?"),
                    yes: Words::new("Remove"),
                    no: Words::new("Keep them"),
                    fields: &[KeyField {
                        arg: "text",
                        label: Words::new("Items"),
                        kind: FieldKind::Text,
                    }],
                }),
                standing: false,
                repeat_safe: false,
                confirms: true,
                done: Words::new("removed"),
            }),
            surfaces: BOTH,
            run: remove,
        },
        Action {
            id: "send",
            about: Words::new("Sends an item to a site."),
            input: Input(
                r#"{"type":"object","required":["url","text"],"properties":{
                    "url":{"type":"string","minLength":1,"maxLength":500},
                    "text":{"type":"string","minLength":1,"maxLength":200},
                    "quiet":{"type":"boolean"}}}"#,
            ),
            does: Does::Change(Change {
                scope: &[SITE],
                ask: Ask::PerCall(
                    Prompt {
                        question: Words::new("Send this item?"),
                        yes: Words::new("Send"),
                        no: Words::new("Don't send"),
                        fields: &[
                            KeyField {
                                arg: "url",
                                label: Words::new("To"),
                                kind: FieldKind::Other,
                            },
                            KeyField {
                                arg: "text",
                                label: Words::new("Item"),
                                kind: FieldKind::Text,
                            },
                        ],
                    },
                    asks_unless_quiet,
                ),
                standing: true,
                repeat_safe: false,
                confirms: false,
                done: Words::new("sent"),
            }),
            surfaces: BOTH,
            run: send,
        },
        Action {
            id: "touch",
            about: Words::new("Marks the items with this text as seen."),
            input: Input(
                r#"{"type":"object","required":["text"],"properties":{
                    "text":{"type":"string","minLength":1,"maxLength":200}}}"#,
            ),
            does: Does::Change(Change {
                scope: &[],
                ask: Ask::Never,
                standing: false,
                repeat_safe: true,
                confirms: true,
                done: Words::new("marked"),
            }),
            surfaces: BOTH,
            run: touch,
        },
    ],
    cards: &[],
    hooks: Hooks::NONE,
    schema: Schema {
        steps: &[SchemaStep {
            n: 1,
            sql: "CREATE TABLE probe_items (
                id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
                owner   text NOT NULL,
                text    text NOT NULL,
                seen    boolean NOT NULL DEFAULT false,
                sent_to text
            );",
        }],
        owner_tables: &["probe_items"],
        grants: &[Rights::all("TABLE probe_items")],
    },
    outside: &[],
    credentials: &[],
    searchable: &[],
    files: None,
    deferred: &[],
    test_only: true,
};

/// `send` asks unless the call says `quiet`.
fn asks_unless_quiet(args: &Value) -> bool {
    !args["quiet"].as_bool().unwrap_or(false)
}

fn text(args: &Value) -> String {
    args["text"].as_str().unwrap_or_default().to_string()
}

fn list<'a>(cx: &'a mut Cx<'_>, _: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        // No owner clause: the policy shows only the owner's rows.
        let rows = cx
            .rows
            .query("SELECT id, text, seen FROM probe_items ORDER BY id", &[])
            .await?;
        let items: Vec<Value> = rows
            .iter()
            .map(|r| {
                json!({
                    "id": r.get::<_, i64>("id"),
                    "text": r.get::<_, String>("text"),
                    "seen": r.get::<_, bool>("seen"),
                })
            })
            .collect();
        Ok(Outcome::result(json!(items)))
    })
}

fn add<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let row = cx
            .rows
            .query_one(
                "INSERT INTO probe_items (owner, text) VALUES ($1, $2) RETURNING id",
                &[&cx.owner.as_str(), &text(&args)],
            )
            .await?;
        if args["fail"].as_bool() == Some(true) {
            // Refuses after it wrote: the kernel rolls the write back.
            return Err(Refusal::Invalid(Words::new("The item was not added.")));
        }
        Ok(Outcome::result(json!({"id": row.get::<_, i64>("id")})))
    })
}

fn remove<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let n = cx
            .rows
            .execute("DELETE FROM probe_items WHERE text = $1", &[&text(&args)])
            .await?;
        Ok(Outcome::result(json!({"removed": n})))
    })
}

fn send<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let url = args["url"].as_str().unwrap_or_default().to_string();
        cx.rows
            .execute(
                "INSERT INTO probe_items (owner, text, sent_to) VALUES ($1, $2, $3)",
                &[&cx.owner.as_str(), &text(&args), &url],
            )
            .await?;
        Ok(Outcome::result(json!({"sent": true})))
    })
}

fn touch<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let n = cx
            .rows
            .execute(
                "UPDATE probe_items SET seen = true WHERE text = $1",
                &[&text(&args)],
            )
            .await?;
        Ok(Outcome::result(json!({"marked": n})))
    })
}
