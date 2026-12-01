//! `sesh schedule list|pause|resume|extend|cancel|run` (specs/022
//! contracts/pages-and-cli.md). The gateway holds the schedules and
//! starts every run: these commands ask its admin API, which checks the
//! owner and audits the action as the operator.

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

fn line(s: &Value, full: bool) -> String {
    let text = |k: &str| s[k].as_str().unwrap_or("").to_string();
    let state = match text("paused_why").as_str() {
        "" => text("state"),
        why => format!("{} ({why})", text("state")),
    };
    let last = match s["last_run"]["status"].as_str() {
        None => "never ran".to_string(),
        Some(st) if s["last_run"]["posted"] == json!(true) => format!("last: {st}, posted"),
        Some(st) => format!("last: {st}"),
    };
    let mut out = format!(
        "{}  {}  {}  {}  next {}  ends {}  {state}  {last}",
        text("id"),
        text("agent"),
        text("name"),
        text("runs"),
        when(&s["next_run"]),
        when(&s["ends"]),
    );
    // What the agent is asked each time: only when asked for.
    if full {
        out.push_str(&format!(
            "\n    {}",
            text("request").replace('\n', "\n    ")
        ));
    }
    out
}

/// One schedule per line: id, agent, name, when it runs, its next run and
/// end (seconds since 1970), its state and its last run. The request
/// text only with `full`.
pub fn list(
    dir: &Path,
    http: &dyn Http,
    owner: &str,
    all: bool,
    full: bool,
) -> Result<Vec<String>> {
    let path = format!(
        "/schedules?owner={owner}{}",
        if all { "&all=1" } else { "" }
    );
    let r = admin_get(dir, http, &path)?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    let list = r.body["schedules"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Ok(vec![format!("{owner} has no schedules")]);
    }
    Ok(list.iter().map(|s| line(s, full)).collect())
}

/// The actions on one schedule.
pub const ACTIONS: [&str; 5] = ["pause", "resume", "extend", "cancel", "run"];

/// `pause`, `resume`, `extend`, `cancel` or `run` one of `owner`'s
/// schedules.
pub fn act(dir: &Path, http: &dyn Http, action: &str, owner: &str, id: &str) -> Result<String> {
    if !ACTIONS.contains(&action) {
        return Err(refuse(format!("unknown action {action}")));
    }
    let r = admin_post(
        dir,
        http,
        &format!("/schedules/{action}"),
        &json!({"owner": owner, "id": id}),
    )?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    Ok(match action {
        "run" => {
            let t = &r.body["task"];
            let status = t["status"].as_str().unwrap_or("unknown");
            match (
                status,
                t["posted"] == json!(true),
                t["error"].as_str().unwrap_or(""),
            ) {
                ("done" | "cut_short", true, _) => {
                    format!("ran {id}: {status}, posted to the chat")
                }
                ("done" | "cut_short", false, _) => {
                    format!(
                        "ran {id}: {status}; the result is waiting to be posted (see `sesh doctor`)"
                    )
                }
                ("nothing", ..) => format!("ran {id}: nothing to report, so nothing was posted"),
                (_, _, why) if !why.is_empty() => format!("ran {id}: {status} ({why})"),
                _ => format!("ran {id}: {status}"),
            }
        }
        "pause" => format!("paused {id}; it won't run until it is resumed"),
        "resume" => format!(
            "resumed {id}; next run at {}",
            when(&r.body["schedule"]["next_run"])
        ),
        "extend" => format!(
            "extended {id}; it now ends at {}",
            when(&r.body["schedule"]["ends"])
        ),
        _ => format!("cancelled {id}; it won't run again"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn dir() -> std::path::PathBuf {
        // One directory a test: they run in parallel, and each saves secrets.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("sesh-schedule-{}-{n}", std::process::id()));
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = crate::secrets::Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin-tok");
        s.save(&d).unwrap();
        d
    }

    fn one() -> Value {
        json!({"id": "s1", "owner": "ana", "agent": "anabot", "name": "Ferry sailings",
            "runs": "every day at 07:00", "next_run": 1_800_000_000u64, "ends": 1_807_000_000u64,
            "state": "paused", "paused_why": "failures",
            "last_run": {"status": "failed", "posted": false, "error": "the agent answered 500"},
            "request": "Tell me today's first three sailings."})
    }

    #[test]
    fn list_shows_the_request_only_when_asked() {
        let d = dir();
        let http = FakeHttp::new(|_, url, _| {
            if url.ends_with("/schedules?owner=ana") || url.ends_with("/schedules?owner=ana&all=1")
            {
                (200, json!({"schedules": [one()]}))
            } else if url.ends_with("/schedules?owner=ben") {
                (200, json!({"schedules": []}))
            } else {
                (404, json!({"message": "no user named nobody"}))
            }
        });
        let out = list(&d, &http, "ana", false, false).unwrap();
        assert_eq!(
            out,
            vec![
                "s1  anabot  Ferry sailings  every day at 07:00  next 1800000000  ends 1807000000  paused (failures)  last: failed"
            ]
        );
        assert!(!out[0].contains("sailings."), "no request text by default");
        let full = list(&d, &http, "ana", true, true).unwrap();
        assert!(
            full[0].ends_with("\n    Tell me today's first three sailings."),
            "{full:?}"
        );
        assert_eq!(
            list(&d, &http, "ben", false, false).unwrap(),
            vec!["ben has no schedules"]
        );
        let e = list(&d, &http, "nobody", false, false).unwrap_err();
        assert!(
            e.downcast_ref::<crate::secrets::Refusal>().is_some(),
            "exit code 2"
        );
        assert_eq!(e.to_string(), "no user named nobody");
        assert!(
            http.calls
                .borrow()
                .iter()
                .any(|c| c.ends_with("/admin/schedules?owner=ana&all=1"))
        );
    }

    #[test]
    fn each_action_asks_the_gateway_and_says_what_happened() {
        let d = dir();
        let http = FakeHttp::new(|_, url, body| {
            let b = body.cloned().unwrap_or_default();
            if b["id"] == "nope" {
                return (404, json!({"message": "no such schedule"}));
            }
            assert_eq!(b, json!({"owner": "ana", "id": "s1"}));
            if url.ends_with("/schedules/run") {
                (
                    200,
                    json!({"task": {"status": "done", "posted": true, "error": ""}}),
                )
            } else {
                (200, json!({"schedule": one()}))
            }
        });
        assert_eq!(
            act(&d, &http, "run", "ana", "s1").unwrap(),
            "ran s1: done, posted to the chat"
        );
        assert_eq!(
            act(&d, &http, "pause", "ana", "s1").unwrap(),
            "paused s1; it won't run until it is resumed"
        );
        assert_eq!(
            act(&d, &http, "resume", "ana", "s1").unwrap(),
            "resumed s1; next run at 1800000000"
        );
        assert_eq!(
            act(&d, &http, "extend", "ana", "s1").unwrap(),
            "extended s1; it now ends at 1807000000"
        );
        assert_eq!(
            act(&d, &http, "cancel", "ana", "s1").unwrap(),
            "cancelled s1; it won't run again"
        );
        assert_eq!(
            act(&d, &http, "cancel", "ana", "nope")
                .unwrap_err()
                .to_string(),
            "no such schedule"
        );
        assert!(
            act(&d, &http, "delete", "ana", "s1").is_err(),
            "not an action"
        );
        let calls = http.calls.borrow().clone();
        for a in ACTIONS {
            assert!(
                calls
                    .iter()
                    .any(|c| c.ends_with(&format!("/admin/schedules/{a}"))),
                "{a}"
            );
        }
    }

    #[test]
    fn a_run_that_isnt_posted_yet_says_where_to_look() {
        let d = dir();
        let reply = std::rc::Rc::new(std::cell::RefCell::new(json!({})));
        let r2 = reply.clone();
        let http = FakeHttp::new(move |_, _, _| (200, json!({"task": r2.borrow().clone()})));
        for (task, want) in [
            (
                json!({"status": "done", "posted": false, "error": ""}),
                "waiting to be posted",
            ),
            (
                json!({"status": "nothing", "posted": false, "error": ""}),
                "nothing to report",
            ),
            (
                json!({"status": "failed", "posted": false, "error": "the agent answered 500"}),
                "failed (the agent answered 500)",
            ),
            (
                json!({"status": "cut_short", "posted": true, "error": ""}),
                "cut_short, posted",
            ),
        ] {
            *reply.borrow_mut() = task;
            let out = act(&d, &http, "run", "ana", "s1").unwrap();
            assert!(out.contains(want), "{out}");
        }
    }
}
