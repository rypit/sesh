//! A change to a person's folder, written down before the disk (specs/108
//! research R4, ADR 0104 d4): like the operation record (ADR 0101), but
//! for sesh's own disk. A started record is committed on its own before
//! the objects are written; the action's transaction settles it. A record
//! holds the path's digest and the versions, never a path or text.

use super::super::data::{self, Error, Rows};
use super::super::kernel::Kernel;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// One file's change, before it is made.
#[derive(Debug, Clone)]
pub struct Planned {
    pub feature: String,
    pub top: String,
    pub digest: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub action: String,
}

/// Starts a record for each planned change; their ids.
pub async fn start(rows: &Rows<'_>, planned: &[Planned], now: i64) -> Result<Vec<i64>, Error> {
    let owner = rows.owner().unwrap_or_default().to_string();
    let mut ids = vec![];
    for p in planned {
        let r = rows
            .query_one(
                "INSERT INTO folder_changes (owner, feature, top, path_digest, from_version, \
                 to_version, action, state, at) VALUES ($1, $2, $3, $4, $5, $6, $7, 'started', $8) \
                 RETURNING id",
                &[
                    &owner, &p.feature, &p.top, &p.digest, &p.from, &p.to, &p.action, &now,
                ],
            )
            .await?;
        ids.push(data::col(&r, "id")?);
    }
    Ok(ids)
}

/// Settles records `ids` done.
pub async fn settle(rows: &Rows<'_>, ids: &[i64], now: i64) -> Result<(), Error> {
    rows.execute(
        "UPDATE folder_changes SET state = 'done', ended_at = $2 WHERE id = ANY($1) AND state = 'started'",
        &[&ids, &now],
    )
    .await?;
    Ok(())
}

/// Settles records `ids` failed: nothing was written.
pub async fn fail(rows: &Rows<'_>, ids: &[i64], now: i64) -> Result<(), Error> {
    rows.execute(
        "UPDATE folder_changes SET state = 'failed', ended_at = $2 WHERE id = ANY($1) AND state = 'started'",
        &[&ids, &now],
    )
    .await?;
    Ok(())
}

/// One owner's started records, after a restart: each whose file the
/// folder holds at its new version is finished (settled, its version
/// noted as the core's, indexed); any other is failed. `files` is the
/// folder's tip (`None`: the folder can't be read, so all fail). How
/// many finished and failed.
pub async fn recover_owner(
    k: &Kernel,
    rows: Rows<'_>,
    files: Option<&BTreeMap<String, String>>,
    now: i64,
) -> Result<(u64, u64), Error> {
    let started = rows
        .query(
            "SELECT id, feature, top, path_digest, to_version FROM folder_changes \
             WHERE state = 'started' ORDER BY id",
            &[],
        )
        .await?;
    let by_digest: BTreeMap<String, (&String, &String)> = files
        .map(|f| {
            f.iter()
                .map(|(p, v)| (super::paths::digest(p), (p, v)))
                .collect()
        })
        .unwrap_or_default();
    let owner = rows.owner().unwrap_or_default().to_string();
    let (mut finished, mut failed) = (0, 0);
    for r in &started {
        let id: i64 = data::col(r, "id")?;
        let feature: String = data::col(r, "feature")?;
        let top: String = data::col(r, "top")?;
        let digest: String = data::col(r, "path_digest")?;
        let to: Option<String> = data::col(r, "to_version")?;
        let held = by_digest.get(&digest);
        let made = match (held, &to) {
            (Some((_, v)), Some(t)) => *v == t,
            (None, None) => true,
            _ => false,
        };
        if !made {
            fail(&rows, &[id], now).await?;
            failed += 1;
            continue;
        }
        settle(&rows, &[id], now).await?;
        // A removal that was made: its file leaves the index too. The
        // record holds no path, so the item is found by its digest.
        if let (None, Some(f)) = (held, k.registry.iter().find(|f| f.id == feature))
            && let Some(kind) = f.folders.iter().find(|d| d.top == top).and_then(|d| d.kind)
        {
            let items = rows
                .query("SELECT ref FROM index_items WHERE kind = $1", &[&kind])
                .await?;
            for r in &items {
                let rel: String = data::col(r, "ref")?;
                if super::paths::digest(&super::paths::path_of(&top, &rel)) == digest {
                    let _ = super::super::index::Index::new(
                        k,
                        f,
                        rows,
                        now,
                        Arc::new(AtomicBool::new(false)),
                        None,
                    )
                    .remove(kind, &rel)
                    .await;
                }
            }
        }
        if let (Some((path, v)), Some(f)) = (held, k.registry.iter().find(|f| f.id == feature)) {
            rows.execute(
                "INSERT INTO folder_versions (owner, path_digest, version, place, at) \
                 VALUES ($1, $2, $3, 'core', $4)",
                &[&owner, &digest, v, &now],
            )
            .await?;
            if let Some(rel) = super::paths::reference_of(&top, path) {
                let text = match k.seams.folders.volume(&owner) {
                    Ok(vol) => {
                        let v = (*v).clone();
                        super::on_repo(vol, move |r| r.blob(&v))
                            .await
                            .ok()
                            .flatten()
                    }
                    Err(_) => None,
                };
                if let Some(t) = text {
                    let _ = super::put_index(
                        k,
                        f,
                        rows,
                        now,
                        Arc::new(AtomicBool::new(false)),
                        &top,
                        &rel,
                        &String::from_utf8_lossy(&t),
                    )
                    .await;
                }
            }
        }
        finished += 1;
    }
    Ok((finished, failed))
}
