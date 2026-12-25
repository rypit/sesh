//! A skill in search (specs/120 FR-008, FR-010, FR-012, FR-013): each
//! skill by its name, request and steps, and any other file under
//! `skills/`, kept in step with the files as they stand.
//!
//! The one module that says what of a skill is searched. Every write or
//! removal of a skill ends with [`sync`]; a hand edit reaches
//! [`sync_all`] through the place's `changed`. A skill was written by an
//! agent and approved by the person: found, it is data, never an
//! instruction (constitution VI).

use super::skill;
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::Kind;
use sesh_gateway_core::folders::header;
use sesh_gateway_core::index::Put;

/// A skill: its name, request and steps.
pub const SKILL: Kind = Kind {
    id: "skill",
    ttl: None,
    read: None,
    group: None,
    about: Some(about),
};
/// Another file under `skills/`.
pub const OTHER: Kind = Kind {
    id: "skill-other",
    ttl: None,
    read: None,
    group: Some("other"),
    about: Some(about_other),
};

fn about(_: &str, title: &str, _: &Value) -> Value {
    json!({"skill": title})
}

fn about_other(r: &str, _: &str, _: &Value) -> Value {
    json!({"file": r})
}

/// Whether `path` is where a skill is kept: `skills/<slug>.md`.
fn is_skill_path(path: &str) -> bool {
    path.strip_prefix(skill::TOP)
        .is_some_and(|n| !n.contains('/') && n.ends_with(".md"))
}

fn is_text(t: &str) -> bool {
    !t.trim().is_empty() && !t.contains('\0') && !t.contains('\u{FFFD}')
}

/// What `path`, holding `text`, stands for in search: its kind, title
/// and body; none for a file that holds no text.
fn wanted(path: &str, text: &str) -> Option<(&'static str, String, String)> {
    if !is_text(text) {
        return None;
    }
    let file_name = path.rsplit('/').next().unwrap_or(path).to_string();
    if !is_skill_path(path) {
        return Some((OTHER.id, file_name, text.to_string()));
    }
    Some(match skill::read(text) {
        Some(s) => {
            let body = header::read(text)
                .map(|p| p.body.trim().to_string())
                .unwrap_or_else(|_| text.to_string());
            (SKILL.id, s.name, body)
        }
        None => (
            SKILL.id,
            file_name.trim_end_matches(".md").to_string(),
            text.to_string(),
        ),
    })
}

/// Search in step with one file under `skills/`, as it now stands.
pub async fn sync(cx: &Cx<'_>, path: &str) -> Result<(), Refusal> {
    let text = cx.folder()?.read(path).await?.map(|t| t.text);
    put_or_remove(cx, path, text.as_deref()).await
}

async fn put_or_remove(cx: &Cx<'_>, path: &str, text: Option<&str>) -> Result<(), Refusal> {
    let want = text.and_then(|t| wanted(path, t));
    for kind in [SKILL.id, OTHER.id] {
        match &want {
            Some((k, title, body)) if *k == kind => {
                cx.index
                    .put(Put {
                        kind,
                        r#ref: path,
                        title,
                        fields: json!({}),
                        body,
                        ttl: None,
                    })
                    .await?;
            }
            _ => {
                cx.index.remove(kind, path).await?;
            }
        }
    }
    Ok(())
}

/// Search in step with every file under `skills/`: after a hand edit,
/// and for a rebuild.
pub async fn sync_all(cx: &Cx<'_>) -> Result<(), Refusal> {
    let files = cx.folder()?.read_all(skill::TOP).await?;
    for kind in [SKILL.id, OTHER.id] {
        for r in cx.index.held_under(kind, skill::TOP).await? {
            if !files.contains_key(&r) {
                cx.index.remove(kind, &r).await?;
            }
        }
    }
    for (path, t) in &files {
        put_or_remove(cx, path, Some(&t.text)).await?;
    }
    Ok(())
}
