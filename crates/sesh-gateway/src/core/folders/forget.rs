//! A forget for good (specs/108 research R3, ADR 0104 d5): the text goes
//! from every version of the file from the first that held it, and the
//! objects that held it are deleted. Other files keep their versions.

use super::super::cx::Refusal;
use super::super::declare::Words;
use super::{Folder, STALE, git, git_refusal, intents, on_repo, paths};

/// What a forget did: the file's new version and how many versions it
/// wrote again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forgot {
    pub version: String,
    pub versions: usize,
}

const NOT_THERE: Words = Words::new("The file doesn't say that; nothing was forgotten.");

/// `text` taken out of `t`: a whole line with its line end first, then
/// anywhere else it stands.
pub fn without(t: &[u8], text: &str) -> Vec<u8> {
    let s = String::from_utf8_lossy(t);
    s.replace(&format!("{text}\n"), "")
        .replace(text, "")
        .into_bytes()
}

pub(super) async fn forget(
    fo: &Folder<'_>,
    top: &str,
    rel: &str,
    version: &str,
    text: &str,
) -> Result<Forgot, Refusal> {
    let path = fo.path(top, rel)?;
    if text.trim().is_empty() {
        return Err(Refusal::Invalid(NOT_THERE));
    }
    let volume = fo.volume()?;
    let lock = fo.k.seams.folders.lock(fo.owner.as_str());
    let _held = lock.lock().await;
    let p = path.clone();
    let (tip, now_at) = on_repo(volume.clone(), move |r| Ok((r.tip()?, r.read(&p)?)))
        .await
        .map_err(git_refusal)?;
    let Some((current, v)) = now_at else {
        return Err(Refusal::NotFound);
    };
    if v != version {
        return Err(Refusal::Conflict(STALE));
    }
    let needle = text.to_string();
    if !String::from_utf8_lossy(&current).contains(&needle) {
        return Err(Refusal::Invalid(NOT_THERE));
    }
    let after = without(&current, &needle);
    let planned = vec![intents::Planned {
        feature: fo.f.id.to_string(),
        top: top.to_string(),
        digest: paths::digest(&path),
        from: Some(version.to_string()),
        to: Some(git::blob_id(&after)),
        action: "forget".into(),
    }];
    let now = fo.now;
    let ids =
        fo.k.in_tx(fo.owner, |rows| {
            Box::pin(async move { intents::start(&rows, &planned, now).await })
        })
        .await
        .map_err(Refusal::Data)?;
    let tip = tip.ok_or(Refusal::NotFound)?;
    let p = path.clone();
    let n = needle.clone();
    let done = on_repo(volume, move |r| {
        let holds = |t: &[u8]| String::from_utf8_lossy(t).contains(&n);
        let edit = |t: &[u8]| without(t, &n);
        let (rewritten, gone) = r.rewrite(&tip, &p, &holds, &edit)?;
        r.prune(&gone)?;
        Ok(rewritten)
    })
    .await;
    let rewritten = match done {
        Ok(r) => r,
        Err(e) => {
            let ids2 = ids.clone();
            let _ =
                fo.k.in_tx(fo.owner, |rows| {
                    Box::pin(async move { intents::fail(&rows, &ids2, now).await })
                })
                .await;
            return Err(git_refusal(e));
        }
    };
    intents::settle(&fo.rows, &ids, fo.now).await?;
    // The versions' records follow their rewritten blobs.
    let digest = paths::digest(&path);
    for (old, new) in &rewritten.blobs {
        fo.rows
            .execute(
                "UPDATE folder_versions SET version = $3 WHERE path_digest = $1 AND version = $2",
                &[&digest, old, new],
            )
            .await?;
    }
    let new_version = git::blob_id(&after);
    fo.noted(&path, &new_version).await?;
    fo.indexed(top, rel, &String::from_utf8_lossy(&after))
        .await?;
    Ok(Forgot {
        version: new_version,
        versions: rewritten.blobs.len(),
    })
}
