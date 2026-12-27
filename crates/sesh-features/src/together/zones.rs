//! Times kept by every feature, taken together (specs/124 T022, FR-026,
//! SC-001): a moment written in one zone reads back the same after the
//! person's zone changes, and nothing already written is rewritten.

use serde_json::json;
use sesh_core::time::At;
use sesh_gateway_core::cx::{AgentId, Owner};
use sesh_gateway_core::testing::world::world;
use std::collections::BTreeMap;

/// Every file under `dir`, by its path below it, and what it holds.
fn files(dir: &std::path::Path) -> BTreeMap<String, String> {
    fn walk(root: &std::path::Path, d: &std::path::Path, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else if let Ok(t) = std::fs::read_to_string(&p) {
                out.insert(p.strip_prefix(root).unwrap().display().to_string(), t);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[tokio::test]
async fn a_kept_time_reads_the_same_after_a_zone_change() {
    let w = world(crate::REGISTRY, |_| {}).await;
    let ana = Owner("ana".into());
    assert!(
        w.kernel
            .operator_zone(&ana, "America/New_York")
            .await
            .unwrap()
    );
    // A daily note's line, a chat's turn, an audit row, a run: written in
    // New York.
    w.kernel
        .act(
            &w.agent("a1", 1),
            "memory",
            "remember",
            json!({"fact": "The ferry leaves at noon"}),
        )
        .await
        .unwrap();
    let chat = w
        .kernel
        .new_chat(
            &ana,
            &AgentId(sesh_gateway_core::testing::world::A1.into()),
            false,
        )
        .await
        .unwrap();
    let before = files(&w.folder_of("ana"));
    assert!(
        before.keys().any(|p| p.contains("daily-notes")),
        "{:?}",
        before.keys()
    );
    let note = before
        .iter()
        .find(|(p, _)| p.contains("daily-notes"))
        .map(|(_, t)| t.clone())
        .unwrap();
    assert!(note.contains("zone: America/New_York"), "{note}");
    let line = note
        .lines()
        .find(|l| l.starts_with("- "))
        .unwrap()
        .to_string();
    let rows = |sql: &'static str| {
        let w = &w;
        async move {
            w.db.admin_rows(sql)
                .await
                .iter()
                .map(|r| (r.get::<_, i64>(0), r.get::<_, Option<String>>(1)))
                .collect::<Vec<_>>()
        }
    };
    const AUDIT: &str =
        "SELECT extract(epoch FROM at)::bigint, at_zone FROM audit WHERE owner = 'ana' ORDER BY id";
    const RUNS: &str = "SELECT queued_at, queued_at_zone FROM runs ORDER BY id";
    let audit = rows(AUDIT).await;
    let runs = rows(RUNS).await;
    // The audit log is the operator's record, in UTC (research R2).
    assert!(!audit.is_empty());
    assert!(
        audit
            .iter()
            .all(|(_, z)| z.as_deref() == Some("+00:00[UTC]")),
        "{audit:?}"
    );

    // They move to Lisbon.
    assert!(w.kernel.operator_zone(&ana, "Europe/Lisbon").await.unwrap());

    // Nothing written was rewritten, and each moment reads back the same.
    let after = files(&w.folder_of("ana"));
    for (p, t) in &before {
        assert_eq!(after.get(p), Some(t), "{p} changed");
    }
    let day = sesh_core::time::At::in_zone(w.clock.now(), "America/New_York").day();
    let kept = sesh_core::time::At::read_line(&line[2..], "America/New_York", Some(day))
        .expect("the note's line reads as a moment");
    assert_eq!(kept.secs(), w.clock.now() - w.clock.now() % 60);
    assert_eq!(rows(AUDIT).await[..audit.len()], audit[..]);
    assert_eq!(rows(RUNS).await[..runs.len()], runs[..]);
    for (secs, z) in audit.iter().chain(&runs) {
        let at = At::of(*secs, z.as_deref().unwrap()).unwrap();
        assert_eq!(at.secs(), *secs);
    }
    // The chat's first file named its zone, and still does.
    let first = after
        .iter()
        .find(|(p, _)| p.contains(&chat.id) && p.ends_with("001.md"))
        .map(|(_, t)| t.clone())
        .unwrap();
    assert!(first.contains("zone: America/New_York"), "{first}");
}
