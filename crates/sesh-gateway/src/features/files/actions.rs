//! files' handlers, one per action, and its hooks. The owner is the
//! kernel's; every outside call (the chat app, another feature's file,
//! the converter) is made before anything is written. sesh keeps every
//! file's bytes (specs/106): the chat app is where a file comes in, and
//! where a handed-over one is shown.

use super::out::{self, Make};
use super::read::{self, Reading};
use super::store::{self, Entry, New, Origin, State};
use super::{COPY, READ, block, limits, line};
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
    #[schemars(length(min = 1, max = 16_777_216))]
    pub text: String,
}

/// `give`'s arguments: one of the person's files, or a reference another
/// tool gave.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Give {
    #[schemars(length(min = 1, max = 64))]
    pub id: Option<String>,
    #[serde(rename = "ref")]
    #[schemars(length(min = 1, max = 64))]
    pub reference: Option<String>,
}

/// `keep`'s arguments: a file, by id or reference, and how to find it.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    #[schemars(length(min = 1, max = 64))]
    pub id: Option<String>,
    #[serde(rename = "ref")]
    #[schemars(length(min = 1, max = 64))]
    pub reference: Option<String>,
    /// A title to find it by.
    #[schemars(length(max = 120))]
    pub title: Option<String>,
    /// Up to 10 short tags.
    #[schemars(length(max = 10))]
    pub tags: Option<Vec<String>>,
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
    "At most {} files are written, made, handed over or kept in one run; nothing was done.";
const TOO_BIG: &str = "A written file is at most {} bytes; nothing was made.";
const NO_TEXT: Words = Words::new("A file needs some text; nothing was made.");
const ONE_OF: Words = Words::new("Name one file: its id, or a reference another tool gave.");
const UNKNOWN_REF: Words =
    Words::new("That file reference is unknown or has expired; nothing was done.");
const TOO_LARGE_PASS: Words =
    Words::new("The file is larger than sesh keeps or passes on; nothing was done.");
const ONE_OR_ALL: Words = Words::new("Name one file by its id, or all of them; not both.");
const NOT_YET: Words =
    Words::new("The file is still being copied into sesh; try again in a moment.");

/// A file in the chat app that couldn't be reached, as a refusal.
fn unreachable(e: ShelfError) -> Refusal {
    match e {
        ShelfError::Gone => Refusal::NotFound,
        ShelfError::NoKey => Refusal::Unavailable(NO_KEY),
        ShelfError::TooLarge | ShelfError::Down => Refusal::Unavailable(DOWN),
    }
}

/// When a file was taken or made, as an agent reads it: with its zone,
/// or marked as local time when it has none.
fn when(e: &Entry) -> Option<String> {
    let t = e.facts.taken.as_ref()?;
    Some(match &e.facts.zone {
        Some(z) => format!("{t}{z}"),
        None => format!("{t} (local time, no zone)"),
    })
}

/// An entry as an agent gets it; for the operator, no name, description,
/// subjects, title, tags or facts (L-CNT-014). Never a place.
fn summary(e: &Entry, names: bool) -> Value {
    let e = &*e.shown();
    let mut v = json!({
        "id": e.id,
        "kind": e.kind,
        "size": e.size,
        "from": e.origin,
        "read": e.state == State::Read,
        "kept": e.kept,
    });
    if names {
        v["name"] = json!(block::name(&e.name));
        if e.kept {
            v["title"] = json!(line(&e.title, 120));
            v["tags"] = json!(e.tags);
        }
        if let Some(w) = when(e) {
            v[if e.kind.starts_with("image/") {
                "taken"
            } else {
                "created"
            }] = json!(w);
        }
        if let Some(c) = &e.facts.camera {
            v["camera"] = json!(line(c, 120));
        }
        if let (Some(w), Some(h)) = (e.facts.width, e.facts.height) {
            v["pixels"] = json!(format!("{w} × {h}"));
        }
        if let Some(a) = &e.facts.author {
            v["author"] = json!(line(a, 120));
        }
        if let Some(n) = e.pages {
            v["pages"] = json!(n);
        }
    } else {
        v["at"] = json!(e.created_at);
    }
    match e.state {
        State::Read if names => {
            v["description"] = json!(e.description);
            v["subjects"] = json!(e.subjects);
            if !e.why.is_empty() {
                v["status"] = json!(e.why);
            }
        }
        State::Read => {}
        State::Waiting => v["status"] = json!("not read yet"),
        State::Reading => {
            v["status"] = json!(format!(
                "reading: {} of {} pages so far",
                e.pages_read,
                e.pages.unwrap_or(0)
            ))
        }
        State::Unread => v["status"] = json!(format!("can't be read: {}", e.why)),
    }
    v
}

fn names_for(cx: &Cx<'_>) -> bool {
    !matches!(cx.actor, Actor::Operator { .. })
}

/// Forgets an entry: it, its bytes and its index item (FR-014).
async fn forget(cx: &Cx<'_>, e: &Entry) -> Result<(), Refusal> {
    // The values the person moved into secrets from it go with it.
    if e.moved > 0 {
        cx.secrets.forget_found(&e.id, e.moved as usize).await?;
    }
    store::remove(&cx.rows, &cx.files, &e.id).await?;
    cx.index.remove(super::FILE_KIND, &e.id).await?;
    Ok(())
}

/// The owner's entry `id`: another person's id, a made-up one and one
/// never seen all answer `NotFound`. A file the person sent is theirs
/// only while it is still in their chat app (a deletion there is a
/// deletion here); `false` when it is gone.
async fn live(cx: &Cx<'_>, id: &str) -> Result<(Entry, bool), Refusal> {
    let e = store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?;
    let there = match (&e.stored, e.origin.as_str()) {
        (Some(s), "sent") => cx
            .files
            .find_stored(s)
            .await?
            .map_err(unreachable)?
            .is_some(),
        _ => true,
    };
    Ok((e, there))
}

/// Whether one more write, make, hand-over or keep fits this run, and,
/// for a new file, the person's bound.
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
    if new_file && store::count(&cx.rows).await? >= l.max_per_owner {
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

/// Enters a file the person sent in the chat app, from its own record;
/// its bytes are copied in next (`copy`). One larger than sesh keeps is
/// entered unread, with no bytes.
async fn enter_sent(cx: &Cx<'_>, f: &Stored) -> Result<Option<(Entry, bool)>, Refusal> {
    let l = limits(cx);
    let too_big = f.size > l.max_pass_bytes as i64;
    let got = store::add(
        &cx.rows,
        &cx.files,
        New {
            stored: Some(&f.id),
            name: &f.name,
            kind: &f.mime,
            size: f.size,
            origin: Origin::Sent,
            bytes: None,
            unread: too_big.then_some(read::TOO_LARGE),
        },
        cx.now,
        l.max_per_owner,
    )
    .await?;
    if let Some((e, true)) = &got {
        if too_big {
            read::index(cx, e, &Reading::default()).await?;
        } else {
            cx.later.add(COPY, &e.id).await?;
        }
    }
    Ok(got)
}

/// `files.list` (and `sesh files list <owner>`): the owner's files. A
/// new file in their chat app is entered and copied in; one the person
/// sent and then deleted there is forgotten.
pub fn list<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let remote = cx.files.stored().await?.map_err(unreachable)?;
        for f in &remote {
            enter_sent(cx, f).await?;
        }
        for e in store::all(&cx.rows).await? {
            if e.origin == Origin::Sent.as_str()
                && let Some(s) = &e.stored
                && !remote.iter().any(|f| &f.id == s)
            {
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

/// What an agent is told of a withheld file.
const WITHHELD_NOTE: Words = Words::new(
    "Something in this file looks like a key, a token or a password: each such value is replaced \
by its kind here, and the file is left out of search. The person has a card to say it's fine.",
);

/// `files.read`: a file's description and its text, a part at a time. A
/// file still waiting to be read is waited for, within the setting's
/// time; one being read in batches gives what is read so far.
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
        // Something in it looks like a secret: its kinds, its values
        // taken out, and the card that lets the person say it's fine
        // (specs/108 FR-031).
        let mut effects = vec![];
        if e.withheld() {
            out["withheld"] = json!(crate::core::secret_scan::kinds(&e.body));
            out["note"] = json!(WITHHELD_NOTE.text());
            effects.push(Effect::Show(crate::core::cx::CardRef::of(super::WITHHELD)));
        }
        let e = e.shown().into_owned();
        if !matches!(e.state, State::Read | State::Reading) {
            return Ok(Outcome::with(out, effects));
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
        Ok(Outcome::with(out, effects))
    })
}

/// A file the gateway just made from the agent's content: entered with
/// its bytes, waiting to be read back like any other.
async fn enter_made(cx: &Cx<'_>, name: &str, kind: &str, bytes: &[u8]) -> Result<Entry, Refusal> {
    let l = limits(cx);
    let (e, _) = store::add(
        &cx.rows,
        &cx.files,
        New {
            stored: None,
            name,
            kind,
            size: bytes.len() as i64,
            origin: Origin::Made,
            bytes: Some(bytes),
            unread: None,
        },
        cx.now,
        l.max_per_owner,
    )
    .await?
    .ok_or(Refusal::Conflict(FULL))?;
    cx.later.add(READ, &e.id).await?;
    used(cx).await?;
    Ok(e)
}

/// `files.write`: a plain file from the agent's text, among the owner's
/// files (L-FIL-011). Not shown until it is handed over.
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
        let e = enter_made(cx, &name, kind, args.text.as_bytes()).await?;
        Ok(Outcome::result(summary(&e, true)))
    })
}

/// `files.make`: a PDF or a spreadsheet the gateway writes from the
/// agent's plain content (L-FIL-016, L-FIL-017). A refusal keeps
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
        let (bytes, _) = if kind == out::PDF {
            out::pdf_of(&args)
        } else {
            out::xlsx_of(&args)
        }
        .map_err(Refusal::Invalid)?;
        room(cx, true).await?;
        let e = enter_made(cx, &name, kind, &bytes).await?;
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
            stored: e.stored.as_deref(),
        })
        .await
}

/// A file another tool gave by reference: its name, type and bytes,
/// read before anything is written.
async fn fetch(cx: &Cx<'_>, r: &str) -> Result<(String, String, Vec<u8>), Refusal> {
    let info = match cx.files.resolve(r).await {
        Ok(i) => i,
        Err(Refusal::NotFound) => return Err(Refusal::Invalid(UNKNOWN_REF)),
        Err(e) => return Err(e),
    };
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
    Ok((name, info.mime, bytes))
}

/// Enters a file passed on from another source, with its bytes.
async fn enter_passed(
    cx: &Cx<'_>,
    name: &str,
    kind: &str,
    bytes: &[u8],
    shown: Option<&str>,
) -> Result<Entry, Refusal> {
    let l = limits(cx);
    let (e, new) = store::add(
        &cx.rows,
        &cx.files,
        New {
            stored: shown,
            name,
            kind,
            size: bytes.len() as i64,
            origin: Origin::Passed,
            bytes: Some(bytes),
            unread: None,
        },
        cx.now,
        l.max_per_owner,
    )
    .await?
    .ok_or(Refusal::Conflict(FULL))?;
    if new {
        cx.later.add(READ, &e.id).await?;
    }
    Ok(e)
}

/// The file a give or a keep names: one of the owner's (by id, or by a
/// reference files issued), or a reference from another source, whose
/// name, type and bytes are read first. With `show`, the file is put in
/// the chat app as well, before anything is written.
enum Named {
    Own(Box<Entry>),
    Other {
        name: String,
        kind: String,
        bytes: Vec<u8>,
    },
}

async fn named(
    cx: &Cx<'_>,
    id: &Option<String>,
    reference: &Option<String>,
) -> Result<Named, Refusal> {
    let own = match (id, reference) {
        (Some(id), None) => Some(id.clone()),
        (None, Some(r)) => cx.files.own_key(r).await?,
        _ => return Err(Refusal::Invalid(ONE_OF)),
    };
    match (own, reference) {
        (Some(id), _) => {
            let (e, there) = live(cx, &id).await?;
            if !there {
                return Err(Refusal::NotFound);
            }
            Ok(Named::Own(Box::new(e)))
        }
        (None, Some(r)) => {
            let (name, kind, bytes) = fetch(cx, r).await?;
            Ok(Named::Other { name, kind, bytes })
        }
        (None, None) => Err(Refusal::Invalid(ONE_OF)),
    }
}

/// `files.give`: hands a file to the person, attached to the reply (or to
/// the run's posted result). One of their files, or a reference from
/// another source, which is first added to their files (L-ISO-066). A
/// file with no copy in the chat app is put there to be shown.
pub fn give<'a>(cx: &'a mut Cx<'_>, args: Give) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let e = match named(cx, &args.id, &args.reference).await? {
            Named::Own(e) => {
                let e = *e;
                room(cx, false).await?;
                // A made or passed file shown once may have been deleted
                // from the chat app since: shown again.
                let shown = match &e.stored {
                    Some(s) => cx
                        .files
                        .find_stored(s)
                        .await?
                        .map_err(unreachable)?
                        .is_some(),
                    None => false,
                };
                if shown {
                    e
                } else {
                    let bytes = store::bytes(&cx.rows, &cx.files, &e.id)
                        .await?
                        .ok_or(Refusal::Unavailable(NOT_YET))?;
                    let f = cx
                        .files
                        .show(&block::name(&e.name), &e.kind, bytes)
                        .await?
                        .map_err(unreachable)?;
                    store::set_stored(&cx.rows, &e.id, &f.id).await?;
                    Entry {
                        stored: Some(f.id),
                        ..e
                    }
                }
            }
            Named::Other { name, kind, bytes } => {
                room(cx, true).await?;
                let f = cx
                    .files
                    .show(&name, &kind, bytes.clone())
                    .await?
                    .map_err(unreachable)?;
                enter_passed(cx, &name, &kind, &bytes, Some(&f.id)).await?
            }
        };
        let r = issue(cx, &e).await?;
        used(cx).await?;
        Ok(Outcome::with(
            json!({"file": e.id, "given": true, "name": block::name(&e.name)}),
            vec![Effect::Attach(r)],
        ))
    })
}

/// A tag as kept: one line, at most 40 characters.
fn tags(given: &Option<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in given.iter().flatten() {
        let t = line(t, 40);
        if !t.is_empty() && !out.contains(&t) && out.len() < 10 {
            out.push(t);
        }
    }
    out
}

/// `files.keep`: keeps one of the person's files, or a file another tool
/// gave by reference (added to their files first), with a title and tags
/// to find it by; a kept file is never removed for its age (specs/106
/// FR-010).
pub fn keep<'a>(cx: &'a mut Cx<'_>, args: Keep) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let e = match named(cx, &args.id, &args.reference).await? {
            Named::Own(e) => {
                let e = *e;
                room(cx, false).await?;
                e
            }
            Named::Other { name, kind, bytes } => {
                room(cx, true).await?;
                enter_passed(cx, &name, &kind, &bytes, None).await?
            }
        };
        let title = args
            .title
            .as_deref()
            .map(|t| line(t, 120))
            .unwrap_or_default();
        let tags = tags(&args.tags);
        store::keep(&cx.rows, &e.id, &title, &tags).await?;
        let e = store::get(&cx.rows, &e.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        read::index(
            cx,
            &e,
            &Reading {
                description: e.description.clone(),
                subjects: e.subjects.clone(),
                body: e.body.clone(),
            },
        )
        .await?;
        used(cx).await?;
        Ok(Outcome::result(summary(&e, true)))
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

/// Removes entries for good: their copy in the chat app, as the owner,
/// then the entries, their bytes and what the index held (FR-015). One
/// whose copy the chat app can't be asked about now is kept, for next
/// time. How many went.
async fn remove_entries(cx: &Cx<'_>, entries: &[Entry]) -> Result<(usize, usize), Refusal> {
    let mut gone = vec![];
    for e in entries {
        let ok = match &e.stored {
            Some(s) => cx.files.delete_stored(s).await?.is_ok(),
            None => true,
        };
        if ok {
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

/// `fine`: the person's word, on the withheld card, that what looked like
/// a secret in a file isn't one; the file is indexed as it is
/// (specs/108 FR-032).
pub fn fine<'a>(cx: &'a mut Cx<'_>, args: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let e = store::get(&cx.rows, &args.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        store::set_withheld(&cx.rows, &e.id, store::FINE).await?;
        let e = store::get(&cx.rows, &e.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        let r = Reading {
            description: e.description.clone(),
            subjects: e.subjects.clone(),
            body: e.body.clone(),
        };
        read::index(cx, &e, &r).await?;
        Ok(Outcome::result(json!({"id": e.id, "fine": true}))
            .saying(Words::new("It's in search now, as it is.")))
    })
}

/// `to_secrets`: the person's word, on the withheld card, that what
/// looks like a secret in a file is one: each such value is kept in
/// sesh's secrets, the file's own bytes stay as they are (no cleaning
/// yet, owner 2026-12-22), its text is searched with those parts taken
/// out, and handing it to another tool still asks (specs/108 FR-032).
pub fn to_secrets<'a>(cx: &'a mut Cx<'_>, args: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let e = store::get(&cx.rows, &args.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        if !e.withheld() {
            return Err(Refusal::Conflict(NOTHING_HELD));
        }
        use crate::core::secret_scan::take_out;
        let (body, mut values) = take_out(&e.body);
        let (title, more) = take_out(&e.title);
        values.extend(more);
        if values.is_empty() {
            return Err(Refusal::Conflict(NOTHING_HELD));
        }
        let from = e.moved.max(0) as usize;
        for (n, v) in values.iter().enumerate() {
            cx.secrets.keep_found(&e.id, from + n, v).await?;
        }
        store::record_moved(
            &cx.rows,
            &e.id,
            &body,
            (from + values.len()) as i32,
            store::MOVED,
            None,
        )
        .await?;
        let mut e = store::get(&cx.rows, &e.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        e.title = title;
        let r = Reading {
            description: crate::core::secret_scan::redact(&e.description),
            subjects: crate::core::secret_scan::redact(&e.subjects),
            body: e.body.clone(),
        };
        read::index(cx, &e, &r).await?;
        Ok(
            Outcome::result(json!({"id": e.id, "moved": values.len()})).saying(Words::new(
                "Kept in sesh's secrets; the file is searched without them.",
            )),
        )
    })
}

const NOTHING_HELD: Words = Words::new("Nothing in this file is held back any more.");

/// Whether an agent's `ref` asks: the file's own bytes hold what looks
/// like a secret (specs/108 FR-033).
pub fn asks_ref<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        Ok(store::get(&cx.rows, &a.id)
            .await?
            .is_some_and(|e| e.holds_secrets()))
    })
}

/// Whether an agent's `read` asks: the file is sensitive (specs/108
/// FR-033, owner 2026-12-22).
pub fn asks_read<'a>(cx: &'a mut Cx<'_>, a: ReadArgs) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        Ok(store::get(&cx.rows, &a.id)
            .await?
            .is_some_and(|e| e.holds_secrets()))
    })
}

/// What a `read` ask is about, as a `ref` ask's.
pub fn about_read<'a>(
    cx: &'a mut Cx<'_>,
    a: ReadArgs,
) -> BoxFuture<'a, Result<Vec<crate::core::declare::Described>, Refusal>> {
    about_ref(cx, ById { id: a.id })
}

/// What a `ref` ask is about: the file's name and the kinds found in it.
pub fn about_ref<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<crate::core::declare::Described>, Refusal>> {
    Box::pin(async move {
        let Some(e) = store::get(&cx.rows, &a.id).await? else {
            return Ok(vec![]);
        };
        let kinds = crate::core::secret_scan::kinds(&e.body).join(", ");
        use crate::core::declare::{Described, Shows};
        Ok(vec![
            Described {
                label: Words::new("File"),
                value: block::name(&e.name),
                kind: Shows::Line,
            },
            Described {
                label: Words::new("Looks like it holds"),
                value: if kinds.is_empty() {
                    "a secret".to_string()
                } else {
                    kinds
                },
                kind: Shows::Line,
            },
        ])
    })
}

/// Housekeeping, once an hour for each owner: the files past the age
/// limit go as the operator's removal does (never with no limit set,
/// never a kept one), bytes left an hour with no entry, and old counts
/// of the per-run limit.
pub fn housekeeping<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let days = limits(cx).max_age_days;
        if days > 0 {
            let cutoff = cx.now.saturating_sub(days * 86_400);
            let old = store::older_than(&cx.rows, cutoff, 200).await?;
            remove_entries(cx, &old).await?;
        }
        store::prune_bytes(&cx.rows, &cx.files, 3_600).await?;
        store::prune_uses(&cx.rows, cx.now.saturating_sub(86_400)).await
    })
}

/// Before a turn: the conversation's files, from the chat's own record
/// read as the owner, never from a message's text (L-FIL-004). New ones
/// are entered, from each file's own record, and copied in.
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
        let mut files = vec![];
        for (e, f, newest) in found {
            let e = match (e, f) {
                (Some(e), _) => e,
                (None, Some(f)) => match enter_sent(cx, &f).await? {
                    Some((e, _)) => e,
                    None => continue,
                },
                (None, None) => continue,
            };
            files.push((e, newest));
        }
        Ok(block::block(&files))
    })
}
