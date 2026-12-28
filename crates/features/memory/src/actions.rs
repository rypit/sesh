//! Memory's actions: one handler each, whichever surface reached it (the
//! agent's tool, the person's card, the operator's command). The kernel
//! has authorised the actor, derived the owner, audited a change first
//! and opened the owner's transaction. A handler changes a file through
//! the folder store (`cx.folder()`), which records the change before the
//! disk and settles it with this transaction, and then brings search in
//! step with what the file now says.
//!
//! A model call (the search that finds a restated entry) is made before
//! anything is written, and nothing but text work is done while the
//! folder is held.

use super::cards;
use super::store::{self, Entry, FileKind};
use super::{KIND, Limits, OTHER, RUN, limits};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_core::time::At;
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::cx::{Actor, CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Shows, Words};
use sesh_gateway_core::folders::{Edit, Files, Kind, header};
use sesh_gateway_core::index::{Options, Put};
use sesh_gateway_core::input::NoArgs;
use std::collections::BTreeMap;

/// The handler type, as the declaration holds it.
type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

// -- Arguments: each action's own type, its schema derived from it -----------

/// `remember`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Remember {
    /// The entry, in a sentence.
    #[schemars(length(min = 1, max = 2000))]
    pub fact: String,
    /// A person it is about: it goes on their page.
    #[schemars(length(min = 1, max = 60))]
    pub about: Option<String>,
    /// A subject it belongs to: it goes on that page.
    #[schemars(length(min = 1, max = 60))]
    pub subject: Option<String>,
    /// A place the person named and calls by this name: it goes on that place's page.
    #[schemars(length(min = 1, max = 60))]
    pub place: Option<String>,
    /// With place: its street address, as the person gave it.
    #[schemars(length(min = 1, max = 200))]
    pub address: Option<String>,
    /// With place: lat,lon, as a map gave it.
    #[schemars(length(min = 3, max = 40))]
    pub point: Option<String>,
    /// With place: its time zone, an IANA name.
    #[schemars(length(min = 1, max = 64))]
    pub zone: Option<String>,
    /// A lasting fact, preference or commitment to have before you on every turn. The person is asked.
    #[serde(default)]
    pub lasting: bool,
}

/// `recall`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recall {
    /// The question.
    #[schemars(length(min = 1, max = 500))]
    pub query: String,
    /// At most this many entries (5 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
}

/// `read`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// A memory file, as recall names it: `MEMORY.md`, `people/sam.md`.
    #[schemars(length(min = 1, max = 200))]
    pub file: String,
    /// The first line to read (1 if left out).
    #[schemars(range(min = 1, max = 100000))]
    pub from: Option<u64>,
}

/// One entry, by the reference recall gave. A card sends it as `id`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ByRef {
    /// The entry's `ref`, as recall gave it.
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub r#ref: Option<String>,
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub id: Option<String>,
}

/// `edit`'s arguments: a file's whole text, and the version it was
/// written against. A card sends the file and the version as `id`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditFile {
    /// The file: `MEMORY.md`, `people/sam.md`.
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub file: Option<String>,
    /// The version of the file the text was written against; none for a
    /// file that isn't there yet.
    #[serde(default)]
    #[schemars(length(max = 40))]
    pub version: Option<String>,
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub id: Option<String>,
    /// The file's whole text.
    #[schemars(length(max = 262144))]
    pub text: String,
}

/// `put_back`'s arguments. A card sends both as `id`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PutBack {
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub file: Option<String>,
    /// The version to put back, as the file's history names it.
    #[serde(default)]
    #[schemars(length(max = 40))]
    pub version: Option<String>,
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub id: Option<String>,
}

// -- Words -------------------------------------------------------------------------

fn too_long(l: &Limits) -> Refusal {
    Refusal::Invalid(Words::fill(
        "An entry is 1 to {} characters on one line; nothing was saved.",
        vec![Slot::Num(l.max_chars as i64)],
    ))
}

const ONE_PLACE: Words = Words::new(
    "Give at most one of about, subject, place and lasting: an entry goes in one file. Nothing was saved.",
);
const WHERE_ONLY: Words = Words::new(
    "address, point and zone describe a place: give them with place. Nothing was saved.",
);
const BAD_POINT: Words =
    Words::new("point is lat,lon, like 38.8462,-77.3064, six decimals at most. Nothing was saved.");
const BAD_ZONE: Words =
    Words::new("zone must be a time zone like Europe/Lisbon. Nothing was saved.");
const NO_NAME: Words = Words::new("That name has no letters or digits; nothing was saved.");
const MOVED_ON: Words = Words::new(
    "The file changed after the person was asked, so nothing was changed. Make the call again to ask them from the file as it stands.",
);
const NOT_YOURS: Words = Words::new(
    "In a scheduled or job run you change only entries you saved in this run. Nothing was changed.",
);
const GATEWAYS: Words =
    Words::new("That line is the gateway's own record of a run; nothing was changed.");
const LIST_IS_OURS: Words = Words::new(
    "A list of pages is written by the gateway from the pages' headers; nothing was changed.",
);
const NO_FILE: Words = Words::new("That is not a memory file.");
const STALE: Words = Words::new(
    "The file changed since it was opened; nothing was saved. Open it again to see it as it stands.",
);
const BAD_HEADER: &str = "The header at the top doesn't read at line {}: each line is `key: value` between two `---` lines. Nothing was saved.";
const NO_VERSION: Words =
    Words::new("That is not a version in this file's history; nothing was changed.");
const CHAT_ONLY: Words = Words::new(
    "The long-term file changes only in a chat, on the person's yes. Nothing was changed.",
);

fn full(max: i64) -> Refusal {
    Refusal::Conflict(Words::fill(
        "There are {} entries already; forget some first. Nothing was saved.",
        vec![Slot::Num(max)],
    ))
}

fn long_full(words: usize) -> Refusal {
    Refusal::Conflict(Words::fill(
        "The long-term file is full: it holds at most {} words. Nothing was saved. Put this on a page or in today's note, or ask the person which entry to take out.",
        vec![Slot::Num(words as i64)],
    ))
}

// -- Where a call is made ------------------------------------------------------------

/// An agent's call in a schedule's or a job's run: nobody is there to
/// see what changes (threat model F8). Such a run adds to the day's note
/// and changes nothing else (FR-018).
fn unattended(cx: &Cx<'_>) -> bool {
    matches!(cx.actor, Actor::Agent { .. })
        && cx.run.as_ref().is_some_and(|r| r.started_by.is_some())
}

/// Today where the person is, and the time now in their zone
/// (specs/124).
pub fn today(cx: &Cx<'_>) -> (String, At) {
    let now = cx.at(cx.now);
    (now.day().to_string(), now)
}

/// A note's time line for `at`: its clock and offset, with its zone's
/// name when it isn't the note's (`old`'s header, else `at`'s own).
fn note_time(old: Option<&str>, at: &At) -> (String, String) {
    let zone = old
        .and_then(store::note_zone)
        .unwrap_or_else(|| at.zone().to_string());
    (at.clock_line(&zone), zone)
}

/// The file an entry goes in.
#[derive(Clone)]
enum Place {
    /// A file at a known path: the day's note, the long-term file.
    At(String),
    /// A page for the person or subject named, made if there is none.
    Page(FileKind, String),
}

impl Place {
    fn kind(&self) -> FileKind {
        match self {
            Place::At(p) => store::kind_of(p).unwrap_or(FileKind::Note),
            Place::Page(k, _) => *k,
        }
    }

    /// What a change to it reads: the file, or every page of its kind
    /// (to find the one named and to write their list).
    fn reads(&self) -> String {
        match self {
            Place::At(p) => p.clone(),
            Place::Page(k, _) => k.dir().unwrap_or(store::ROOT).to_string(),
        }
    }
}

/// A page's name as it was offered, made one line.
fn named(s: &str) -> Result<String, Refusal> {
    let name: String = header::one_line(s).chars().take(store::TITLE_MAX).collect();
    if !name.chars().any(char::is_alphanumeric) {
        return Err(Refusal::Invalid(NO_NAME));
    }
    Ok(name)
}

/// What `args` say of where a place is, checked (specs/124 FR-036).
fn where_of(args: &Remember) -> Result<store::Where, Refusal> {
    let w = store::Where {
        address: args
            .address
            .as_deref()
            .map(|a| header::one_line(a).chars().take(200).collect::<String>())
            .filter(|a| !a.trim().is_empty()),
        point: match args.point.as_deref() {
            Some(p) => Some(store::point(p).ok_or(Refusal::Invalid(BAD_POINT))?),
            None => None,
        },
        zone: match args.zone.as_deref().map(str::trim) {
            Some(z) if sesh_core::time::known_zone(z) => Some(z.to_string()),
            Some(_) => return Err(Refusal::Invalid(BAD_ZONE)),
            None => None,
        },
    };
    if args.place.is_none() && !w.is_empty() {
        return Err(Refusal::Invalid(WHERE_ONLY));
    }
    Ok(w)
}

/// Where `args` put an entry, for this caller.
fn place(cx: &Cx<'_>, args: &Remember) -> Result<Place, Refusal> {
    let given = [
        args.about.is_some(),
        args.subject.is_some(),
        args.place.is_some(),
        args.lasting,
    ];
    if given.iter().filter(|g| **g).count() > 1 {
        return Err(Refusal::Invalid(ONE_PLACE));
    }
    let note = Place::At(store::note_path(&today(cx).0));
    if unattended(cx) {
        return Ok(note);
    }
    Ok(
        match (&args.about, &args.subject, &args.place, args.lasting) {
            (Some(n), ..) => Place::Page(FileKind::Person, named(n)?),
            (_, Some(n), ..) => Place::Page(FileKind::Subject, named(n)?),
            (_, _, Some(n), _) => Place::Page(FileKind::Place, named(n)?),
            (.., true) => Place::At(store::LONG.to_string()),
            _ => note,
        },
    )
}

// -- Search ------------------------------------------------------------------------

/// A question's words, with nothing a phrase: quotes are only characters.
fn words_only(q: &str) -> String {
    q.replace(['"', '“', '”', '„', '«', '»'], " ")
}

/// The entries `text` may restate, by their references: those search
/// finds close in meaning, and those of this run among all it finds. A
/// search, so a model call: made before anything is written.
struct Close {
    /// Close in meaning to the new text.
    meant: Vec<String>,
    /// Saved in this run (a background run changes no other).
    mine: Vec<String>,
}

async fn close(cx: &Cx<'_>, l: &Limits, text: &str) -> Result<Close, Refusal> {
    let found = cx
        .index
        .search(
            &words_only(text),
            &Options {
                kind: Some(KIND),
                limit: 8,
                min_similarity: Some(l.dedup),
                ..Options::default()
            },
        )
        .await?;
    let run = cx.run.as_ref().map(|r| r.id.0);
    Ok(Close {
        meant: found
            .hits
            .iter()
            .filter(|h| h.matched.meaning)
            .map(|h| h.r#ref.clone())
            .collect(),
        mine: found
            .hits
            .iter()
            .filter(|h| run.is_some() && h.fields["run"].as_i64() == run)
            .map(|h| h.r#ref.clone())
            .collect(),
    })
}

/// `old` with the entry `text` on `line` in it: in place of the entry it
/// restates (the same words, or close in meaning and sharing half the
/// words), or added. The new text and the line it replaced.
fn placed(
    path: &str,
    kind: FileKind,
    old: &str,
    text: &str,
    line: &str,
    close: &Close,
    only_mine: bool,
) -> (String, Option<String>) {
    let same = store::normalised(text);
    let hit = store::entries(kind, old).into_iter().find(|e| {
        let r = store::reference(path, &e.raw);
        !e.gateways
            && (!only_mine || close.mine.contains(&r))
            && (store::normalised(&e.text) == same
                || (close.meant.contains(&r) && store::restates(text, &e.text)))
    });
    match hit {
        Some(e) => (
            store::resummarised(kind, &store::with_line(old, e.line, line), &e.text),
            Some(e.raw),
        ),
        None => (store::with_entry(kind, old, line), None),
    }
}

/// The file an entry's page is, among `files`, and whether it is new.
fn page_path(files: &Files, kind: FileKind, name: &str) -> (String, bool) {
    let dir = kind.dir().unwrap_or(store::ROOT);
    match store::page_named(kind, files, dir, name) {
        Some(p) => (p, false),
        None => (store::new_path(files, dir, name), true),
    }
}

/// The edits that write `path` as `new` (none: take it out) and, for a
/// page, its directory's list from the headers as they will stand.
fn edits(files: &Files, path: &str, new: Option<&str>, today: &str) -> Vec<Edit> {
    let mut out = vec![match new {
        Some(t) => Edit::put(path, t),
        None => Edit::remove(path),
    }];
    let Some(kind) = store::kind_of(path) else {
        return out;
    };
    let Some(dir) = kind.dir() else {
        return out;
    };
    let mut texts: BTreeMap<String, String> = files
        .iter()
        .filter(|(p, _)| p.starts_with(dir))
        .map(|(p, t)| (p.clone(), t.text.clone()))
        .collect();
    match new {
        Some(t) => texts.insert(path.to_string(), t.to_string()),
        None => texts.remove(path),
    };
    let list = format!("{dir}{}", store::LIST);
    let old = files.get(&list).map(|t| t.text.as_str());
    let text = store::list_text(kind, dir, &texts, old, &[path.to_string()], today);
    out.push(match text.is_empty() {
        true => Edit::remove(list),
        false => Edit::put(list, text),
    });
    out
}

/// Brings search in step with one file: `old` and `new` are its text
/// before and after. Each entry is one item; `run` marks the ones this
/// call added, so a background run can tell its own.
async fn sync(
    cx: &Cx<'_>,
    path: &str,
    old: Option<&str>,
    new: Option<&str>,
    run: Option<i64>,
) -> Result<(), Refusal> {
    if store::is_other(path) {
        return sync_other(cx, path, new).await;
    }
    let Some(kind) = store::kind_of(path) else {
        return Ok(());
    };
    if kind == FileKind::Note {
        sync_runs(cx, path, old, new).await?;
    }
    let of = |t: Option<&str>| -> Vec<Entry> {
        t.map(|t| store::entries(kind, t))
            .unwrap_or_default()
            .into_iter()
            .filter(|e| !e.gateways)
            .collect()
    };
    let (was, is) = (of(old), of(new));
    let title = |t: Option<&str>| t.map(|t| search_title(kind, path, t));
    let retitled = title(old) != title(new);
    let now_title = title(new).unwrap_or_default();
    for e in &was {
        if !is.iter().any(|n| n.raw == e.raw) {
            cx.index
                .remove(KIND, &store::reference(path, &e.raw))
                .await?;
        }
    }
    for e in &is {
        let fresh = !was.iter().any(|o| o.raw == e.raw);
        if !fresh && !retitled {
            continue;
        }
        let r = store::reference(path, &e.raw);
        let fields = match fresh {
            true => json!({ "run": run }),
            false => cx.index.fields(KIND, &r).await?.unwrap_or(json!({})),
        };
        cx.index
            .put(Put {
                kind: KIND,
                r#ref: &r,
                title: &now_title,
                fields,
                body: &e.text,
                ttl: None,
            })
            .await?;
    }
    Ok(())
}

/// Brings search in step with the gateway's sections of one note: each
/// section one `run` item, never a memory line (specs/120 FR-009).
async fn sync_runs(
    cx: &Cx<'_>,
    path: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<(), Refusal> {
    let of = |t: Option<&str>| t.map(store::sections).unwrap_or_default();
    let (was, is) = (of(old), of(new));
    for s in &was {
        if !is.iter().any(|n| n.raw == s.raw) {
            cx.index
                .remove(RUN, &store::run_reference(path, &s.raw))
                .await?;
        }
    }
    for s in &is {
        if !was.iter().any(|o| o.raw == s.raw) {
            put_run(cx, path, s).await?;
        }
    }
    Ok(())
}

async fn put_run(cx: &Cx<'_>, path: &str, s: &store::Section) -> Result<(), Refusal> {
    cx.index
        .put(Put {
            kind: RUN,
            r#ref: &store::run_reference(path, &s.raw),
            title: &s.called,
            fields: json!({ "minute": store::minute_of(&s.time), "offset": store::offset_of(&s.time) }),
            body: &s.lines,
            ttl: None,
        })
        .await
}

/// Brings search in step with another file under `memory/`: its text
/// as written, or nothing once it is gone (specs/120 FR-010).
async fn sync_other(cx: &Cx<'_>, path: &str, new: Option<&str>) -> Result<(), Refusal> {
    match new.filter(|t| !t.trim().is_empty() && store::is_text(t)) {
        Some(text) => {
            let name = path.rsplit('/').next().unwrap_or(path);
            cx.index
                .put(Put {
                    kind: OTHER,
                    r#ref: path,
                    title: name,
                    fields: json!({}),
                    body: text,
                    ttl: None,
                })
                .await
        }
        None => cx.index.remove(OTHER, path).await.map(|_| ()),
    }
}

/// The title an entry is searched under: its page's name, so "Mia" finds
/// what Mia's page says; none for the long-term file and a day's note,
/// whose names would only add a passage to every entry.
fn search_title(kind: FileKind, path: &str, text: &str) -> String {
    match kind {
        FileKind::Person | FileKind::Subject | FileKind::Place => store::title_of(kind, path, text),
        _ => String::new(),
    }
}

/// What one change to one file came to, for search and the answer.
struct Done {
    path: String,
    old: Option<String>,
    new: Option<String>,
    /// The line a new entry took the place of.
    replaced: Option<String>,
    /// The new entry's line.
    line: String,
}

// -- remember ----------------------------------------------------------------------

/// The version a yes to a change of the long-term file is for: the
/// file's, or these words for no file yet.
const NO_FILE_YET: &str = "none";

/// Whether an agent's `remember` asks the person: in a chat, when the
/// entry is for the long-term file (FR-012). It leaves the file's
/// version as the ask's mark, so the yes counts only for the lines the
/// person was shown. Never in another run, where the entry goes to the
/// day's note: nobody is there to answer.
pub fn asks_remember<'a>(
    cx: &'a mut Cx<'_>,
    args: Remember,
) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let text = store::clean(&args.fact);
        if text.is_empty() || text.chars().count() > l.max_chars {
            return Err(too_long(&l));
        }
        if !matches!(place(cx, &args)?, Place::At(p) if p == store::LONG) {
            return Ok(false);
        }
        // Refused before anyone is asked, if it would not fit (FR-013).
        let (new, _, old) = long_after(cx, &l, &text).await?;
        if store::word_count(&new) > l.long_words {
            return Err(long_full(l.long_words));
        }
        cx.see(old.map(|t| t.1).unwrap_or_else(|| NO_FILE_YET.to_string()));
        Ok(true)
    })
}

/// The long-term file as it would stand with `text` in it: its new text,
/// the line replaced, and the file now (its text and version).
#[allow(clippy::type_complexity)]
async fn long_after(
    cx: &Cx<'_>,
    l: &Limits,
    text: &str,
) -> Result<(String, Option<String>, Option<(String, String)>), Refusal> {
    let near = close(cx, l, text).await?;
    let folder = cx.folder()?;
    let now = folder.read(store::LONG).await?;
    // The entry is the chat's, whoever is looking: the agent whose call
    // asks, or the person the card is drawn for.
    let line = store::line_for(
        FileKind::Long,
        text,
        &today(cx).0,
        "",
        &sesh_gateway_core::folders::origin_words("chat", None),
    );
    let old = now.as_ref().map(|t| t.text.as_str()).unwrap_or("");
    let (new, replaced) = placed(store::LONG, FileKind::Long, old, text, &line, &near, false);
    Ok((new, replaced, now.map(|t| (t.text, t.version))))
}

/// The few lines of `text` around line `at` (from 1), as a card quotes
/// them.
fn around(text: &str, at: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return "(nothing yet)".to_string();
    }
    let from = at.saturating_sub(3).min(lines.len().saturating_sub(1));
    let to = (at + 1).min(lines.len());
    lines[from..to].join("\n")
}

/// What a `remember` ask is about: the long-term file's lines before
/// and after, where the entry goes.
pub fn about_remember<'a>(
    cx: &'a mut Cx<'_>,
    args: Remember,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let text = store::clean(&args.fact);
        let (new, _, old) = long_after(cx, &l, &text).await?;
        let old = old.map(|t| t.0).unwrap_or_default();
        // Where the new line stands in the file after.
        let at = old
            .lines()
            .zip(new.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(old.lines().count())
            + 1;
        // The lines before and after show the entry, and the one it
        // replaces, if any: nothing else, so the card fits a phone.
        Ok(vec![
            Described {
                label: Words::new("The file now"),
                value: around(&old, at),
                kind: Shows::Quote,
            },
            Described {
                label: Words::new("The file after"),
                value: around(&new, at),
                kind: Shows::Quote,
            },
        ])
    })
}

/// `memory.remember`: the agent's one save call. The entry goes to the
/// day's note, to a person's or a subject's page, or (on the person's
/// yes) to the long-term file; one that restates an entry of that file
/// takes its place. The gateway writes the stamp.
pub fn remember<'a>(cx: &'a mut Cx<'_>, args: Remember) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let text = store::clean(&args.fact);
        if text.is_empty() || text.chars().count() > l.max_chars {
            return Err(too_long(&l));
        }
        let where_ = where_of(&args)?;
        let place = place(cx, &args)?;
        let kind = place.kind();
        let alone = unattended(cx);
        let noted_only = alone
            && (args.about.is_some()
                || args.subject.is_some()
                || args.place.is_some()
                || args.lasting);
        // A change to the long-term file is the stored call of the
        // person's yes, for the file as they were shown it.
        let seen = match kind {
            FileKind::Long if matches!(cx.actor, Actor::Agent { .. }) => {
                if !cx.on_yes() {
                    return Err(Refusal::Conflict(CHAT_ONLY));
                }
                Some(cx.seen().unwrap_or(NO_FILE_YET).to_string())
            }
            _ => None,
        };
        // The only model call, before any write.
        let near = close(cx, &l, &text).await?;
        let at_limit = cx.index.held(KIND).await?.len() as i64 >= l.max_entries;
        let folder = cx.folder()?;
        // The file as the person was shown it, if it was there.
        let shown = match seen.as_deref() {
            Some(v) if v != NO_FILE_YET => folder.kept(v).await?,
            _ => None,
        };
        let stamp = folder.stamp();
        let (date, time) = today(cx);
        let reads = place.reads();
        let (long_words, max_entries) = (l.long_words, l.max_entries);
        let (text_in, day) = (text.clone(), date.clone());
        let (_, done) = folder
            .change(Kind::Changed, &[reads.as_str()], move |files| {
                let (path, new_page) = match &place {
                    Place::At(p) => (p.clone(), false),
                    Place::Page(k, name) => page_path(files, *k, name),
                };
                let old = files.get(&path);
                let (clock, note_zone) = note_time(old.map(|t| t.text.as_str()), &time);
                let line = store::line_for(kind, &text_in, &day, &clock, &stamp);
                if let Some(seen) = &seen {
                    let now = old.map(|t| t.version.as_str()).unwrap_or(NO_FILE_YET);
                    // The file moved on since the person was asked (an
                    // edit, or another yes): theirs still stands if the
                    // entry goes in as it was shown, in the place of the
                    // same line or of none.
                    if now != seen {
                        let at = |t: &str| placed(&path, kind, t, &text_in, &line, &near, alone).1;
                        let then = at(shown.as_deref().unwrap_or(""));
                        let is = at(old.map(|t| t.text.as_str()).unwrap_or(""));
                        if then != is {
                            return Err(Refusal::Conflict(MOVED_ON));
                        }
                    }
                }
                let (new, replaced) = match (old, &place) {
                    (None, Place::Page(FileKind::Place, name)) if new_page => {
                        (store::new_place(name, &text_in, &line, &where_), None)
                    }
                    (None, Place::Page(k, name)) if new_page => {
                        (store::new_page(*k, name, &text_in, &line), None)
                    }
                    (old, _) => placed(
                        &path,
                        kind,
                        old.map(|t| t.text.as_str()).unwrap_or(""),
                        &text_in,
                        &line,
                        &near,
                        alone,
                    ),
                };
                // A new note names the zone its times are in; a place's
                // page keeps where it is.
                let new = match kind {
                    FileKind::Note => store::with_note_zone(&new, &note_zone),
                    FileKind::Place if !where_.is_empty() => store::with_where(&new, &where_),
                    _ => new,
                };
                if replaced.is_none() && at_limit {
                    return Err(full(max_entries));
                }
                if kind == FileKind::Long && store::word_count(&new) > long_words {
                    return Err(long_full(long_words));
                }
                let made = Done {
                    old: old.map(|t| t.text.clone()),
                    new: Some(new.clone()),
                    replaced,
                    line,
                    path: path.clone(),
                };
                Ok((edits(files, &path, Some(&new), &day), made))
            })
            .await?;
        let run = cx.run.as_ref().map(|r| r.id.0);
        sync(
            cx,
            &done.path,
            done.old.as_deref(),
            done.new.as_deref(),
            run,
        )
        .await?;
        let mut out = json!({
            "status": if done.replaced.is_some() { "updated" } else { "added" },
            "file": store::short(&done.path),
            "ref": store::reference(&done.path, &done.line),
        });
        if noted_only {
            out["noted_only"] = json!(true);
            out["note"] = json!(
                "In a scheduled or job run an entry goes to today's note only. A page or the long-term file changes in a chat."
            );
        }
        Ok(Outcome::result(out))
    })
}

// -- recall, read ------------------------------------------------------------------

/// One found entry, as recall and the turn's notes give it.
pub struct Found {
    pub path: String,
    pub entry: Entry,
}

/// The entries search finds for `query`, each read from its file as it
/// stands: one forgotten or edited since is never given, whatever the
/// index still holds.
pub async fn find(
    cx: &Cx<'_>,
    l: &Limits,
    query: &str,
    limit: usize,
) -> Result<Vec<Found>, Refusal> {
    let limit = limit.clamp(1, 20);
    let found = cx
        .index
        .search(
            &words_only(query),
            &Options {
                kind: Some(KIND),
                limit: (limit * 2).min(20),
                margin: Some(l.margin),
                min_similarity: Some(l.min_similarity),
                ..Options::default()
            },
        )
        .await?;
    let folder = cx.folder()?;
    let mut texts: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut out: Vec<Found> = vec![];
    for h in &found.hits {
        let Some((path, _)) = store::parse_ref(&h.r#ref) else {
            continue;
        };
        if !texts.contains_key(&path) {
            let t = folder.read(&path).await?.map(|t| t.text);
            texts.insert(path.clone(), t);
        }
        let (Some(Some(text)), Some(kind)) = (texts.get(&path), store::kind_of(&path)) else {
            continue;
        };
        let entry = store::entries(kind, text)
            .into_iter()
            .find(|e| store::reference(&path, &e.raw) == h.r#ref);
        if let Some(entry) = entry
            && !out
                .iter()
                .any(|f| f.path == path && f.entry.line == entry.line)
        {
            out.push(Found { path, entry });
        }
        if out.len() == limit {
            break;
        }
    }
    Ok(out)
}

/// `memory.recall`: the entries most related to a question, by words and
/// meaning, each with its file, its line and where it came from.
pub fn recall<'a>(cx: &'a mut Cx<'_>, args: Recall) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let found = find(cx, &l, &args.query, args.limit.unwrap_or(5) as usize).await?;
        Ok(Outcome::result(json!(
            found
                .iter()
                .map(|f| json!({
                    "kind": "memory",
                    "text": f.entry.text,
                    "file": store::short(&f.path),
                    "line": f.entry.line,
                    "ref": store::reference(&f.path, &f.entry.raw),
                    "from": f.entry.from,
                }))
                .collect::<Vec<_>>()
        )))
    })
}

/// How many lines one read gives.
const WINDOW: usize = 60;

/// `memory.read`: a part of one memory file, with line numbers.
pub fn read<'a>(cx: &'a mut Cx<'_>, args: Read) -> Run<'a> {
    Box::pin(async move {
        let path = store::path_of(&args.file).ok_or(Refusal::Invalid(NO_FILE))?;
        let text = cx
            .folder()?
            .read(&path)
            .await?
            .ok_or(Refusal::NotFound)?
            .text;
        let from = args.from.unwrap_or(1).max(1) as usize;
        let lines: Vec<Value> = text
            .lines()
            .enumerate()
            .skip(from - 1)
            .take(WINDOW)
            .map(|(i, l)| json!({"n": i + 1, "text": l}))
            .collect();
        Ok(Outcome::result(json!({
            "kind": "memory",
            "file": store::short(&path),
            "from": from,
            "lines": lines,
            "total": text.lines().count(),
        })))
    })
}

// -- forget ------------------------------------------------------------------------

fn ref_of(args: &ByRef) -> Result<(String, String, String), Refusal> {
    // A card's row names the entry as its id.
    let r = args
        .id
        .as_deref()
        .or(args.r#ref.as_deref())
        .ok_or(Refusal::NotFound)?;
    let (path, digest) = store::parse_ref(r).ok_or(Refusal::NotFound)?;
    Ok((r.trim().to_string(), path, digest))
}

/// The entry of `text` that reference `r` names, if it still reads as it
/// did.
fn entry_of(path: &str, text: &str, r: &str) -> Option<Entry> {
    let kind = store::kind_of(path)?;
    store::entries(kind, text)
        .into_iter()
        .find(|e| store::reference(path, &e.raw) == r)
}

/// Whether an agent's `forget` asks: in a chat, of an entry in the
/// long-term file (FR-017). In another run the handler refuses it.
pub fn asks_forget<'a>(cx: &'a mut Cx<'_>, args: ByRef) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        let (r, path, _) = ref_of(&args)?;
        if unattended(cx) || path != store::LONG {
            return Ok(false);
        }
        let file = cx.folder()?.read(&path).await?.ok_or(Refusal::NotFound)?;
        entry_of(&path, &file.text, &r).ok_or(Refusal::NotFound)?;
        cx.see(file.version);
        Ok(true)
    })
}

/// What a `forget` ask is about: the entry's line, as the file has it.
pub fn about_forget<'a>(
    cx: &'a mut Cx<'_>,
    args: ByRef,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let (r, path, _) = ref_of(&args)?;
        let file = cx.folder()?.read(&path).await?.ok_or(Refusal::NotFound)?;
        let e = entry_of(&path, &file.text, &r).ok_or(Refusal::NotFound)?;
        Ok(vec![Described {
            label: Words::new("The entry"),
            value: e.raw,
            kind: Shows::Quote,
        }])
    })
}

/// `memory.forget`: one entry leaves its file and search, as one change.
/// The folder's history keeps the version before; it is not rewritten.
pub fn forget<'a>(cx: &'a mut Cx<'_>, args: ByRef) -> Run<'a> {
    Box::pin(async move {
        let (r, path, _) = ref_of(&args)?;
        let agent = matches!(cx.actor, Actor::Agent { .. });
        if unattended(cx) {
            // Only what this run saved.
            let run = cx.run.as_ref().map(|x| x.id.0);
            let fields = cx.index.fields(KIND, &r).await?;
            if run.is_none() || fields.and_then(|f| f["run"].as_i64()) != run {
                return Err(Refusal::Conflict(NOT_YOURS));
            }
        }
        let seen = match (agent, path == store::LONG) {
            (true, true) => {
                if !cx.on_yes() {
                    return Err(Refusal::Conflict(CHAT_ONLY));
                }
                Some(cx.seen().unwrap_or(NO_FILE_YET).to_string())
            }
            _ => None,
        };
        let day = today(cx).0;
        let folder = cx.folder()?;
        let (p, r2) = (path.clone(), r.clone());
        let reads = match store::kind_of(&path).and_then(FileKind::dir) {
            Some(dir) => dir.to_string(),
            None => path.clone(),
        };
        let (_, done) = folder
            .change(Kind::Forgot, &[reads.as_str()], move |files| {
                let file = files.get(&p).ok_or(Refusal::NotFound)?;
                if seen.as_deref().is_some_and(|s| s != file.version) {
                    return Err(Refusal::Conflict(MOVED_ON));
                }
                let e = entry_of(&p, &file.text, &r2).ok_or(Refusal::NotFound)?;
                if e.gateways && agent {
                    return Err(Refusal::Invalid(GATEWAYS));
                }
                let new = store::without_line(&file.text, e.line);
                let new = match store::kind_of(&p) {
                    Some(kind) => store::resummarised(kind, &new, &e.text),
                    None => new,
                };
                let made = Done {
                    path: p.clone(),
                    old: Some(file.text.clone()),
                    new: Some(new.clone()),
                    replaced: Some(e.raw.clone()),
                    line: String::new(),
                };
                Ok((edits(files, &p, Some(&new), &day), made))
            })
            .await?;
        sync(
            cx,
            &done.path,
            done.old.as_deref(),
            done.new.as_deref(),
            None,
        )
        .await?;
        Ok(Outcome::result(json!({"forgotten": true})).saying(Words::new("Forgotten.")))
    })
}

/// `memory.forget_all`: every memory file of the owner's (the
/// operator's), as one change, and every item of search.
pub fn forget_all<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let folder = cx.folder()?;
        let (written, n) = folder
            .change(Kind::Removed, &[store::ROOT], |files| {
                let edits: Vec<Edit> = files.keys().map(|p| Edit::remove(p.clone())).collect();
                let n = files
                    .iter()
                    .filter_map(|(p, t)| Some(store::entries(store::kind_of(p)?, &t.text).len()))
                    .sum::<usize>();
                Ok((edits, n))
            })
            .await?;
        cx.index.remove_all(Some(KIND)).await?;
        Ok(Outcome::result(
            json!({"forgotten": n, "files": written.len()}),
        ))
    })
}

// -- The person's and the operator's own changes ---------------------------------------

/// The file and the version a card's `id` names: `<key>:<version>`.
fn of_id(id: &str) -> Option<(String, String)> {
    let (key, version) = id.rsplit_once(':')?;
    Some((store::path_of_key(key)?, version.to_string()))
}

/// The file and version an action was given, as arguments or as a
/// card's `id`.
fn file_and_version(
    file: &Option<String>,
    version: &Option<String>,
    id: &Option<String>,
) -> Result<(String, String), Refusal> {
    match (id, file) {
        // A card's row names both as its id.
        (Some(id), _) => of_id(id).ok_or(Refusal::Invalid(NO_FILE)),
        (None, Some(f)) => Ok((
            store::path_of(f).ok_or(Refusal::Invalid(NO_FILE))?,
            version.clone().unwrap_or_default(),
        )),
        (None, None) => Err(Refusal::Invalid(NO_FILE)),
    }
}

/// Writes `path` as `text` (the person's own change, or a version put
/// back), with its directory's list, as one change of `kind`; `from` is
/// the version the text was written against, checked under the lock.
async fn save(
    cx: &Cx<'_>,
    kind: Kind,
    path: &str,
    text: String,
    from: Option<String>,
) -> Result<bool, Refusal> {
    let file = store::kind_of(path).ok_or(Refusal::Invalid(NO_FILE))?;
    if file == FileKind::List {
        return Err(Refusal::Invalid(LIST_IS_OURS));
    }
    if let Err(e) = header::read(&text) {
        return Err(Refusal::Invalid(Words::fill(
            BAD_HEADER,
            vec![Slot::Num(e.line() as i64)],
        )));
    }
    let mut text = text.replace("\r\n", "\n");
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let day = today(cx).0;
    let folder = cx.folder()?;
    let reads = match file.dir() {
        Some(dir) => dir.to_string(),
        None => path.to_string(),
    };
    let p = path.to_string();
    let (written, done) = folder
        .change(kind, &[reads.as_str()], move |files| {
            let old = files.get(&p);
            if let Some(from) = &from {
                let now = old.map(|t| t.version.as_str()).unwrap_or("");
                if now != from {
                    return Err(Refusal::Conflict(STALE));
                }
            }
            if old.is_some_and(|t| t.text == text) {
                return Ok((vec![], None));
            }
            let made = Done {
                path: p.clone(),
                old: old.map(|t| t.text.clone()),
                new: Some(text.clone()),
                replaced: None,
                line: String::new(),
            };
            Ok((edits(files, &p, Some(&text), &day), Some(made)))
        })
        .await?;
    if let Some(done) = done {
        sync(
            cx,
            &done.path,
            done.old.as_deref(),
            done.new.as_deref(),
            None,
        )
        .await?;
    }
    Ok(!written.is_empty())
}

/// `memory.edit`: the person's (or the operator's) own text for a file,
/// naming the version it was written against. Over a newer version it is
/// refused and nothing is written. A list is nobody's to edit.
pub fn edit<'a>(cx: &'a mut Cx<'_>, args: EditFile) -> Run<'a> {
    Box::pin(async move {
        let (path, version) = file_and_version(&args.file, &args.version, &args.id)?;
        let changed = save(cx, Kind::Changed, &path, args.text, Some(version)).await?;
        let o = Outcome::result(json!({"edited": changed, "file": store::short(&path)}));
        Ok(o.saying(Words::new(if changed {
            "Saved."
        } else {
            "Nothing changed."
        })))
    })
}

/// `memory.put_back`: a file as one of its earlier versions had it. It is
/// itself a change; nothing of the history is rewritten.
pub fn put_back<'a>(cx: &'a mut Cx<'_>, args: PutBack) -> Run<'a> {
    Box::pin(async move {
        let (path, version) = file_and_version(&args.file, &args.version, &args.id)?;
        let folder = cx.folder()?;
        let known =
            folder.history(&path, 200).await?.iter().any(|w| {
                w.before.as_deref() == Some(&version) || w.after.as_deref() == Some(&version)
            });
        if folder.read(&path).await?.is_none() && !known {
            return Err(Refusal::NotFound);
        }
        let text = match known {
            true => folder.kept(&version).await?,
            false => None,
        }
        .ok_or(Refusal::Invalid(NO_VERSION))?;
        let changed = save(cx, Kind::PutBack, &path, text, None).await?;
        let o = Outcome::result(json!({"put_back": changed, "file": store::short(&path)}));
        Ok(o.saying(Words::new(if changed {
            "Put back."
        } else {
            "It already reads that way."
        })))
    })
}

// -- Lists, the card, search's upkeep ----------------------------------------------------

/// One file as the card and the operator's list show it.
pub struct FileRow {
    pub path: String,
    pub kind: FileKind,
    pub title: String,
    pub summary: String,
    pub entries: usize,
    /// When it last changed; 0 if nothing recorded it.
    pub at: i64,
}

/// Every memory file, the lists left out: the long-term file, then
/// people, subjects and notes, each newest first.
pub async fn files(cx: &Cx<'_>) -> Result<Vec<FileRow>, Refusal> {
    let folder = cx.folder()?;
    let all = folder.read_all(store::ROOT).await?;
    let when: BTreeMap<String, i64> = folder
        .list(store::ROOT)
        .await?
        .into_iter()
        .map(|l| (l.path, l.at))
        .collect();
    let mut rows: Vec<FileRow> = all
        .iter()
        .filter_map(|(p, t)| {
            let kind = store::kind_of(p).filter(|k| *k != FileKind::List)?;
            let page = store::page_of(kind, p, &t.text);
            Some(FileRow {
                path: p.clone(),
                kind,
                title: store::title_of(kind, p, &t.text),
                summary: page.summary,
                entries: store::entries(kind, &t.text).len(),
                at: when.get(p).copied().unwrap_or(0),
            })
        })
        .collect();
    let order = |k: FileKind| match k {
        FileKind::Long => 0,
        FileKind::Person => 1,
        FileKind::Subject => 2,
        FileKind::Place => 3,
        _ => 4,
    };
    rows.sort_by(|a, b| {
        order(a.kind).cmp(&order(b.kind)).then(match a.kind {
            // A note's name is its day.
            FileKind::Note => b.path.cmp(&a.path),
            _ => b.at.cmp(&a.at).then(a.title.cmp(&b.title)),
        })
    });
    Ok(rows)
}

fn row_json(f: &FileRow) -> Value {
    json!({
        "file": store::short(&f.path),
        "title": f.title,
        "summary": f.summary,
        "entries": f.entries,
        "changed_at": f.at,
    })
}

/// `memory.list`: the operator's list of the person's memory files.
pub fn list<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let rows = files(cx).await?;
        Ok(Outcome::result(json!(
            rows.iter().map(row_json).collect::<Vec<_>>()
        )))
    })
}

/// `memory.show`: the person's memory card, and what it shows (each
/// file, what it is called and how many entries it has). A read, never
/// refused for where it is made: the core says where the card went.
pub fn show<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let rows = files(cx).await?;
        let entries: usize = rows.iter().map(|r| r.entries).sum();
        Ok(Outcome::with(
            sesh_gateway_core::shown::summary(
                vec![("files", rows.iter().map(row_json).collect())],
                &[("entries", json!(entries))],
            ),
            vec![Effect::Show(CardRef::of(super::MEMORY_CARD))],
        ))
    })
}

/// Brings search in step with every memory file as it stands: missing
/// items put, items no entry stands behind removed. How many changed.
async fn reindex_all(cx: &Cx<'_>) -> Result<usize, Refusal> {
    let all = cx.folder()?.read_all(store::ROOT).await?;
    let held: Vec<String> = cx
        .index
        .held(KIND)
        .await?
        .into_iter()
        .map(|h| h.0)
        .collect();
    let mut want: Vec<String> = vec![];
    let mut changed = 0;
    for (path, t) in &all {
        let Some(kind) = store::kind_of(path) else {
            continue;
        };
        let title = search_title(kind, path, &t.text);
        for e in store::entries(kind, &t.text).iter().filter(|e| !e.gateways) {
            let r = store::reference(path, &e.raw);
            if !held.contains(&r) {
                changed += 1;
                cx.index
                    .put(Put {
                        kind: KIND,
                        r#ref: &r,
                        title: &title,
                        fields: json!({ "run": null }),
                        body: &e.text,
                        ttl: None,
                    })
                    .await?;
            }
            want.push(r);
        }
    }
    for r in held.iter().filter(|r| !want.contains(r)) {
        cx.index.remove(KIND, r).await?;
        changed += 1;
    }
    // The gateway's sections of each note, and other files (specs/120).
    let held_runs: Vec<String> = cx.index.held(RUN).await?.into_iter().map(|h| h.0).collect();
    let held_other: Vec<String> = cx
        .index
        .held(OTHER)
        .await?
        .into_iter()
        .map(|h| h.0)
        .collect();
    let (mut runs, mut others) = (vec![], vec![]);
    for (path, t) in &all {
        if store::kind_of(path) == Some(FileKind::Note) {
            for s in store::sections(&t.text) {
                let r = store::run_reference(path, &s.raw);
                if !held_runs.contains(&r) {
                    changed += 1;
                    put_run(cx, path, &s).await?;
                }
                runs.push(r);
            }
        } else if store::is_other(path) && !t.text.trim().is_empty() && store::is_text(&t.text) {
            // Put again each time: the text of a file may have changed
            // under the same path.
            sync_other(cx, path, Some(&t.text)).await?;
            if !held_other.contains(path) {
                changed += 1;
            }
            others.push(path.clone());
        }
    }
    for r in held_runs.iter().filter(|r| !runs.contains(r)) {
        cx.index.remove(RUN, r).await?;
        changed += 1;
    }
    for r in held_other.iter().filter(|r| !others.contains(r)) {
        cx.index.remove(OTHER, r).await?;
        changed += 1;
    }
    Ok(changed)
}

/// `Place::changed`: files of memory's changed without it (edited
/// outside sesh, or finished by recovery). Search follows the files as
/// they stand, and each list is written again from its pages' headers.
pub fn changed<'a>(cx: &'a mut Cx<'_>, paths: Vec<String>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        reindex_all(cx).await?;
        let day = today(cx).0;
        for kind in [FileKind::Person, FileKind::Subject, FileKind::Place] {
            let Some(dir) = kind.dir() else { continue };
            let mine: Vec<String> = paths
                .iter()
                .filter(|p| p.starts_with(dir) && store::kind_of(p) == Some(kind))
                .cloned()
                .collect();
            let list = format!("{dir}{}", store::LIST);
            if mine.is_empty() && !paths.contains(&list) {
                continue;
            }
            let day = day.clone();
            cx.folder()?
                .change(Kind::Changed, &[dir], move |files| {
                    let texts: BTreeMap<String, String> = files
                        .iter()
                        .map(|(p, t)| (p.clone(), t.text.clone()))
                        .collect();
                    let old = files.get(&list).map(|t| t.text.as_str());
                    let text = store::list_text(kind, dir, &texts, old, &mine, &day);
                    Ok((
                        vec![match text.is_empty() {
                            true => Edit::remove(list),
                            false => Edit::put(list, text),
                        }],
                        (),
                    ))
                })
                .await?;
        }
        Ok(())
    })
}

// -- Hooks ---------------------------------------------------------------------

/// `text` up to `words` words, whole lines only.
fn up_to_words(text: &str, words: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for line in text.lines() {
        n += store::word_count(line);
        if n > words {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Before a turn (FR-015): the long-term file whole and the lists of
/// pages (the most recently changed first). Nothing is searched for the
/// person's message (specs/121 FR-001): the notes are the same from turn
/// to turn until a file changes, so the model's server keeps them, and
/// the agent recalls what it needs. Every line of memory here is a line
/// of a file the person can open (SC-001); the headings are the
/// gateway's own. The core cuts it to the hook's bound and puts it under
/// its untrusted header.
pub fn before_turn<'a>(
    cx: &'a mut Cx<'_>,
    _: sesh_gateway_core::declare::Turn,
) -> BoxFuture<'a, Result<Option<String>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let folder = cx.folder()?;
        let mut out = String::new();
        if let Some(long) = folder.read(store::LONG).await? {
            let text = up_to_words(&long.text, l.long_words);
            if !text.trim().is_empty() {
                out.push_str("Long-term (MEMORY.md):\n");
                out.push_str(&text);
            }
        }
        let mut room = l.lists_chars;
        for (dir, head) in [
            (store::PEOPLE, "People"),
            (store::SUBJECTS, "Subjects"),
            (store::PLACES, "Places"),
        ] {
            let list = format!("{dir}{}", store::LIST);
            let Some(list) = folder.read(&list).await? else {
                continue;
            };
            let mut part = String::new();
            for line in list.text.lines() {
                let n = line.chars().count() + 1;
                if n > room {
                    break;
                }
                room -= n;
                part.push_str(line);
                part.push('\n');
            }
            if !part.is_empty() {
                out.push_str(&format!("{head} ({}):\n", store::short(dir)));
                out.push_str(&part);
            }
        }
        let out = out.trim_end().to_string();
        Ok((!out.is_empty()).then_some(out))
    })
}

/// After a turn in which memory changed: the note, with the counts
/// (entries saved, entries forgotten) and nothing of an entry.
pub fn after_turn<'a>(
    _: &'a mut Cx<'_>,
    t: sesh_gateway_core::declare::TurnEnded,
) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
    Box::pin(async move {
        let count = |action: &str| {
            t.mine
                .iter()
                .filter(|(a, o)| a == action && o == "done")
                .count() as i64
        };
        let (saved, forgotten) = (count("remember"), count("forget"));
        if (saved, forgotten) == (0, 0) {
            return Ok(vec![]);
        }
        Ok(vec![Effect::Note(CardRef::about(
            super::NOTE,
            cards::counts_about((saved, forgotten)),
        ))])
    })
}

// -- The day's ledger (specs/119 FR-041 to FR-043) ---------------------------------

/// A section's name at most this many characters.
const LEDGER_NAME_MAX: usize = 80;
/// A section's name when its source gives none.
const UNNAMED: &str = "a change you approved";

/// The ledger hook: a section added to the end of the day's note, in the
/// gateway's words, from what the core's record says. The name and the
/// run's summary are outside text, kept on one line each.
pub fn run_ended<'a>(
    cx: &'a mut Cx<'_>,
    e: sesh_gateway_core::declare::RunEnded,
) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let at = cx.at(e.at);
        let date = at.day().to_string();
        let path = store::note_path(&date);
        let folder = cx.folder()?;
        let day = date.clone();
        let reads = path.clone();
        let (_, (old, new)) = folder
            .change(Kind::Logged, &[reads.as_str()], move |files| {
                let was = files.get(&path).map(|t| t.text.clone());
                let (clock, zone) = note_time(was.as_deref(), &at);
                let section = ledger_section(&clock, &e);
                let new = match was.as_deref().unwrap_or("").trim_end() {
                    "" => store::with_note_zone(&section, &zone),
                    kept => format!("{kept}\n\n{section}"),
                };
                Ok((edits(files, &path, Some(&new), &day), (was, new)))
            })
            .await?;
        // The section is found as a run (specs/120 FR-009).
        sync_runs(cx, &reads, old.as_deref(), Some(&new)).await?;
        Ok(())
    })
}

/// The section's text, ending with a new line.
fn ledger_section(time: &str, e: &sesh_gateway_core::declare::RunEnded) -> String {
    let one_line = |s: &str, max: usize| -> String {
        let s = store::clean(s);
        s.chars().take(max).collect::<String>().trim().to_string()
    };
    let name = e
        .name
        .as_deref()
        .map(|n| one_line(n, LEDGER_NAME_MAX))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| UNNAMED.to_string());
    let mut out = format!("## {time} {}: {name}\n", e.called.text());
    let changed = e.changes.iter().any(|c| c.outcome == "made");
    let mut said: Vec<&str> = vec![];
    let ended = match e.end {
        "waiting for your answer" => Some("It waits for your answer"),
        "cut short" => Some("It was cut short"),
        "gave way" => Some("It gave way to a chat"),
        "failed" => Some("It failed"),
        "cancelled" => Some("It was cancelled"),
        "unknown" => Some("Whether it was done is unknown"),
        "not done" => Some("It was not done"),
        _ => None,
    };
    said.extend(ended);
    said.push(match (changed, ended.is_some()) {
        (true, false) => "Something changed",
        (true, true) => "something changed",
        (false, false) => "Nothing changed",
        (false, true) => "nothing changed",
    });
    said.push(if e.told {
        "you were told"
    } else {
        "you were not told"
    });
    out.push_str(&format!("- {}. (sesh)\n", said.join("; ")));
    for c in &e.changes {
        let done = c.done.text();
        let mut chars = done.chars();
        let done = match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
            None => continue,
        };
        out.push_str(&format!("- {done}: {}. (sesh)\n", c.outcome));
    }
    if let Some(s) = e.summary.as_deref() {
        let first = s
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        let s = one_line(first, 200);
        if !s.is_empty() {
            out.push_str(&format!("- Run summary: \"{s}\" (sesh)\n"));
        }
    }
    out
}
