//! Files an agent makes or passes on (specs/028 slice 2, ADR 0036). The
//! agent supplies text, or holds a reference; the gateway puts the file
//! among the person's files in Open WebUI, as that person, and keeps the
//! hand-over. Only the gateway attaches a file to a reply: a hand-over
//! recorded here is the only thing that becomes a card.

use super::{Entry, Origin, Reading, State, make, store};
use crate::Gateway;
use crate::webui_chats::{RemoteFile, file_item};
use serde_json::Value;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;

/// The kinds of plain file an agent may write, by extension.
const PLAIN: [(&str, &str); 3] = [
    (".txt", "text/plain"),
    (".md", "text/markdown"),
    (".csv", "text/csv"),
];

/// What an agent wrote and handed over in its current turn or run, by
/// agent: counts for the per-turn limit, and Open WebUI's file items for
/// the reply. Emptied when the turn's reply ends, and when one begins.
#[derive(Default)]
pub struct Turns {
    by_agent: Mutex<HashMap<String, (u32, Vec<Value>)>>,
}

impl Turns {
    /// Counts one write or hand-over against the turn's limit.
    fn count(&self, agent: &str, max: u32) -> Result<(), String> {
        let mut m = self.by_agent.locked();
        let e = m.entry(agent.to_string()).or_default();
        if e.0 >= max {
            return Err(format!("at most {max} files in one turn"));
        }
        e.0 += 1;
        Ok(())
    }

    pub(crate) fn hand(&self, agent: &str, item: Value) {
        let mut m = self.by_agent.locked();
        let e = m.entry(agent.to_string()).or_default();
        // The same file handed over twice is one card.
        if !e.1.iter().any(|i| i["id"] == item["id"]) {
            e.1.push(item);
        }
    }

    /// The turn's hand-overs, as Open WebUI's file items; the turn is over.
    pub fn take(&self, agent: &str) -> Vec<Value> {
        self.by_agent
            .locked()
            .remove(agent)
            .map(|e| e.1)
            .unwrap_or_default()
    }

    /// A turn begins: nothing of an earlier one carries over.
    pub fn begin(&self, agent: &str) {
        self.by_agent.locked().remove(agent);
    }

    /// A scheduled run or a piece of a task ended: its count starts
    /// again. Its hand-overs are in its steps, not here.
    pub fn end_run(&self, agent: &str) {
        if let Some(e) = self.by_agent.locked().get_mut(agent) {
            e.0 = 0;
        }
    }
}

/// Open WebUI's file item for an entry: what makes its card.
fn item(e: &Entry) -> Value {
    file_item(&RemoteFile {
        id: e.webui_id.clone(),
        name: super::block::name(&e.name),
        content_type: e.kind.clone(),
        size: e.size,
    })
}

/// What `files.give` answers: the reference first, so a step's summary
/// (the start of this, as JSON) always holds it whole.
pub fn given_reply(e: &Entry) -> Value {
    serde_json::json!({"file": e.r#ref, "given": true, "name": super::block::name(&e.name)})
}

/// The files a scheduled run or a long task handed over, from its
/// recorded steps (specs/028 FR-009), as Open WebUI's file items: only a
/// hand-over that went through, and only a file still its owner's.
pub async fn given(gw: &Gateway, owner: &str, of: crate::task::store::Of<'_>) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for s in gw.tasks.steps(of).await.unwrap_or_default() {
        if (s.connector.as_str(), s.method.as_str(), s.outcome.as_str()) != ("files", "give", "ok")
        {
            continue;
        }
        let Some(r) = s
            .summary
            .strip_prefix("{\"file\":\"")
            .and_then(|rest| rest.split('"').next())
        else {
            continue;
        };
        if let Ok(Some(e)) = super::one(gw, owner, r).await {
            let i = item(&e);
            if !out.iter().any(|o| o["id"] == i["id"]) {
                out.push(i);
            }
        }
    }
    out
}

/// A file name an agent may give: one line, no path, a plain kind's
/// extension; and that kind.
pub fn plain_name(name: &str) -> Result<(String, &'static str), String> {
    named(name, &PLAIN)
        .ok_or_else(|| "a plain file's name ends in .txt, .md or .csv".to_string())?
}

/// The kinds of document the gateway makes, by extension.
const MADE: [(&str, &str); 2] = [
    (".pdf", "application/pdf"),
    (
        ".xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
];

/// `name` as one line with no path, and its kind among `kinds` by its
/// extension: none for another extension, an error for no name at all.
fn named(
    name: &str,
    kinds: &[(&'static str, &'static str)],
) -> Option<Result<(String, &'static str), String>> {
    let n = super::read::line(name, 120);
    let n = n
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches('.')
        .trim()
        .to_string();
    if n.is_empty() {
        return Some(Err("a file needs a name".into()));
    }
    let lower = n.to_lowercase();
    kinds
        .iter()
        .find(|(ext, _)| lower.ends_with(ext) && lower.len() > ext.len())
        .map(|(_, kind)| Ok((n, *kind)))
}

/// The entry for a file the gateway just put among the owner's files,
/// read already when its text is known.
async fn enter(
    gw: &Gateway,
    owner: &str,
    f: &RemoteFile,
    origin: Origin,
    text: Option<&str>,
) -> Result<Entry, String> {
    let now = crate::approvals::now();
    let max = gw.settings.files.max_per_owner;
    let Some(e) = gw.files.ensure(owner, f, origin, now, max).await? else {
        return Err("this person has too many files; some must be deleted first".into());
    };
    if let Some(text) = text {
        let r = Reading {
            body: text.to_string(),
            ..Reading::default()
        };
        super::read::index(gw, &e, &r).await;
        gw.files.finish(&e.r#ref, State::Read, "", &r, now).await?;
    } else {
        gw.files.wake.notify_one();
    }
    Ok(gw.files.get(owner, &e.r#ref).await?.unwrap_or(e))
}

/// Writes a plain file from text the agent supplies, into the owner's
/// files (FR-007).
pub async fn write(
    gw: &Gateway,
    owner: &str,
    agent: &str,
    name: &str,
    text: &str,
) -> Result<Entry, String> {
    let s = &gw.settings.files;
    let (name, kind) = plain_name(name)?;
    if text.is_empty() {
        return Err("a file needs some text".into());
    }
    if text.len() > s.max_write_bytes {
        return Err(format!(
            "a written file is at most {} bytes",
            s.max_write_bytes
        ));
    }
    gw.files.turns.count(agent, s.per_turn)?;
    let f = store::upload(gw, owner, &name, kind, text.as_bytes().to_vec(), false).await?;
    enter(gw, owner, &f, Origin::Made, Some(text)).await
}

/// Hands a file the agent holds a reference to over to its owner
/// (FR-008): one of the owner's files, or a reference from another
/// source (a mail attachment, a stored document, a browser download),
/// which is first added to the owner's files.
pub async fn give(gw: &Gateway, owner: &str, agent: &str, r#ref: &str) -> Result<Entry, String> {
    let s = &gw.settings.files;
    gw.files.turns.count(agent, s.per_turn)?;
    let e = match super::one(gw, owner, r#ref).await? {
        Some(e) => e,
        None => {
            let Some(a) = crate::connectors::attachment(gw, agent, owner, r#ref).await else {
                return Err("no such file".into());
            };
            if a.size > gw.settings.upload_max_bytes {
                return Err("the file is larger than sesh passes on".into());
            }
            let bytes = crate::connectors::file_bytes(gw, &a).await?;
            if bytes.len() as u64 > gw.settings.upload_max_bytes {
                return Err("the file is larger than sesh passes on".into());
            }
            let name = super::read::line(&a.filename, 120);
            let name = if name.is_empty() {
                "file".to_string()
            } else {
                name
            };
            let f = store::upload(gw, owner, &name, &a.mime, bytes, true).await?;
            enter(gw, owner, &f, Origin::Passed, None).await?
        }
    };
    // In a chat turn the hand-over waits here for the reply's end; in a
    // run of the gateway's own it is read from the run's steps.
    if gw.runs.of(agent).is_none() {
        gw.files.turns.hand(agent, item(&e));
    }
    Ok(e)
}

/// The bytes of one of the owner's files, for passing it on elsewhere
/// (a document store, a web form): at most what sesh passes on.
pub async fn bytes_of(gw: &Gateway, owner: &str, webui_id: &str) -> Result<Vec<u8>, String> {
    let Some(e) = gw.files.known(owner, webui_id).await? else {
        return Err("no such file".into());
    };
    let limit = usize::try_from(gw.settings.upload_max_bytes).unwrap_or(usize::MAX);
    store::bytes(gw, &e, limit).await.map_err(|e| match e {
        crate::webui_chats::Error::Gone => "no such file".to_string(),
        other => other.to_string(),
    })
}

/// One cell or line of an agent's content as text: a string as it is, a
/// number or true/false as written, anything else nothing.
fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn rows_of(v: &Value) -> Vec<Vec<Value>> {
    v.as_array()
        .map(|rows| {
            rows.iter()
                .map(|r| r.as_array().cloned().unwrap_or_default())
                .collect()
        })
        .unwrap_or_default()
}

/// The PDF `args` describe, and its text for reading and search.
fn pdf_of(args: &Value) -> Result<(Vec<u8>, String), String> {
    use make::pdf::{Block, Doc};
    let title = args["title"].as_str().unwrap_or("").to_string();
    let mut blocks = vec![];
    let mut text = title.clone();
    for b in args["content"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let block = if let Some(h) = b["heading"].as_str() {
            Block::Heading(b["level"].as_u64().unwrap_or(1).clamp(1, 3) as u8, h.into())
        } else if let Some(t) = b["text"].as_str() {
            Block::Text(t.into())
        } else if let Some(l) = b["list"].as_array() {
            Block::List(l.iter().map(plain).collect())
        } else if b["table"].is_array() {
            Block::Table(
                rows_of(&b["table"])
                    .iter()
                    .map(|r| r.iter().map(plain).collect())
                    .collect(),
            )
        } else {
            return Err("each part of `content` is {heading}, {text}, {list} or {table}".into());
        };
        text.push_str("\n\n");
        match &block {
            Block::Heading(_, t) | Block::Text(t) => text.push_str(t),
            Block::List(items) => text.push_str(&items.join("\n")),
            Block::Table(rows) => text.push_str(
                &rows
                    .iter()
                    .map(|r| r.join("\t"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        }
        blocks.push(block);
    }
    if blocks.is_empty() {
        return Err("a PDF needs `content`: a list of {heading}, {text}, {list} or {table}".into());
    }
    Ok((make::pdf::write(&Doc { title, blocks })?, text))
}

/// The spreadsheet `args` describe, and its text.
fn xlsx_of(args: &Value) -> Result<(Vec<u8>, String), String> {
    use make::xlsx::{Cell, MAX_COLS, MAX_ROWS, MAX_SHEETS, Sheet};
    let given = args["sheets"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if given.is_empty() {
        return Err("a spreadsheet needs `sheets`: a list of {title, rows}".into());
    }
    if given.len() > MAX_SHEETS {
        return Err(format!("a spreadsheet has at most {MAX_SHEETS} sheets"));
    }
    let mut sheets = vec![];
    let mut text = String::new();
    for s in given {
        let rows = rows_of(&s["rows"]);
        if rows.len() > MAX_ROWS || rows.iter().any(|r| r.len() > MAX_COLS) {
            return Err(format!(
                "a sheet has at most {MAX_ROWS} rows and {MAX_COLS} columns"
            ));
        }
        let title = s["title"].as_str().unwrap_or("").to_string();
        text.push_str(&title);
        text.push('\n');
        for r in &rows {
            text.push_str(&r.iter().map(plain).collect::<Vec<_>>().join("\t"));
            text.push('\n');
        }
        text.push('\n');
        sheets.push(Sheet {
            title,
            rows: rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|c| match c {
                            Value::Number(n) => n.as_f64().map_or(Cell::Empty, Cell::Number),
                            Value::Bool(b) => Cell::Bool(*b),
                            // Text is text, whatever it starts with.
                            Value::String(s) if !s.is_empty() => Cell::Text(s.clone()),
                            _ => Cell::Empty,
                        })
                        .collect()
                })
                .collect(),
        });
    }
    Ok((make::xlsx::write(&sheets), text))
}

/// Makes a PDF or a spreadsheet from the agent's plain content and puts
/// it among the owner's files (FR-007). The gateway writes the
/// document; the agent never supplies its bytes.
pub async fn make(gw: &Gateway, owner: &str, agent: &str, args: &Value) -> Result<Entry, String> {
    let s = &gw.settings.files;
    let name = args["filename"].as_str().unwrap_or("");
    let (name, kind) = named(name, &MADE)
        .ok_or_else(|| "a made document's name ends in .pdf or .xlsx".to_string())??;
    // The content's size, as the agent sent it.
    if args.to_string().len() > s.max_write_bytes {
        return Err(format!(
            "a made document's content is at most {} bytes",
            s.max_write_bytes
        ));
    }
    gw.files.turns.count(agent, s.per_turn)?;
    let (bytes, text) = if kind == "application/pdf" {
        pdf_of(args)?
    } else {
        xlsx_of(args)?
    };
    let f = store::upload(gw, owner, &name, kind, bytes, false).await?;
    enter(gw, owner, &f, Origin::Made, Some(text.trim())).await
}
