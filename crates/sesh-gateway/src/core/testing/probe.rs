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
//! - `later`: a change that adds an item and deferred work (`mark`) for
//!   it; `fail` makes it refuse after it did, so both must roll back.
//! - `show`: a read whose outcome carries informing effects: a card
//!   (`items`, or `other`; any other name is a card it doesn't declare),
//!   and on request a note, a file, a session and a notification.
//! - `pin`: a change offered in a chat's run only.
//!
//! Each is a tool and a command. It also has a deferred kind (`mark`), a
//! housekeeping hook (one row in `probe_ticks` per owner per call) and a
//! source of runs (`probe_due`: rows a test writes as the admin).

use crate::core::cx::{
    AgentId, CardRef, Cx, Effect, FileRef, NoteRef, Notice, Outcome, Refusal, SessionRef,
};
use crate::core::declare::{
    Action, Ask, CardDecl, Change, Deferred, Does, Feature, Hooks, Housekeeping, Input, KeyField,
    Print, Prompt, Rights, Schema, SchemaStep, Surfaces, ToolIn, Words,
};
use crate::core::policy::{Kind, ScopeField, Source};
use crate::core::runs::{Background, Due, End, Ended, Posting, RunSource};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use sesh_core::FieldKind;
use std::collections::HashMap;
use std::sync::Mutex;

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
        Action {
            id: "later",
            about: Words::new("Adds an item and marks it later."),
            input: Input(
                r#"{"type":"object","required":["item"],"properties":{
                    "item":{"type":"string","minLength":1,"maxLength":100},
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
            run: later,
        },
        Action {
            id: "show",
            about: Words::new("Shows the items to the person."),
            input: Input(
                r#"{"type":"object","properties":{
                    "card":{"type":"string","maxLength":20},
                    "note":{"type":"boolean"},
                    "file":{"type":"string","maxLength":40},
                    "session":{"type":"boolean"},
                    "notify":{"type":"boolean"}}}"#,
            ),
            does: Does::Read,
            surfaces: BOTH,
            run: show,
        },
        Action {
            id: "pin",
            about: Words::new("Pins an item, in a chat only."),
            input: Input(
                r#"{"type":"object","required":["text"],"properties":{
                    "text":{"type":"string","minLength":1,"maxLength":200}}}"#,
            ),
            does: Does::Change(Change {
                scope: &[],
                ask: Ask::Never,
                standing: false,
                repeat_safe: false,
                confirms: true,
                done: Words::new("pinned"),
            }),
            surfaces: Surfaces {
                tool: Some(ToolIn::ChatRun),
                command: Some(Print::Json),
            },
            run: add,
        },
    ],
    cards: &[
        CardDecl {
            id: "items",
            label: Words::new("Items"),
        },
        CardDecl {
            id: "other",
            label: Words::new("Other items"),
        },
    ],
    hooks: Hooks {
        housekeeping: Some(Housekeeping {
            every_secs: 1,
            run: tick,
        }),
    },
    schema: Schema {
        steps: &[SchemaStep {
            n: 1,
            sql: "CREATE TABLE probe_items (
                id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
                owner   text NOT NULL,
                text    text NOT NULL,
                seen    boolean NOT NULL DEFAULT false,
                sent_to text
            );
            CREATE TABLE probe_marks (
                owner text NOT NULL,
                item  text NOT NULL
            );
            CREATE TABLE probe_ticks (
                owner text NOT NULL
            );
            CREATE TABLE probe_due (
                owner    text NOT NULL,
                id       text NOT NULL,
                agent    text NOT NULL,
                kind     text NOT NULL,
                request  text NOT NULL,
                chat     text,
                post     boolean NOT NULL DEFAULT true,
                state    text NOT NULL DEFAULT 'due',
                runs     int NOT NULL DEFAULT 0,
                last_end text,
                last_why text,
                changed  boolean
            );",
        }],
        owner_tables: &["probe_items", "probe_marks", "probe_ticks", "probe_due"],
        grants: &[
            Rights::all("TABLE probe_items"),
            Rights::all("TABLE probe_marks"),
            Rights::all("TABLE probe_ticks"),
            Rights::all("TABLE probe_due"),
        ],
    },
    outside: &[],
    credentials: &[],
    searchable: &[],
    files: None,
    deferred: &[Deferred {
        kind: "mark",
        at_most: 2,
        handler: mark,
    }],
    runs: Some(&SOURCE),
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

fn later<'a>(cx: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let item = args["item"].as_str().unwrap_or_default().to_string();
        cx.rows
            .execute(
                "INSERT INTO probe_items (owner, text) VALUES ($1, $2)",
                &[&cx.owner.as_str(), &item],
            )
            .await?;
        cx.later.add("mark", &item).await?;
        if args["fail"].as_bool() == Some(true) {
            return Err(Refusal::Invalid(Words::new("The item was not added.")));
        }
        Ok(Outcome::result(json!({"added": true})))
    })
}

fn show<'a>(_: &'a mut Cx<'_>, args: Value) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let card = match args["card"].as_str() {
            None | Some("items") => "items",
            Some("other") => "other",
            Some(_) => "nope",
        };
        let mut effects = vec![Effect::Show(CardRef { card })];
        if args["note"].as_bool() == Some(true) {
            effects.push(Effect::Note(NoteRef { note: "items" }));
        }
        if let Some(f) = args["file"].as_str() {
            effects.push(Effect::Attach(FileRef(f.to_string())));
        }
        if args["session"].as_bool() == Some(true) {
            effects.push(Effect::OpenSession(SessionRef("view-1".into())));
        }
        if args["notify"].as_bool() == Some(true) {
            effects.push(Effect::Notify(Notice {
                words: Words::new("Your items changed."),
            }));
        }
        Ok(Outcome::with(json!({"shown": card}), effects))
    })
}

fn tick<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        cx.rows
            .execute(
                "INSERT INTO probe_ticks (owner) VALUES ($1)",
                &[&cx.owner.as_str()],
            )
            .await?;
        Ok(())
    })
}

/// How many `mark` handlers run at once, by the tag before an item's
/// first `-`: (now, most).
pub(crate) static MARKING: Mutex<Option<HashMap<String, (u32, u32)>>> = Mutex::new(None);

fn marking(tag: &str, by: i32) {
    let mut g = MARKING.lock().unwrap_or_else(|p| p.into_inner());
    let e = g
        .get_or_insert_with(HashMap::new)
        .entry(tag.to_string())
        .or_default();
    e.0 = e.0.saturating_add_signed(by);
    e.1 = e.1.max(e.0);
}

/// The most `mark` handlers of `tag` that ran at once.
pub(crate) fn most_marking(tag: &str) -> u32 {
    MARKING
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|m| m.get(tag))
        .map(|e| e.1)
        .unwrap_or(0)
}

/// Marks an item: an item named `fail…` always fails.
fn mark<'a>(cx: &'a mut Cx<'_>, item: String) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let tag = item.split('-').next().unwrap_or("").to_string();
        marking(&tag, 1);
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        marking(&tag, -1);
        if item.starts_with("fail") {
            return Err(Refusal::Invalid(Words::new("It could not be marked.")));
        }
        cx.rows
            .execute(
                "INSERT INTO probe_marks (owner, item) VALUES ($1, $2)",
                &[&cx.owner.as_str(), &item],
            )
            .await?;
        Ok(())
    })
}

/// The test feature's source of runs: the rows of `probe_due` whose state
/// is `due`.
pub(crate) struct Runs;

pub(crate) static SOURCE: Runs = Runs;

const RUN_WORDS: Words = Words::new("This is a probe run. Do what the request says.");

fn due_of(r: &crate::core::data::Row) -> Due {
    Due {
        kind: if r.get::<_, String>("kind") == "goal" {
            Background::Goal
        } else {
            Background::Schedule
        },
        id: r.get("id"),
        agent: AgentId(r.get("agent")),
        words: RUN_WORDS,
        request: r.get("request"),
        chat: r.get("chat"),
    }
}

impl RunSource for Runs {
    fn due<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        _now: i64,
    ) -> BoxFuture<'a, Result<Vec<Due>, Refusal>> {
        Box::pin(async move {
            let rows = cx
                .rows
                .query(
                    "SELECT id, agent, kind, request, chat FROM probe_due WHERE state = 'due' ORDER BY id",
                    &[],
                )
                .await?;
            Ok(rows.iter().map(due_of).collect())
        })
    }

    fn resume<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        _kind: Background,
        id: String,
    ) -> BoxFuture<'a, Result<Option<Due>, Refusal>> {
        Box::pin(async move {
            let r = cx
                .rows
                .query_opt(
                    "SELECT id, agent, kind, request, chat FROM probe_due \
                     WHERE id = $1 AND state <> 'cancelled'",
                    &[&id],
                )
                .await?;
            Ok(r.as_ref().map(due_of))
        })
    }

    fn ended<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        e: Ended,
    ) -> BoxFuture<'a, Result<Posting, Refusal>> {
        Box::pin(async move {
            // A goal waits on its ask, and is due again after a failure;
            // anything else has run.
            let state = match (&e.kind, &e.end) {
                (Background::Goal, End::Waiting(_)) => "waiting",
                (Background::Goal, End::Failed) => "due",
                _ => "ran",
            };
            let r = cx
                .rows
                .query_one(
                    "UPDATE probe_due SET state = $2, runs = runs + 1, last_end = $3, last_why = $4, \
                     changed = $5 WHERE id = $1 RETURNING post",
                    &[
                        &e.id,
                        &state,
                        &e.end.as_str(),
                        &e.why.map(|w| w.as_str()),
                        &e.changed,
                    ],
                )
                .await?;
            Ok(if r.get::<_, bool>("post") {
                Posting::Post
            } else {
                Posting::Nothing
            })
        })
    }
}
