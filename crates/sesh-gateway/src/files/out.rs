//! Files an agent makes or passes on (specs/028 slice 2, ADR 0036). The
//! agent supplies text, or holds a reference; the gateway puts the file
//! among the person's files in Open WebUI, as that person, and keeps the
//! hand-over. Only the gateway attaches a file to a reply: a hand-over
//! recorded here is the only thing that becomes a card.

use super::{Entry, Origin, Reading, State, store};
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

    fn hand(&self, agent: &str, item: Value) {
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
}

/// A file name an agent may give: one line, no path, a plain kind's
/// extension; and that kind.
pub fn plain_name(name: &str) -> Result<(String, &'static str), String> {
    let n = super::read::line(name, 120);
    let n = n
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches('.')
        .trim()
        .to_string();
    if n.is_empty() {
        return Err("a file needs a name".into());
    }
    let lower = n.to_lowercase();
    match PLAIN
        .iter()
        .find(|(ext, _)| lower.ends_with(ext) && lower.len() > ext.len())
    {
        Some((_, kind)) => Ok((n, kind)),
        None => Err("a plain file's name ends in .txt, .md or .csv".into()),
    }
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
    let f = store::upload(gw, owner, &name, kind, text.as_bytes().to_vec()).await?;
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
            let Some(a) = gw.refs.resolve(r#ref, agent).filter(|a| a.owner == owner) else {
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
            let f = store::upload(gw, owner, &name, &a.mime, bytes).await?;
            enter(gw, owner, &f, Origin::Passed, None).await?
        }
    };
    let item = file_item(&RemoteFile {
        id: e.webui_id.clone(),
        name: super::block::name(&e.name),
        content_type: e.kind.clone(),
        size: e.size,
    });
    gw.files.turns.hand(agent, item);
    Ok(e)
}
