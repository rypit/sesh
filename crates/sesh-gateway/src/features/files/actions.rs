//! files' handlers, one per action, and its hooks. The owner is the
//! kernel's; every call to the person's stored files is made before
//! anything is written.

use super::out::{self, Make};
use super::read::{self, Reading};
use super::store::{self, Entry, Origin, State};
use super::{READ, block, limits, line};
use crate::core::cards::model::words::Slot;
use crate::core::cx::{Actor, Cx, Effect, Outcome, Refusal};
use crate::core::declare::{Turn, Words};
use crate::core::input::NoArgs;
use crate::core::refs::{NewFile, ShelfError, Stored};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

/// One file's arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    /// The file's id, as files.list or a conversation's files gave it.
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// `read`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadArgs {
    /// The file's id.
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    /// Where to start: the `next` of the part before.
    #[schemars(range(min = 0, max = 100_000_000))]
    pub from: Option<u64>,
}

/// `write`'s arguments. `filename`, not `name`: the audit log keeps a
/// `name` argument as written, and a file's name is the person's content.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteArgs {
    /// The file's name: it ends in .txt, .md or .csv.
    #[schemars(length(min = 1, max = 120))]
    pub filename: String,
    /// Its text.
    #[schemars(length(min = 1, max = 16_777_216))]
    pub text: String,
}

/// `give`'s arguments: one of the person's files, or a reference another
/// tool gave.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Give {
    /// One of the person's files, by its id.
    #[schemars(length(min = 1, max = 64))]
    pub id: Option<String>,
    /// A file reference another tool gave (a stored document, a browser
    /// download).
    #[serde(rename = "ref")]
    #[schemars(length(min = 1, max = 64))]
    pub reference: Option<String>,
}

/// `remove`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Remove {
    /// One file, by its id.
    #[schemars(length(min = 1, max = 64))]
    pub id: Option<String>,
    /// Every file of the person's.
    #[serde(default)]
    pub all: bool,
}

const NO_KEY: Words = Words::new(
    "This person's files can't be reached: no chat key is set for them, or it was refused.",
);
const DOWN: Words = Words::new("The person's files can't be reached just now; nothing was done.");
const GONE: &str = "deleted by the person: it is no longer one of their files";
const FULL: Words =
    Words::new("This person has too many files; some must be deleted first. Nothing was done.");
const PER_RUN: &str =
    "At most {} files are written, made or handed over in one run; nothing was done.";
const TOO_BIG: &str = "A written file is at most {} bytes; nothing was made.";
const NO_TEXT: Words = Words::new("A file needs some text; nothing was made.");
const ONE_OF: Words = Words::new("Name one file: its id, or a reference another tool gave.");
const UNKNOWN_REF: Words =
    Words::new("That file reference is unknown or has expired; nothing was handed over.");
const TOO_LARGE_PASS: Words =
    Words::new("The file is larger than sesh passes on; nothing was handed over.");
const ONE_OR_ALL: Words = Words::new("Name one file by its id, or all of them; not both.");

/// A stored file that couldn't be reached, as a refusal.
fn unreachable(e: ShelfError) -> Refusal {
    match e {
        ShelfError::Gone => Refusal::NotFound,
        ShelfError::NoKey => Refusal::Unavailable(NO_KEY),
        ShelfError::TooLarge | ShelfError::Down => Refusal::Unavailable(DOWN),
    }
}

/// An entry as an agent gets it; for the operator, no name, description
/// or subjects (L-CNT-014).
fn summary(e: &Entry, names: bool) -> Value {
    let mut v = json!({
        "id": e.id,
        "kind": e.kind,
        "size": e.size,
        "from": e.origin,
        "read": e.state == State::Read,
    });
    if names {
        v["name"] = json!(block::name(&e.name));
    } else {
        v["at"] = json!(e.created_at);
    }
    match e.state {
        State::Read if names => {
            v["description"] = json!(e.description);
            v["subjects"] = json!(e.subjects);
        }
        State::Read => {}
        State::Waiting => v["status"] = json!("not read yet"),
        State::Unread => v["status"] = json!(format!("can't be read: {}", e.why)),
    }
    v
}

fn names_for(cx: &Cx<'_>) -> bool {
    !matches!(cx.actor, Actor::Operator { .. })
}

/// Forgets an entry whose file is gone: it and its index item (FR-014).
async fn forget(cx: &Cx<'_>, e: &Entry) -> Result<(), Refusal> {
    store::remove(&cx.rows, &e.id).await?;
    cx.index.remove(super::FILE_KIND, &e.id).await?;
    Ok(())
}

/// The owner's entry `id`, if its file is still theirs: another person's
/// id, a made-up one and one never seen all answer `NotFound` before
/// anything is asked of the chat app.
async fn live(cx: &Cx<'_>, id: &str) -> Result<(Entry, bool), Refusal> {
    let e = store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?;
    let there = cx
        .files
        .find_stored(&e.stored)
        .await?
        .map_err(unreachable)?
        .is_some();
    Ok((e, there))
}

/// Whether one more write, make or hand-over fits this run, and, for a
/// new file, the person's bound.
async fn room(cx: &Cx<'_>, new_file: bool) -> Result<(), Refusal> {
    let l = limits(cx);
    if let Some(run) = &cx.run
        && store::uses(&cx.rows, run.id.0).await? >= l.per_run
    {
        return Err(Refusal::Conflict(Words::fill(
            PER_RUN,
            vec![Slot::Num(l.per_run)],
        )));
    }
    if new_file && store::all(&cx.rows).await?.len() as i64 >= l.max_per_owner {
        return Err(Refusal::Conflict(FULL));
    }
    Ok(())
}

async fn used(cx: &Cx<'_>) -> Result<(), Refusal> {
    if let Some(run) = &cx.run {
        store::used(&cx.rows, run.id.0, cx.now).await?;
    }
    Ok(())
}

/// `files.list` (and `sesh files list <owner>`): the owner's files, in
/// step with their files in the chat app: one entry for each file there,
/// none for a file that is gone. New ones wait to be read.
pub fn list<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let remote = cx.files.stored().await?.map_err(unreachable)?;
        let l = limits(cx);
        for f in &remote {
            if let Some((e, true)) =
                store::ensure(&cx.rows, f, Origin::Sent, None, cx.now, l.max_per_owner).await?
            {
                cx.later.add(READ, &e.id).await?;
            }
        }
        for e in store::all(&cx.rows).await? {
            if !remote.iter().any(|f| f.id == e.stored) {
                forget(cx, &e).await?;
            }
        }
        let names = names_for(cx);
        let all: Vec<Value> = store::all(&cx.rows)
            .await?
            .iter()
            .map(|e| summary(e, names))
            .collect();
        Ok(Outcome::result(json!(all)))
    })
}

/// `files.read`: a file's description and its text, a part at a time. A
/// file still being read is waited for, within the setting's time.
pub fn read<'a>(cx: &'a mut Cx<'_>, args: ReadArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (mut e, there) = live(cx, &args.id).await?;
        if !there {
            forget(cx, &e).await?;
            return Ok(Outcome::result(
                json!({"id": e.id, "gone": true, "status": GONE}),
            ));
        }
        let l = limits(cx);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(l.wait_secs);
        while e.state == State::Waiting && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(if cfg!(test) { 20 } else { 250 })).await;
            match store::get(&cx.rows, &e.id).await? {
                Some(now) => e = now,
                None => return Err(Refusal::NotFound),
            }
        }
        let mut out = summary(&e, true);
        if e.state != State::Read {
            return Ok(Outcome::result(out));
        }
        let from = args.from.unwrap_or(0) as usize;
        let part: String = e.body.chars().skip(from).take(l.read_chars).collect();
        let to = from + part.chars().count();
        let total = e.body.chars().count();
        out["text"] = json!(part);
        out["part"] = json!({"from": from, "to": to, "of": total});
        if to < total {
            out["next"] = json!(to);
        }
        Ok(Outcome::result(out))
    })
}

/// A file the gateway just stored among the owner's files, entered and
/// indexed with its text, which the gateway already has.
async fn enter_made(cx: &Cx<'_>, f: &Stored, text: &str) -> Result<Entry, Refusal> {
    let l = limits(cx);
    let (e, _) = store::ensure(
        &cx.rows,
        f,
        Origin::Made,
        Some(text),
        cx.now,
        l.max_per_owner,
    )
    .await?
    .ok_or(Refusal::Conflict(FULL))?;
    let r = Reading {
        body: text.to_string(),
        ..Reading::default()
    };
    read::index(cx, &e, &r).await?;
    used(cx).await?;
    Ok(e)
}

/// `files.write`: a plain file from the agent's text, among the owner's
/// files, as them (L-FIL-011). Not shown until it is handed over.
pub fn write<'a>(cx: &'a mut Cx<'_>, args: WriteArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (name, kind) = out::plain_name(&args.filename).map_err(Refusal::Invalid)?;
        if args.text.is_empty() {
            return Err(Refusal::Invalid(NO_TEXT));
        }
        let max = limits(cx).max_write_bytes;
        if args.text.len() > max {
            return Err(Refusal::Invalid(Words::fill(
                TOO_BIG,
                vec![Slot::Num(max as i64)],
            )));
        }
        room(cx, true).await?;
        let f = cx
            .files
            .store(&name, kind, args.text.as_bytes().to_vec(), false)
            .await?
            .map_err(unreachable)?;
        let e = enter_made(cx, &f, &args.text).await?;
        Ok(Outcome::result(summary(&e, true)))
    })
}

/// `files.make`: a PDF or a spreadsheet the gateway writes from the
/// agent's plain content (L-FIL-016, L-FIL-017). A refusal stores
/// nothing.
pub fn make<'a>(cx: &'a mut Cx<'_>, args: Make) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (name, kind) = out::made_name(&args.filename).map_err(Refusal::Invalid)?;
        let max = limits(cx).max_write_bytes;
        if args.size() > max {
            return Err(Refusal::Invalid(Words::fill(
                TOO_BIG,
                vec![Slot::Num(max as i64)],
            )));
        }
        let (bytes, text) = if kind == out::PDF {
            out::pdf_of(&args)
        } else {
            out::xlsx_of(&args)
        }
        .map_err(Refusal::Invalid)?;
        room(cx, true).await?;
        let f = cx
            .files
            .store(&name, kind, bytes, false)
            .await?
            .map_err(unreachable)?;
        let e = enter_made(cx, &f, text.trim()).await?;
        Ok(Outcome::result(summary(&e, true)))
    })
}

/// A reference to one of the owner's files, for the calling agent.
async fn issue(cx: &Cx<'_>, e: &Entry) -> Result<crate::core::cx::FileRef, Refusal> {
    cx.files
        .issue(NewFile {
            key: &e.id,
            name: &block::name(&e.name),
            mime: &e.kind,
            size: e.size,
            stored: Some(&e.stored),
        })
        .await
}

/// `files.give`: hands a file to the person, attached to the reply (or to
/// the run's posted result). One of their files, or a reference from
/// another source, which is first added to their files (L-ISO-066).
pub fn give<'a>(cx: &'a mut Cx<'_>, args: Give) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let own = match (&args.id, &args.reference) {
            (Some(id), None) => Some(id.clone()),
            (None, Some(r)) => cx.files.own_key(r).await?,
            _ => return Err(Refusal::Invalid(ONE_OF)),
        };
        let e = match (own, &args.reference) {
            (Some(id), _) => {
                room(cx, false).await?;
                let (e, there) = live(cx, &id).await?;
                if !there {
                    return Err(Refusal::NotFound);
                }
                e
            }
            (None, Some(r)) => {
                let info = match cx.files.resolve(r).await {
                    Ok(i) => i,
                    Err(Refusal::NotFound) => return Err(Refusal::Invalid(UNKNOWN_REF)),
                    Err(e) => return Err(e),
                };
                room(cx, true).await?;
                let max = limits(cx).max_pass_bytes;
                if info.size < 0 || info.size as usize > max {
                    return Err(Refusal::Invalid(TOO_LARGE_PASS));
                }
                let bytes = cx.files.bytes(r).await?;
                if bytes.len() > max {
                    return Err(Refusal::Invalid(TOO_LARGE_PASS));
                }
                let name = match line(&info.name, 120) {
                    n if n.is_empty() => "file".to_string(),
                    n => n,
                };
                let f = cx
                    .files
                    .store(&name, &info.mime, bytes, true)
                    .await?
                    .map_err(unreachable)?;
                let l = limits(cx);
                let (e, new) =
                    store::ensure(&cx.rows, &f, Origin::Passed, None, cx.now, l.max_per_owner)
                        .await?
                        .ok_or(Refusal::Conflict(FULL))?;
                if new {
                    cx.later.add(READ, &e.id).await?;
                }
                e
            }
            (None, None) => return Err(Refusal::Invalid(ONE_OF)),
        };
        let r = issue(cx, &e).await?;
        used(cx).await?;
        Ok(Outcome::with(
            json!({"file": e.id, "given": true, "name": block::name(&e.name)}),
            vec![Effect::Attach(r)],
        ))
    })
}

/// `files.ref`: a reference to one of the person's files, to hand to
/// another tool that takes one; the file itself never comes back.
pub fn file_ref<'a>(cx: &'a mut Cx<'_>, args: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (e, there) = live(cx, &args.id).await?;
        if !there {
            forget(cx, &e).await?;
            return Ok(Outcome::result(
                json!({"id": e.id, "gone": true, "status": GONE}),
            ));
        }
        let r = issue(cx, &e).await?;
        Ok(Outcome::result(json!({
            "ref": r.0, "filename": block::name(&e.name), "mime": e.kind, "size": e.size,
        })))
    })
}

/// Removes entries for good: from the owner's files in the chat app, as
/// them, then the entries and what the index held (FR-015). One the chat
/// app can't be asked about now is kept, for next time. How many went.
async fn remove_entries(cx: &Cx<'_>, entries: &[Entry]) -> Result<(usize, usize), Refusal> {
    let mut gone = vec![];
    for e in entries {
        if cx.files.delete_stored(&e.stored).await?.is_ok() {
            gone.push(e);
        }
    }
    for e in &gone {
        forget(cx, e).await?;
    }
    Ok((gone.len(), entries.len() - gone.len()))
}

/// `sesh files remove <owner> --id <id> | --all`.
pub fn remove<'a>(cx: &'a mut Cx<'_>, args: Remove) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let targets = match (&args.id, args.all) {
            (Some(id), false) => vec![store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?],
            (None, true) => store::all(&cx.rows).await?,
            _ => return Err(Refusal::Invalid(ONE_OR_ALL)),
        };
        let (removed, kept) = remove_entries(cx, &targets).await?;
        Ok(Outcome::result(json!({"removed": removed, "kept": kept})))
    })
}

/// Housekeeping, once an hour for each owner: the files past the age
/// limit go as the operator's removal does (never with no limit set),
/// and old counts of the per-run limit.
pub fn housekeeping<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let days = limits(cx).max_age_days;
        if days > 0 {
            let cutoff = cx.now.saturating_sub(days * 86_400);
            let old = store::older_than(&cx.rows, cutoff, 200).await?;
            remove_entries(cx, &old).await?;
        }
        store::prune_uses(&cx.rows, cx.now.saturating_sub(86_400)).await
    })
}

/// Before a turn: the conversation's files, from the chat's own record
/// read as the owner, never from a message's text (L-FIL-004). New ones
/// are entered, from each file's own record, and wait to be read.
pub fn before_turn<'a>(
    cx: &'a mut Cx<'_>,
    turn: Turn,
) -> BoxFuture<'a, Result<Option<String>, Refusal>> {
    Box::pin(async move {
        let unreachable = || turn.attached.then(|| block::UNREACHABLE.to_string());
        let Some(chat) = turn.chat.as_deref() else {
            return Ok(unreachable());
        };
        let Ok(ids) = cx.files.in_chat(chat).await? else {
            return Ok(unreachable());
        };
        // Every call to the chat app first: each new file's own record.
        let mut found: Vec<(Option<Entry>, Option<Stored>, bool)> = vec![];
        for (id, newest) in ids {
            match store::by_stored(&cx.rows, &id).await? {
                Some(e) => found.push((Some(e), None, newest)),
                None => {
                    // Not this person's file, or gone: nothing to tell of it.
                    if let Ok(Some(f)) = cx.files.find_stored(&id).await? {
                        found.push((None, Some(f), newest));
                    }
                }
            }
        }
        let max = limits(cx).max_per_owner;
        let mut files = vec![];
        for (e, f, newest) in found {
            let e = match (e, f) {
                (Some(e), _) => e,
                (None, Some(f)) => {
                    match store::ensure(&cx.rows, &f, Origin::Sent, None, cx.now, max).await? {
                        Some((e, new)) => {
                            if new {
                                cx.later.add(READ, &e.id).await?;
                            }
                            e
                        }
                        None => continue,
                    }
                }
                (None, None) => continue,
            };
            files.push((e, newest));
        }
        Ok(block::block(&files))
    })
}
