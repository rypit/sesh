//! `sesh memory list|forget` (specs/011 contracts/memory-connector.md)
//! and `profile|link` (specs/024 contracts/pages-and-cli.md).
//! The gateway holds the memories: these commands ask its admin API, so
//! it checks the owner and audits the change itself.

use crate::credential::{admin_get, admin_post};
use crate::host::http::Http;
use anyhow::{Result, bail};
use serde_json::json;
use std::path::Path;

/// One owner's facts, newest first: `id  updated  agent  profile|-  fact`.
/// The agent is its id; `profile` marks a fact sent on every turn.
pub fn list(dir: &Path, http: &dyn Http, owner: &str, limit: u32) -> Result<Vec<String>> {
    let r = admin_get(dir, http, &format!("/memory?owner={owner}&limit={limit}"))?;
    match r.status {
        200 => {}
        404 => bail!("no user named {owner}; see `sesh user list`"),
        s => bail!("the gateway answered {s}"),
    }
    let facts = r.body["facts"].as_array().cloned().unwrap_or_default();
    if facts.is_empty() {
        return Ok(vec![format!("{owner} has no memories")]);
    }
    Ok(facts
        .iter()
        .map(|f| {
            format!(
                "{}  {}  {}  {}  {}",
                f["id"].as_str().unwrap_or("?"),
                f["updated"].as_str().unwrap_or("?"),
                f["agent"].as_str().unwrap_or("?"),
                if f["profile"] == true { "profile" } else { "-" },
                f["fact"].as_str().unwrap_or("")
            )
        })
        .collect())
}

/// Forgets one fact, or all of an owner's (`id` is `None`).
pub fn forget(dir: &Path, http: &dyn Http, owner: &str, id: Option<&str>) -> Result<String> {
    let body = match id {
        Some(id) => json!({"owner": owner, "id": id}),
        None => json!({"owner": owner, "all": true}),
    };
    let r = admin_post(dir, http, "/memory/forget", &body)?;
    match r.status {
        200 => {}
        404 => bail!("no user named {owner}; see `sesh user list`"),
        s => bail!("the gateway answered {s}"),
    }
    let n = r.body["forgotten"].as_u64().unwrap_or(0);
    match (id, n) {
        (Some(id), 0) => bail!("{owner} has no memory {id}; see `sesh memory list {owner}`"),
        (Some(id), _) => Ok(format!("forgot {id} for {owner}")),
        (None, n) => Ok(format!("forgot {n} memories for {owner}")),
    }
}

/// Puts one of an owner's facts in their profile, or takes it out.
pub fn profile(dir: &Path, http: &dyn Http, owner: &str, id: &str, on: bool) -> Result<String> {
    let r = admin_post(
        dir,
        http,
        "/memory/profile",
        &json!({"owner": owner, "id": id, "on": on}),
    )?;
    match r.status {
        200 => Ok(if on {
            format!("{id} is in {owner}'s profile: their agents are sent it on every turn")
        } else {
            format!("{id} is out of {owner}'s profile; it is still remembered")
        }),
        409 => bail!(
            "{}; take one out first (`sesh memory profile {owner} <id> --off`)",
            r.body["message"].as_str().unwrap_or("the profile is full")
        ),
        404 if r.body["message"] == "no such memory" => {
            bail!("{owner} has no memory {id}; see `sesh memory list {owner}`")
        }
        404 => bail!("no user named {owner}; see `sesh user list`"),
        s => bail!("the gateway answered {s}"),
    }
}

/// A way in to an owner's memories page, for a day: the address to hand
/// to that person. It opens only their page; it is printed here and kept
/// nowhere.
pub fn link(dir: &Path, http: &dyn Http, owner: &str) -> Result<Vec<String>> {
    let r = admin_post(dir, http, "/memory/link", &json!({"owner": owner}))?;
    match r.status {
        200 => {}
        404 => bail!("no user named {owner}; see `sesh user list`"),
        s => bail!("the gateway answered {s}"),
    }
    let Some(url) = r.body["url"].as_str() else {
        bail!("the gateway sent no link");
    };
    Ok(vec![
        format!(
            "{owner}'s memories page, for {} hours. Give it to {owner} only:",
            r.body["hours"].as_u64().unwrap_or(24)
        ),
        url.to_string(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use crate::secrets::Secrets;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-memory-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.save(&d).unwrap();
        d
    }

    #[test]
    fn list_shows_one_owners_facts() {
        let d = dir("list");
        let http = FakeHttp::new(|_, url, _| {
            assert!(url.ends_with("/admin/memory?owner=ana&limit=50"), "{url}");
            (
                200,
                json!({"facts": [
                    {"id": "f1", "updated": "2026-11-28", "agent": "ana-main", "profile": true, "fact": "likes tea"},
                    {"id": "f2", "updated": "2026-11-27", "agent": "ana-main", "profile": false, "fact": "bins on Tuesday"}]}),
            )
        });
        assert_eq!(
            list(&d, &http, "ana", 50).unwrap(),
            vec![
                "f1  2026-11-28  ana-main  profile  likes tea",
                "f2  2026-11-27  ana-main  -  bins on Tuesday"
            ]
        );
        let empty = FakeHttp::new(|_, _, _| (200, json!({"facts": []})));
        assert_eq!(
            list(&d, &empty, "ana", 50).unwrap(),
            vec!["ana has no memories"]
        );
        let none = FakeHttp::new(|_, _, _| (404, json!({})));
        assert!(
            list(&d, &none, "zed", 50)
                .unwrap_err()
                .to_string()
                .contains("no user named zed")
        );
    }

    #[test]
    fn profile_marks_one_fact_and_explains_a_refusal() {
        let d = dir("profile");
        let on = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/memory/profile"), "{url}");
            assert_eq!(
                body.unwrap(),
                &json!({"owner": "ana", "id": "f1", "on": true})
            );
            (200, json!({"profile": true}))
        });
        assert!(
            profile(&d, &on, "ana", "f1", true)
                .unwrap()
                .contains("f1 is in ana's profile")
        );
        let off = FakeHttp::new(|_, _, body| {
            assert_eq!(body.unwrap()["on"], false);
            (200, json!({"profile": false}))
        });
        assert!(
            profile(&d, &off, "ana", "f1", false)
                .unwrap()
                .contains("still remembered")
        );
        let full = FakeHttp::new(|_, _, _| {
            (
                409,
                json!({"message": "ana's profile is full: at most 20 facts and 2000 characters"}),
            )
        });
        let e = profile(&d, &full, "ana", "f2", true)
            .unwrap_err()
            .to_string();
        assert!(e.contains("at most 20 facts") && e.contains("--off"), "{e}");
        let gone = FakeHttp::new(|_, _, _| (404, json!({"message": "no such memory"})));
        assert!(
            profile(&d, &gone, "ana", "f9", true)
                .unwrap_err()
                .to_string()
                .contains("no memory f9")
        );
        let nobody = FakeHttp::new(|_, _, _| (404, json!({})));
        assert!(
            profile(&d, &nobody, "zed", "f1", true)
                .unwrap_err()
                .to_string()
                .contains("no user named zed")
        );
    }

    #[test]
    fn link_prints_the_address_and_whose_it_is() {
        let d = dir("link");
        let http = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/memory/link"), "{url}");
            assert_eq!(body.unwrap(), &json!({"owner": "ana"}));
            (
                200,
                json!({"url": "http://127.0.0.1:7002/memories/g1#s1", "hours": 24}),
            )
        });
        let out = link(&d, &http, "ana").unwrap();
        assert_eq!(out[1], "http://127.0.0.1:7002/memories/g1#s1");
        assert!(
            out[0].contains("for 24 hours") && out[0].contains("ana only"),
            "{out:?}"
        );
        let nobody = FakeHttp::new(|_, _, _| (404, json!({})));
        assert!(
            link(&d, &nobody, "zed")
                .unwrap_err()
                .to_string()
                .contains("no user named zed")
        );
    }

    #[test]
    fn forget_sends_one_id_or_all() {
        let d = dir("forget");
        let one = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/memory/forget"));
            assert_eq!(body.unwrap()["id"], "f1");
            (200, json!({"forgotten": 1}))
        });
        assert_eq!(
            forget(&d, &one, "ana", Some("f1")).unwrap(),
            "forgot f1 for ana"
        );
        let all = FakeHttp::new(|_, _, body| {
            assert_eq!(body.unwrap()["all"], true);
            (200, json!({"forgotten": 3}))
        });
        assert_eq!(
            forget(&d, &all, "ana", None).unwrap(),
            "forgot 3 memories for ana"
        );
        let missing = FakeHttp::new(|_, _, _| (200, json!({"forgotten": 0})));
        assert!(
            forget(&d, &missing, "ana", Some("f9"))
                .unwrap_err()
                .to_string()
                .contains("no memory f9")
        );
    }
}
