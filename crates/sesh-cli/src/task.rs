//! `sesh task list|cancel` (specs/023 contracts/pages-and-cli.md). The
//! gateway holds long tasks and works them: these commands ask its admin
//! API, which checks the owner and audits a cancel as the operator.

use crate::credential::{admin_get, admin_post};
use crate::host::http::Http;
use crate::secrets::refuse;
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

fn reason(body: &Value, status: u16) -> String {
    body["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| format!("the gateway answered {status}"))
}

fn when(v: &Value) -> String {
    v.as_u64()
        .map(|t| t.to_string())
        .unwrap_or_else(|| "-".into())
}

fn line(t: &Value, full: bool) -> String {
    let text = |k: &str| t[k].as_str().unwrap_or("").to_string();
    let state = match (text("waiting_for").as_str(), text("ended_by").as_str()) {
        ("", "") => text("state"),
        ("", by) => format!("{} ({by})", text("state")),
        (what, _) => format!("{} ({what})", text("state")),
    };
    let mut out = format!(
        "{}  {}  {state}  pieces {}  started {}  ended {}",
        text("id"),
        text("agent"),
        t["pieces"].as_u64().unwrap_or(0),
        when(&t["started"]),
        when(&t["ended"]),
    );
    // What was asked, in the agent's words: only when asked for.
    if full {
        out.push_str(&format!(
            "\n    {}\n    {}",
            text("title"),
            text("request").replace('\n', "\n    ")
        ));
    }
    out
}

/// One task per line: id, agent, state, pieces and times (seconds since
/// 1970). The title and the request text only with `full`.
pub fn list(
    dir: &Path,
    http: &dyn Http,
    owner: &str,
    all: bool,
    full: bool,
) -> Result<Vec<String>> {
    let path = format!("/tasks?owner={owner}{}", if all { "&all=1" } else { "" });
    let r = admin_get(dir, http, &path)?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    let list = r.body["tasks"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Ok(vec![format!(
            "{owner} has no tasks{}",
            if all { "" } else { " in progress" }
        )]);
    }
    Ok(list.iter().map(|t| line(t, full)).collect())
}

/// Cancels one of `owner`'s tasks in progress.
pub fn cancel(dir: &Path, http: &dyn Http, owner: &str, id: &str) -> Result<String> {
    let r = admin_post(
        dir,
        http,
        "/tasks/cancel",
        &json!({"owner": owner, "id": id}),
    )?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    Ok(format!(
        "cancelled {id}; it does nothing more, and the chat is told"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn dir() -> std::path::PathBuf {
        // One directory a test: they run in parallel, and each saves secrets.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("sesh-task-{}-{n}", std::process::id()));
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = crate::secrets::Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin-tok");
        s.save(&d).unwrap();
        d
    }

    fn one() -> Value {
        json!({"id": "t1", "owner": "ana", "agent": "anabot", "title": "Crossings",
            "state": "waiting", "waiting_for": "approval", "pieces": 2,
            "started": 1_800_000_000u64, "deadline": 1_800_086_400u64, "ended": null,
            "ended_by": "", "posted": false,
            "request": "Compare Friday's crossings."})
    }

    #[test]
    fn list_shows_what_was_asked_only_when_asked() {
        // specs/023 US5.
        let d = dir();
        let http = FakeHttp::new(|_, url, _| {
            if url.contains("/tasks?owner=ana") {
                let mut ended = one();
                ended["state"] = json!("cancelled");
                ended["waiting_for"] = json!("");
                ended["ended_by"] = json!("operator");
                ended["ended"] = json!(1_800_000_600u64);
                (200, json!({"tasks": [one(), ended]}))
            } else if url.contains("/tasks?owner=ben") {
                (200, json!({"tasks": []}))
            } else {
                (404, json!({"message": "no user named nobody"}))
            }
        });
        let out = list(&d, &http, "ana", false, false).unwrap();
        assert_eq!(
            out,
            vec![
                "t1  anabot  waiting (approval)  pieces 2  started 1800000000  ended -",
                "t1  anabot  cancelled (operator)  pieces 2  started 1800000000  ended 1800000600",
            ]
        );
        assert!(
            !out.join("\n").contains("Crossings"),
            "no content by default"
        );
        let full = list(&d, &http, "ana", true, true).unwrap();
        assert!(
            full[0].ends_with("\n    Crossings\n    Compare Friday's crossings."),
            "{full:?}"
        );
        assert_eq!(
            list(&d, &http, "ben", false, false).unwrap(),
            vec!["ben has no tasks in progress"]
        );
        assert_eq!(
            list(&d, &http, "ben", true, false).unwrap(),
            vec!["ben has no tasks"]
        );
        let e = list(&d, &http, "nobody", false, false).unwrap_err();
        assert!(e.downcast_ref::<crate::secrets::Refusal>().is_some());
        assert!(
            http.calls
                .borrow()
                .iter()
                .any(|c| c.ends_with("/admin/tasks?owner=ana&all=1"))
        );
    }

    #[test]
    fn cancel_asks_the_gateway_and_reports_its_refusal() {
        let d = dir();
        let http = FakeHttp::new(|_, url, body| {
            assert!(url.ends_with("/admin/tasks/cancel"), "{url}");
            if body.is_some_and(|b| b["id"] == "t1") {
                (200, json!({"task": {"id": "t1", "state": "cancelled"}}))
            } else {
                (
                    409,
                    json!({"message": "that can't be done to this task now"}),
                )
            }
        });
        assert_eq!(
            cancel(&d, &http, "ana", "t1").unwrap(),
            "cancelled t1; it does nothing more, and the chat is told"
        );
        let e = cancel(&d, &http, "ana", "t2").unwrap_err();
        assert_eq!(e.to_string(), "that can't be done to this task now");
        assert!(e.downcast_ref::<crate::secrets::Refusal>().is_some());
    }
}
