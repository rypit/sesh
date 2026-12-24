//! `testcred`'s own rules, its upstream faked.

use super::*;
use sesh_gateway_core::credentials::store_key;
use sesh_gateway_core::testing::fakes::FakeService;
use sesh_gateway_core::testing::world::world;

static REG: &[&Feature] = &[&TESTCRED];

#[tokio::test]
async fn the_credential_goes_to_its_own_upstream_and_only_whether_it_worked_comes_back() {
    // L-SEC-003 (a feature's credential goes to its own service only),
    // L-SEC-057 (the gateway's half: the value sent is the one stored)
    let svc = FakeService::start(|a| {
        if a.path == "/testcred" && a.bearer.as_deref() == Some("tok-right") {
            (200, b"{}".to_vec())
        } else {
            (401, b"{}".to_vec())
        }
    })
    .await;
    let url = svc.url.clone();
    let w = world(REG, move |s| {
        s.outside.insert(UPSTREAM.component.into(), url);
    })
    .await;
    let a1 = w.agent("a1", 1);
    let e = w
        .kernel
        .act(&a1, "testcred", "check", json!({}))
        .await
        .unwrap_err();
    assert!(e.message.contains("not set"), "{}", e.message);
    assert!(svc.seen().is_empty(), "nothing sent without it");
    let key = store_key("testcred", &TESTCRED.reaches.credentials[0], "ana", None);
    w.store.set(&key, "tok-wrong");
    let o = w
        .kernel
        .act(&a1, "testcred", "check", json!({}))
        .await
        .unwrap();
    assert_eq!(o.result, json!({"ok": false}));
    w.store.set(&key, "tok-right");
    let o = w
        .kernel
        .act(&a1, "testcred", "check", json!({}))
        .await
        .unwrap();
    assert_eq!(o.result, json!({"ok": true}));
    let everything = format!("{o:?} {}", json!(w.db.audit_rows().await));
    assert!(!everything.contains("tok-right") && !everything.contains("tok-wrong"));
}
