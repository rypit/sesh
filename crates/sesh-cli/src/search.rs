//! `sesh search status|rebuild|check` (specs/027
//! contracts/index-and-cli.md). The gateway holds the index: these
//! commands ask its admin API. Nothing here prints a title, a passage or
//! a query: counts and times only.

use crate::credential::{admin_get, admin_post};
use crate::host::http::Http;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::path::Path;

/// What the index holds, per person and kind, and which models serve it.
pub fn status(dir: &Path, http: &dyn Http) -> Result<Vec<String>> {
    let r = admin_get(dir, http, "/search/status")?;
    if r.status != 200 {
        bail!("the gateway answered {}", r.status);
    }
    let b = &r.body;
    if b["state"] != "ok" {
        bail!("the index is unavailable; check `docker compose logs gateway postgres`");
    }
    let mut out = vec![];
    let counts = b["counts"].as_array().cloned().unwrap_or_default();
    if counts.is_empty() {
        out.push("nothing is indexed yet".to_string());
    }
    for c in &counts {
        let n = |k: &str| c[k].as_u64().unwrap_or(0);
        let mut line = format!(
            "{}  {}  {} items  {} passages",
            c["owner"].as_str().unwrap_or("?"),
            c["kind"].as_str().unwrap_or("?"),
            n("items"),
            n("passages"),
        );
        if n("waiting") > 0 {
            line += &format!("  {} waiting for a vector", n("waiting"));
        }
        if n("expiring") > 0 {
            line += &format!("  {} with a time to live", n("expiring"));
        }
        out.push(line);
    }
    out.push(
        match (&b["embed"]["configured"], b["embed"]["dimensions"].as_u64()) {
            (Value::Bool(true), Some(d)) => format!(
                "meaning: {} ({d} numbers a passage)",
                b["embed"]["model"].as_str().unwrap_or("?")
            ),
            _ => "meaning: off (no embedding model is set: phrases and words only)".to_string(),
        },
    );
    out.push(if b["rerank"]["configured"] == true {
        format!(
            "reranking: on ({} searches went without it since the gateway started)",
            b["rerank_skipped"].as_u64().unwrap_or(0)
        )
    } else {
        "reranking: off (no reranking model is set)".to_string()
    });
    out.push(format!(
        "{} expired items pruned since the gateway started",
        b["pruned"].as_u64().unwrap_or(0)
    ));
    Ok(out)
}

/// Marks passages to be embedded again: one person's, or everyone's.
pub fn rebuild(dir: &Path, http: &dyn Http, owner: Option<&str>) -> Result<String> {
    let body = match owner {
        Some(o) => json!({"owner": o}),
        None => json!({}),
    };
    let r = admin_post(dir, http, "/search/rebuild", &body)?;
    match (r.status, owner) {
        (200, _) => {}
        (404, Some(o)) => bail!("no user named {o}; see `sesh user list`"),
        (s, _) => bail!("the gateway answered {s}"),
    }
    Ok(format!(
        "{} passages will be embedded again; search keeps answering meanwhile (`sesh search status` shows how many wait)",
        r.body["marked"].as_u64().unwrap_or(0)
    ))
}

/// Runs the fixed question set against the configured models.
pub fn check(dir: &Path, http: &dyn Http) -> Result<Vec<String>> {
    let r = admin_post(dir, http, "/search/check", &json!({}))?;
    if r.status != 200 {
        bail!(
            "the check couldn't run: {}",
            r.body["message"]
                .as_str()
                .unwrap_or("the gateway didn't say why")
        );
    }
    let b = &r.body;
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let share = |v: &Value| format!("{} of {}", n(&v["found"]), n(&v["asked"]));
    let total = n(&b["questions"]).max(1);
    let mut out = vec![
        format!(
            "{} of {} questions found their passage in the first three results ({}%)",
            n(&b["in_first_three"]),
            total,
            n(&b["in_first_three"]) * 100 / total
        ),
        format!("exact phrases first: {}", share(&b["phrase"])),
        format!("codes and names: {}", share(&b["code"])),
        format!("in other words: {}", share(&b["words"])),
        format!("in another language: {}", share(&b["language"])),
        format!(
            "a search took {} ms on average, {} ms at most",
            n(&b["mean_ms"]),
            n(&b["max_ms"])
        ),
    ];
    if b["meaning"] != true {
        out.push("no embedding model answered: matched by phrases and words only".into());
    }
    if b["reranked"] != true {
        out.push(
            "the reranking model didn't answer in time: results were in the combined order".into(),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use crate::secrets::Secrets;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-search-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.save(&d).unwrap();
        d
    }

    #[test]
    fn status_shows_counts_and_which_models_serve() {
        let d = dir("status");
        let http = FakeHttp::new(|_, url, _| {
            assert!(url.ends_with("/admin/search/status"), "{url}");
            (
                200,
                json!({"state": "ok", "pruned": 4, "rerank_skipped": 2,
                    "counts": [
                        {"owner": "ana", "kind": "memory", "items": 12, "passages": 12, "waiting": 0, "expiring": 0},
                        {"owner": "ana", "kind": "file", "items": 3, "passages": 210, "waiting": 40, "expiring": 1}],
                    "embed": {"configured": true, "dimensions": 1024, "model": "bge-m3"},
                    "rerank": {"configured": true}}),
            )
        });
        let out = status(&d, &http).unwrap();
        assert_eq!(out[0], "ana  memory  12 items  12 passages");
        assert_eq!(
            out[1],
            "ana  file  3 items  210 passages  40 waiting for a vector  1 with a time to live"
        );
        assert_eq!(out[2], "meaning: bge-m3 (1024 numbers a passage)");
        assert!(out[3].starts_with("reranking: on (2 searches"));
        assert!(out[4].starts_with("4 expired items pruned"));
        let none = FakeHttp::new(|_, _, _| {
            (
                200,
                json!({"state": "ok", "counts": [], "embed": {"configured": false}, "rerank": {"configured": false}}),
            )
        });
        let out = status(&d, &none).unwrap();
        assert_eq!(out[0], "nothing is indexed yet");
        assert!(out[1].starts_with("meaning: off") && out[2].starts_with("reranking: off"));
        let down = FakeHttp::new(|_, _, _| (200, json!({"state": "unavailable"})));
        assert!(status(&d, &down).is_err());
    }

    #[test]
    fn rebuild_is_for_one_person_or_everyone() {
        let d = dir("rebuild");
        let one = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/search/rebuild"));
            assert_eq!(body.unwrap(), &json!({"owner": "ana"}));
            (200, json!({"marked": 7}))
        });
        assert!(
            rebuild(&d, &one, Some("ana"))
                .unwrap()
                .starts_with("7 passages")
        );
        let all = FakeHttp::new(|_, _, body| {
            assert_eq!(body.unwrap(), &json!({}));
            (200, json!({"marked": 30}))
        });
        assert!(rebuild(&d, &all, None).unwrap().starts_with("30 passages"));
        let nobody = FakeHttp::new(|_, _, _| (404, json!({})));
        let e = rebuild(&d, &nobody, Some("zed")).unwrap_err().to_string();
        assert!(e.contains("no user named zed"));
    }

    #[test]
    fn check_reports_shares_and_times_and_what_was_missing() {
        let d = dir("check");
        let http = FakeHttp::new(|_, url, _| {
            assert!(url.ends_with("/admin/search/check"));
            (
                200,
                json!({"questions": 40, "in_first_three": 37, "mean_ms": 180, "max_ms": 900,
                    "phrase": {"asked": 10, "found": 10}, "code": {"asked": 10, "found": 10},
                    "words": {"asked": 15, "found": 13}, "language": {"asked": 5, "found": 4},
                    "meaning": true, "reranked": false}),
            )
        });
        let out = check(&d, &http).unwrap();
        assert_eq!(
            out[0],
            "37 of 40 questions found their passage in the first three results (92%)"
        );
        assert_eq!(out[1], "exact phrases first: 10 of 10");
        assert_eq!(out[4], "in another language: 4 of 5");
        assert!(out[5].contains("180 ms on average, 900 ms at most"));
        assert_eq!(out.len(), 7);
        assert!(out[6].contains("reranking model didn't answer"));
        let down = FakeHttp::new(|_, _, _| (503, json!({"message": "the index is unavailable"})));
        let e = check(&d, &down).unwrap_err().to_string();
        assert!(e.contains("the index is unavailable"));
    }
}
