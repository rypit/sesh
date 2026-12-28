//! A schedule's files in search (specs/120 FR-005 to FR-007, FR-010,
//! FR-012, FR-013): its brief, its state and each line of its log, each
//! under a kind of its own in the group `schedule`, and any other file
//! under `schedules/`, all kept in step with the files as they stand.
//!
//! The one module that says what of a schedule is searched. Every write
//! of a schedule's files ends with [`sync`] for its directory; a hand
//! edit reaches [`sync_all`] through the place's `changed`. What is
//! indexed was written by agents, runs and people: it is returned as
//! data, never read as an instruction (constitution VI).

use super::file::{self, Def};
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::Kind;
use sesh_gateway_core::folders::Files;
use sesh_gateway_core::folders::paths;
use sesh_gateway_core::index::Put;
use std::collections::BTreeMap;

/// A schedule's name and brief (or the skill it begins).
pub const BRIEF: Kind = Kind {
    id: "schedule-brief",
    ttl: None,
    read: None,
    group: Some("schedule"),
    about: Some(about),
};
/// What its runs keep.
pub const STATE: Kind = Kind {
    id: "schedule-state",
    ttl: None,
    read: None,
    group: Some("schedule"),
    about: Some(about),
};
/// One line of its log: sesh's record of one run.
pub const LOG: Kind = Kind {
    id: "schedule-log",
    ttl: None,
    read: None,
    group: Some("schedule"),
    about: Some(about),
};
/// Another file under `schedules/`.
pub const OTHER: Kind = Kind {
    id: "schedule-other",
    ttl: None,
    read: None,
    group: Some("other"),
    about: Some(about_other),
};

const SCHEDULE: &str = "schedule.md";
const STATE_FILE: &str = "state.md";
const LOG_FILE: &str = "log.md";

/// Where a hit is: the schedule's name, and whether it has ended.
fn about(_: &str, title: &str, fields: &Value) -> Value {
    json!({"schedule": title, "ended": fields["ended"].as_bool().unwrap_or(false)})
}

/// Where another file is: its path.
fn about_other(r: &str, _: &str, _: &Value) -> Value {
    json!({"file": r})
}

/// One item as it should stand.
struct Want {
    kind: &'static str,
    title: String,
    body: String,
    ended: bool,
}

/// A schedule's directory a path is in (`schedules/ferry/`,
/// `schedules/ended/ferry-2026-12-25/`), if it is in one.
fn dir_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix(file::TOP)?;
    let rest_after_ended = rest.strip_prefix(file::ENDED);
    let (head, inner) = match rest_after_ended {
        Some(r) => (format!("{}{}", file::TOP, file::ENDED), r),
        None => (file::TOP.to_string(), rest),
    };
    let (name, _) = inner.split_once('/')?;
    Some(format!("{head}{name}/"))
}

/// Text that reads as text.
fn is_text(t: &str) -> bool {
    !t.trim().is_empty() && !t.contains('\0') && !t.contains('\u{FFFD}')
}

/// The items `files` (the files under `prefix`, by path) stand for.
fn wanted(files: &Files) -> BTreeMap<String, Want> {
    let mut out = BTreeMap::new();
    // Each directory's name first: the state and log are titled by it.
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (path, t) in files {
        let Some(dir) = dir_of(path) else { continue };
        if path == &format!("{dir}{SCHEDULE}") {
            let name = match Def::read(&t.text) {
                Ok(d) => d.name,
                Err(_) => dir
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            };
            names.insert(dir, name);
        }
    }
    for (path, t) in files {
        if !is_text(&t.text) {
            continue;
        }
        let dir = dir_of(path);
        let ended = path.starts_with(&format!("{}{}", file::TOP, file::ENDED));
        let name = dir
            .as_ref()
            .and_then(|d| names.get(d).cloned())
            .unwrap_or_else(|| {
                dir.as_deref()
                    .unwrap_or_default()
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            });
        let in_dir = |f: &str| dir.as_ref().is_some_and(|d| path == &format!("{d}{f}"));
        if in_dir(SCHEDULE) {
            let body = match Def::read(&t.text) {
                Ok(d) => d.handed(),
                Err(_) => t.text.clone(),
            };
            out.insert(
                dir.clone().unwrap_or_default(),
                Want {
                    kind: BRIEF.id,
                    title: name,
                    body,
                    ended,
                },
            );
        } else if in_dir(STATE_FILE) {
            out.insert(
                path.clone(),
                Want {
                    kind: STATE.id,
                    title: name,
                    body: t.text.trim().to_string(),
                    ended,
                },
            );
        } else if in_dir(LOG_FILE) {
            for line in super::source::log_body(&t.text)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
            {
                out.insert(
                    format!("{path}:{}", &paths::digest(line)[..12]),
                    Want {
                        kind: LOG.id,
                        title: name.clone(),
                        body: line.to_string(),
                        ended,
                    },
                );
            }
        } else {
            let file_name = path.rsplit('/').next().unwrap_or(path).to_string();
            out.insert(
                path.clone(),
                Want {
                    kind: OTHER.id,
                    title: file_name,
                    body: t.text.clone(),
                    ended,
                },
            );
        }
    }
    out
}

/// Brings search in step with every file under `prefix` (a schedule's
/// directory, or `schedules/` whole): items no file stands behind are
/// removed; a log line already held is left as it is, since its
/// reference is its words; every other item is put again.
async fn in_step(cx: &Cx<'_>, prefix: &str) -> Result<(), Refusal> {
    let files = cx.folder()?.read_all(prefix).await?;
    let want = wanted(&files);
    for kind in [&BRIEF, &STATE, &LOG, &OTHER] {
        let held = cx.index.held_under(kind.id, prefix).await?;
        for r in &held {
            if want.get(r).is_none_or(|w| w.kind != kind.id) {
                cx.index.remove(kind.id, r).await?;
            }
        }
        for (r, w) in want.iter().filter(|(_, w)| w.kind == kind.id) {
            if kind.id == LOG.id && held.contains(r) {
                continue;
            }
            cx.index
                .put(Put {
                    kind: kind.id,
                    r#ref: r,
                    title: &w.title,
                    fields: json!({ "ended": w.ended }),
                    body: &w.body,
                    ttl: None,
                })
                .await?;
        }
    }
    Ok(())
}

/// Search in step with one schedule's directory, after a write of it.
pub async fn sync(cx: &Cx<'_>, dir: &str) -> Result<(), Refusal> {
    in_step(cx, dir).await
}

/// Search in step with every file under `schedules/`: after a hand edit,
/// and for a rebuild.
pub async fn sync_all(cx: &Cx<'_>) -> Result<(), Refusal> {
    in_step(cx, file::TOP).await
}

/// `Place::changed`: files under `schedules/` changed without the
/// feature (a hand edit, recovery, a rebuild): search follows them.
pub fn changed<'a>(
    cx: &'a mut Cx<'_>,
    _: Vec<String>,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { sync_all(cx).await })
}

#[cfg(test)]
mod unit {
    use super::dir_of;

    #[test]
    fn a_path_is_in_its_schedules_directory() {
        assert_eq!(
            dir_of("schedules/ferry/log.md").as_deref(),
            Some("schedules/ferry/")
        );
        assert_eq!(
            dir_of("schedules/ended/ferry-2026-12-25/state.md").as_deref(),
            Some("schedules/ended/ferry-2026-12-25/")
        );
        assert_eq!(dir_of("schedules/notes.md"), None);
        assert_eq!(dir_of("memory/MEMORY.md"), None);
    }
}
