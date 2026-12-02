//! `sesh files list|remove <owner>` (specs/028 FR-015). The gateway
//! keeps the entries and reaches Open WebUI as the owner: these commands
//! ask its admin API. Nothing here prints a file's name, description or
//! text: a reference, a kind, a size and where the file came from.

use crate::credential::{admin_get, admin_post};
use crate::host::http::Http;
use anyhow::{Result, bail};
use serde_json::json;
use std::path::Path;

fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1000 => format!("{b} B"),
        b if b < 1_000_000 => format!("{:.0} kB", b as f64 / 1e3),
        b => format!("{:.1} MB", b as f64 / 1e6),
    }
}

/// One owner's files, oldest first.
pub fn list(dir: &Path, http: &dyn Http, owner: &str) -> Result<Vec<String>> {
    let r = admin_get(dir, http, &format!("/files?owner={owner}"))?;
    match r.status {
        200 => {}
        404 => bail!("no user named {owner}; see `sesh user list`"),
        503 => bail!(
            "{owner}'s files can't be reached: check that Open WebUI is up and `sesh doctor`'s `webui-chat-keys`"
        ),
        s => bail!("the gateway answered {s}"),
    }
    let files = r.body["files"].as_array().cloned().unwrap_or_default();
    if files.is_empty() {
        return Ok(vec![format!("{owner} has no files")]);
    }
    Ok(files
        .iter()
        .map(|f| {
            format!(
                "{}  {}  {}  {}  {}  {}",
                f["ref"].as_str().unwrap_or("?"),
                f["added"].as_str().unwrap_or("?"),
                f["from"].as_str().unwrap_or("?"),
                match f["state"].as_str().unwrap_or("?") {
                    "read" => "read",
                    "waiting" => "not read yet",
                    _ => "can't be read",
                },
                f["kind"].as_str().unwrap_or("?"),
                size(f["size"].as_u64().unwrap_or(0)),
            )
        })
        .collect())
}

/// Removes one file by reference, or all of an owner's (`r` is `None`):
/// from their files in Open WebUI and from the gateway.
pub fn remove(dir: &Path, http: &dyn Http, owner: &str, r: Option<&str>) -> Result<String> {
    let body = match r {
        Some(r) => json!({"owner": owner, "ref": r}),
        None => json!({"owner": owner, "all": true}),
    };
    let reply = admin_post(dir, http, "/files/remove", &body)?;
    match reply.status {
        200 => {}
        404 => bail!("no user named {owner}; see `sesh user list`"),
        503 => bail!(
            "{owner}'s files can't be reached, so nothing more was removed: check that Open WebUI is up and `sesh doctor`'s `webui-chat-keys`"
        ),
        s => bail!("the gateway answered {s}"),
    }
    let n = reply.body["removed"].as_u64().unwrap_or(0);
    match (r, n) {
        (Some(r), 0) => bail!("{owner} has no file {r}; see `sesh files list {owner}`"),
        (Some(r), _) => Ok(format!("removed {r} from {owner}'s files")),
        (None, n) => Ok(format!("removed {n} files of {owner}'s")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use crate::secrets::Secrets;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.save(&d).unwrap();
        d
    }

    #[test]
    fn list_shows_one_owners_files_without_their_names() {
        let d = dir("list");
        let http = FakeHttp::new(|_, url, _| {
            assert!(url.ends_with("/admin/files?owner=ana"), "{url}");
            (
                200,
                json!({"files": [
                    {"ref": "f_01", "kind": "application/pdf", "size": 48211, "from": "sent", "state": "read", "added": "2026-11-30"},
                    {"ref": "f_02", "kind": "image/jpeg", "size": 2104332, "from": "sent", "state": "waiting", "added": "2026-12-01"},
                    {"ref": "f_03", "kind": "text/csv", "size": 35, "from": "made", "state": "unread", "added": "2026-12-01",
                     "name": "never printed"}]}),
            )
        });
        assert_eq!(
            list(&d, &http, "ana").unwrap(),
            vec![
                "f_01  2026-11-30  sent  read  application/pdf  48 kB",
                "f_02  2026-12-01  sent  not read yet  image/jpeg  2.1 MB",
                "f_03  2026-12-01  made  can't be read  text/csv  35 B",
            ]
        );
        let empty = FakeHttp::new(|_, _, _| (200, json!({"files": []})));
        assert_eq!(list(&d, &empty, "ana").unwrap(), vec!["ana has no files"]);
        for (status, why) in [(404, "no user named zed"), (503, "can't be reached")] {
            let http = FakeHttp::new(move |_, _, _| (status, json!({})));
            let e = list(&d, &http, "zed").unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        }
    }

    #[test]
    fn remove_takes_one_reference_or_all() {
        let d = dir("remove");
        let one = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/files/remove"), "{url}");
            assert_eq!(body.unwrap(), &json!({"owner": "ana", "ref": "f_01"}));
            (200, json!({"removed": 1}))
        });
        assert_eq!(
            remove(&d, &one, "ana", Some("f_01")).unwrap(),
            "removed f_01 from ana's files"
        );
        let all = FakeHttp::new(|_, _, body| {
            assert_eq!(body.unwrap(), &json!({"owner": "ana", "all": true}));
            (200, json!({"removed": 7}))
        });
        assert_eq!(
            remove(&d, &all, "ana", None).unwrap(),
            "removed 7 files of ana's"
        );
        let none = FakeHttp::new(|_, _, _| (200, json!({"removed": 0})));
        let e = remove(&d, &none, "ana", Some("f_09"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("ana has no file f_09"), "{e}");
        let down = FakeHttp::new(|_, _, _| (503, json!({})));
        let e = remove(&d, &down, "ana", None).unwrap_err().to_string();
        assert!(e.contains("nothing more was removed"), "{e}");
    }
}
