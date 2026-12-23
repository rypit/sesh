//! The core tier for cards (contract §8): the routes, grants, `/state`,
//! `/act`, an ask's card and the credential card, on the test feature.
//! Each test names the ledger lines it checks.

use super::routes::{Site, router};
use super::*;
use crate::core::cx::RunId;
use crate::core::declare::Does;
use crate::core::declare::InStep;
use crate::core::testing::ROLE;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::A1;
use crate::core::testing::world::{START, World, world};
use axum::http::header;
use serde_json::json;

static REG: &[&Feature] = &[&PROBE];

/// The card routes on a local port, framed by `origins`.
async fn serve(w: &World, origins: &[&str], theme: Option<std::path::PathBuf>) -> String {
    let app = router(Site {
        kernel: w.kernel.clone(),
        origins: origins.iter().map(|o| o.to_string()).collect(),
        theme,
    });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    base
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

async fn post(url: &str, body: Value) -> (u16, Value) {
    let r = http().post(url).json(&body).send().await.unwrap();
    let status = r.status().as_u16();
    (status, r.json().await.unwrap_or(Value::Null))
}

async fn add_item(w: &World, who: &str, text: &str) -> i64 {
    let o = w
        .kernel
        .act(
            &w.operator(who).await,
            "probe",
            "add",
            json!({"text": text}),
        )
        .await
        .unwrap();
    o.result["id"].as_i64().unwrap()
}

fn ana() -> Owner {
    Owner("ana".into())
}

/// The address a show of `card` in ana's chat run 1 is delivered at.
async fn shown(w: &World, card: &str) -> CardLink {
    w.kernel
        .act(&w.agent("a1", 1), "probe", "show", json!({"card": card}))
        .await
        .unwrap();
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let d = d.iter().find(|d| d.key == card).expect("delivered");
    w.kernel
        .card_address(&ana(), None, d)
        .await
        .expect("a card")
}

#[tokio::test]
async fn only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page() {
    // L-CRD-001, L-CRD-002, L-CRD-003, L-CRD-005, L-CRD-007, L-CRD-016,
    // L-CRD-018, L-CRD-053
    let w = world(REG, |_| {}).await;
    let theme = std::env::temp_dir().join(format!("sesh-theme-{}.css", std::process::id()));
    std::fs::write(&theme, ":root{--app-bg:#123}").unwrap();
    let base = serve(
        &w,
        &["https://chat.example.net", "https://a; script-src *", "*"],
        Some(theme.clone()),
    )
    .await;
    add_item(&w, "ana", "Buy milk").await;
    let link = shown(&w, "items").await;
    assert!(link.path.starts_with("/c/probe/items/"), "{link:?}");
    assert!(!format!("{link:?}").contains(&link.secret));
    let shell = http()
        .get(format!("{base}{}", link.path))
        .send()
        .await
        .unwrap();
    assert_eq!(shell.status(), 200);
    let csp = shell.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .to_string();
    assert!(shell.headers().get(header::X_FRAME_OPTIONS).is_none());
    assert!(
        csp.ends_with("frame-ancestors https://chat.example.net"),
        "only the bare origin: {csp}"
    );
    for d in [
        "default-src 'none'",
        "script-src 'nonce-",
        "base-uri 'none'",
        "form-action 'none'",
    ] {
        assert!(csp.contains(d), "{csp}");
    }
    let html = shell.text().await.unwrap();
    // The shell holds nothing of the card and not its secret.
    assert!(!html.contains("Buy milk") && !html.contains(&link.secret));
    assert_eq!(html.matches("<script").count(), 1);
    // Nothing beside or under a card's address is framed.
    for path in [
        format!("{}/state", link.path),
        format!("{}/act", link.path),
        "/theme.css".to_string(),
        "/card-icons.woff2".to_string(),
        "/c/probe/nope/abc".to_string(),
        "/c/probe/items/".to_string(),
        "/c/probe/items".to_string(),
        "/approve/x".to_string(),
    ] {
        let r = http().get(format!("{base}{path}")).send().await.unwrap();
        let csp = r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(csp.contains("frame-ancestors 'none'"), "{path}: {csp}");
        assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY", "{path}");
    }
    let r = http()
        .get(format!("{base}/c/probe/nope/abc"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    // The theme: the operator's bytes, read fresh, never framed or sniffed.
    let r = http()
        .get(format!("{base}/theme.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(r.text().await.unwrap(), ":root{--app-bg:#123}");
    std::fs::write(&theme, ":root{--app-bg:#456}").unwrap();
    let r = http()
        .get(format!("{base}/theme.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.text().await.unwrap(), ":root{--app-bg:#456}");
    std::fs::remove_file(&theme).unwrap();
    let r = http()
        .get(format!("{base}/theme.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        r.text().await.unwrap(),
        "",
        "a missing file is an empty stylesheet"
    );
    let r = http()
        .get(format!("{base}/card-icons.woff2"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.bytes().await.unwrap().as_ref(), model::icon::FONT);
    // A route card's map files (specs/098 FR-009, ADR 0095 d3): the
    // vendored MapLibre at its version, typed, never sniffed, cached for
    // good, and readable by a sandboxed frame, whose module fetch is a
    // CORS one; nothing else under them, and never framed.
    for (file, kind) in [
        ("maplibre-gl.mjs", "text/javascript"),
        ("maplibre-gl-worker.mjs", "text/javascript"),
        ("maplibre-gl.css", "text/css"),
    ] {
        let r = http()
            .get(format!("{base}{}/{file}?v=6.23.0", super::map::FILES))
            .header(header::ORIGIN, "null")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200, "{file}");
        assert_eq!(r.headers()[header::CONTENT_TYPE], kind, "{file}");
        assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(r.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "null");
        assert!(
            r.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(
            r.bytes().await.unwrap().as_ref(),
            super::map::file(file).unwrap().1
        );
    }
    for nope in [
        "/card-map/0.0.0/maplibre-gl.mjs",
        &format!("{}/maplibre-gl.mjs.map", super::map::FILES),
        &format!("{}/LICENSE.txt", super::map::FILES),
        &format!("{}/SOURCE", super::map::FILES),
    ] {
        let r = http().get(format!("{base}{nope}")).send().await.unwrap();
        assert_eq!(r.status(), 404, "{nope}");
    }
    // A sandboxed frame may post to a card's routes; another site and
    // credentials never.
    let pre = http()
        .request(
            reqwest::Method::OPTIONS,
            format!("{base}{}/state", link.path),
        )
        .header(header::ORIGIN, "null")
        .send()
        .await
        .unwrap();
    assert_eq!(pre.status(), 204);
    assert_eq!(pre.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "null");
    assert_eq!(pre.headers()[header::ACCESS_CONTROL_ALLOW_METHODS], "POST");
    assert_eq!(
        pre.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
        "content-type"
    );
    assert!(
        pre.headers()
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .is_none()
    );
    let other = http()
        .post(format!("{base}{}/state", link.path))
        .header(header::ORIGIN, "https://evil.example")
        .json(&json!({"secret": link.secret}))
        .send()
        .await
        .unwrap();
    assert!(
        other
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
    let theme_cors = http()
        .get(format!("{base}/theme.css"))
        .header(header::ORIGIN, "null")
        .send()
        .await
        .unwrap();
    assert!(
        theme_cors
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none(),
        "a page that is not a card's answers no frame's call"
    );
    // With no origins set, nothing frames any page.
    let none = serve(&w, &[], None).await;
    let r = http()
        .get(format!("{none}{}", link.path))
        .send()
        .await
        .unwrap();
    assert!(
        r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .ends_with("frame-ancestors 'none'")
    );
}

#[tokio::test]
async fn a_cards_state_needs_its_grant_and_shows_only_its_owners_things() {
    // L-CRD-016, L-CRD-017, L-ISO-054, L-ISO-055, L-SEC-047, L-SEC-046
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &["https://chat.example.net"], None).await;
    add_item(&w, "ana", "Buy milk").await;
    add_item(&w, "ben", "Ben's secret plan").await;
    let link = shown(&w, "items").await;
    let state = format!("{base}{}/state", link.path);
    let (s, b) = post(&state, json!({"secret": link.secret})).await;
    assert_eq!(s, 200, "{b}");
    let html = b["html"].as_str().unwrap();
    assert!(html.contains("Buy milk") && !html.contains("Ben"), "{html}");
    model::render::check(html).unwrap();
    // The stored grant is its hash, bound to one owner and one card.
    let rows =
        w.db.admin_rows("SELECT owner, feature, card, secret_sha256, expires_at FROM card_grants")
            .await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<_, String>("owner"), "ana");
    assert_eq!(rows[0].get::<_, String>("card"), "items");
    let sha: String = rows[0].get("secret_sha256");
    assert_eq!(sha, crate::core::asks::sha256_hex(&link.secret));
    assert_ne!(sha, link.secret);
    assert_eq!(rows[0].get::<_, i64>("expires_at"), START + 3600);
    // Every bad grant gets one answer, and shows nothing.
    let grant = link.path.rsplit('/').next().unwrap().to_string();
    let mut bad = vec![
        (state.clone(), json!({"secret": "wrong"})),
        (state.clone(), json!({})),
        (
            format!("{base}/c/probe/other/{grant}/state"),
            json!({"secret": link.secret}),
        ),
        (
            format!("{base}/c/probe/items/nosuchgrant/state"),
            json!({"secret": link.secret}),
        ),
    ];
    // Ben's own grant's secret on ana's grant.
    w.kernel
        .act(&w.agent("b1", 1), "probe", "show", json!({}))
        .await
        .unwrap();
    let bd = w.kernel.deliveries(&Owner("ben".into()), RunId(201)).await;
    let ben = w
        .kernel
        .card_address(&Owner("ben".into()), None, &bd[0])
        .await
        .unwrap();
    bad.push((state.clone(), json!({"secret": ben.secret})));
    for (url, body) in bad {
        let (s, b) = post(&url, body).await;
        assert_eq!(s, 403, "{url}");
        assert_eq!(b, json!({"message": BAD_GRANT}), "{url}");
    }
    // Expired: the same answer.
    w.clock.set(START + 3600);
    let (s, b) = post(&state, json!({"secret": link.secret})).await;
    assert_eq!((s, b), (403, json!({"message": BAD_GRANT})));
    // The gateway can't delete a grant; the prune removes those long
    // expired, by the database's clock.
    assert!(
        w.db.admin_try(&format!("SET ROLE {ROLE}; DELETE FROM card_grants"))
            .await
            .is_err()
    );
    w.db.admin("RESET ROLE; UPDATE card_grants SET expires_at = 0 WHERE owner = 'ben'")
        .await;
    assert_eq!(w.kernel.grants_sweep().await.unwrap(), 1);
    // A draw is audited as the person's read, with no content.
    let rows = w.db.audit_rows().await;
    let drawn: Vec<&Value> = rows
        .iter()
        .filter(|r| r["reason"] == "card drawn")
        .collect();
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0]["actor"], "person");
    assert_eq!(drawn[0]["owner"], "ana");
    assert_eq!(
        (drawn[0]["feature"].as_str(), drawn[0]["action"].as_str()),
        (Some("probe"), Some("items"))
    );
    assert!(!json!(rows).to_string().contains("Buy milk"));
}

#[tokio::test]
async fn a_button_runs_its_action_as_the_person_audited_first_and_never_gated() {
    // L-APR-004, L-APR-005, L-CRD-035, L-ISO-006 (cards), L-ISO-056,
    // L-CNT-010, L-AUD-005 (cards)
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    let milk = add_item(&w, "ana", "Buy milk").await;
    let bens = add_item(&w, "ben", "Ben's plan").await;
    let link = shown(&w, "items").await;
    let act = format!("{base}{}/act", link.path);
    // `forget` always asks an agent; the person on a card is not gated.
    let (s, b) = post(
        &act,
        json!({"secret": link.secret, "action": "forget", "id": milk.to_string()}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    assert_eq!(b["message"], "Done.");
    assert!(!b["html"].as_str().unwrap().contains("Buy milk"));
    assert_eq!(
        w.db.admin_rows("SELECT count(*) FROM asks").await[0].get::<_, i64>(0),
        0,
        "nobody was asked"
    );
    let rows = w.db.audit_rows().await;
    let of = |o: &str| {
        rows.iter().any(|r| {
            r["actor"] == "person"
                && r["action"] == "forget"
                && r["owner"] == "ana"
                && r["outcome"] == o
        })
    };
    assert!(of("attempted") && of("allowed"), "{rows:#?}");
    // Another person's id is no focus: refused, untouched.
    let (s, _) = post(
        &act,
        json!({"secret": link.secret, "action": "seen", "id": bens.to_string()}),
    )
    .await;
    assert_eq!(s, 404);
    assert_eq!(
        w.db.admin_rows("SELECT count(*) FROM probe_items WHERE owner = 'ben' AND NOT seen")
            .await[0]
            .get::<_, i64>(0),
        1
    );
    // Only a declared button: no other action of the feature, nor a field
    // it doesn't declare, nor an owner.
    let (s, b) = post(
        &act,
        json!({"secret": link.secret, "action": "remove", "text": "x"}),
    )
    .await;
    assert_eq!(
        (s, b["message"].as_str()),
        (400, Some("This card has no such button."))
    );
    // With the audit log refusing writes, a button changes nothing.
    let id = add_item(&w, "ana", "Call the dentist").await;
    w.db.admin(&format!("REVOKE INSERT ON audit FROM {ROLE}"))
        .await;
    let (s, _) = post(
        &act,
        json!({"secret": link.secret, "action": "forget", "id": id.to_string()}),
    )
    .await;
    assert_eq!(s, 503);
    w.db.admin(&format!("GRANT INSERT ON audit TO {ROLE}"))
        .await;
    assert_eq!(
        w.db.admin_rows("SELECT count(*) FROM probe_items WHERE owner = 'ana'")
            .await[0]
            .get::<_, i64>(0),
        1
    );
    // The audit rows of the card's change hold ids, never what it showed.
    assert!(
        !json!(w.db.audit_rows().await)
            .to_string()
            .contains("dentist")
    );
}

#[tokio::test]
async fn a_card_about_one_thing_is_bound_to_it() {
    // L-CRD-005 (a card's one way of being addressed), L-ISO-054
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    let milk = add_item(&w, "ana", "Buy milk").await;
    let link = w
        .kernel
        .grant_card(
            &ana(),
            "probe",
            "other",
            Some(&milk.to_string()),
            None,
            600,
            false,
        )
        .await
        .unwrap();
    let (s, b) = post(
        &format!("{base}{}/state", link.path),
        json!({"secret": link.secret}),
    )
    .await;
    assert_eq!(s, 200);
    assert!(b["html"].as_str().unwrap().contains("Buy milk"));
    // About a thing that is gone: not there.
    let gone = w
        .kernel
        .grant_card(&ana(), "probe", "other", Some("999999"), None, 600, false)
        .await
        .unwrap();
    let (s, _) = post(
        &format!("{base}{}/state", gone.path),
        json!({"secret": gone.secret}),
    )
    .await;
    assert_eq!(s, 404);
    // An effect's `about` must be an id; anything else is about nothing.
    w.kernel
        .act(&w.agent("a1", 2), "probe", "show", json!({"card": "other"}))
        .await
        .unwrap();
    let d = w.kernel.deliveries(&ana(), RunId(2)).await;
    assert_eq!(d[0].key, "other");
}

/// Agent a1 asks to send `text`; the ask's card's address.
async fn ask_card(w: &World, text: &str) -> (String, CardLink) {
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://shop.example/basket", "text": text, "quiet": false}),
        )
        .await
        .unwrap();
    let id = o.result["ask"].as_str().unwrap().to_string();
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let d = d
        .iter()
        .find(|d| d.kind == crate::core::effects::DeliveryKind::Ask && d.key == id)
        .unwrap();
    let link = w.kernel.card_address(&ana(), None, d).await.unwrap();
    (id, link)
}

#[tokio::test]
async fn an_asks_card_shows_the_question_and_the_call_and_answers_it() {
    // L-APR-003, L-APR-009, L-APR-010, L-APR-011, L-APR-012, L-APR-014,
    // L-APR-020, L-APR-038, L-UNT-047, L-UNT-048, L-UNT-049, L-SEC-043
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    let (id, link) = ask_card(&w, "two tins\u{202E}evil").await;
    assert!(link.path.starts_with("/c/core/ask/"));
    let state = format!("{base}{}/state", link.path);
    let (s, b) = post(&state, json!({"secret": link.secret})).await;
    assert_eq!(s, 200, "{b}");
    let html = b["html"].as_str().unwrap();
    model::render::check(html).unwrap();
    for want in [
        "Send this item?",
        "Approval<span class=by><bdi dir=auto>Robin</bdi> asks</span>",
        // Its id, with every argument, under "Exactly what will be done".
        "<dt>Agent</dt><dd><bdi dir=auto>00000000-0000-4000-8000-0000000000a1</bdi></dd>",
        "data-act=yes",
        ">Send</button>",
        ">Don&#39;t send</button>",
        "Exactly what will be done",
        // An argument the action doesn't declare: its raw name, as code.
        "<dt><code><bdi dir=auto>quiet</bdi></code></dt>",
        // The site the call goes to, drawn as one.
        "<b>shop.example</b>",
        // The person's own time: an expiry, in words.
        "Expires <time datetime=",
        "⟦U+202E⟧",
        "hidden or look-alike",
        "holds more than the summary shows",
        "data-act=always_allow",
        "shop.example",
    ] {
        assert!(html.contains(want), "{want} not in {html}");
    }
    assert!(!html.contains('\u{202E}'));
    // The other argument is not in the summary, only in the details.
    let summary = &html[..html.find("Exactly what").unwrap()];
    assert!(!summary.contains("quiet"), "{summary}");
    // A wrong secret decides nothing; another person's grant on the ask
    // shows nothing.
    let act = format!("{base}{}/act", link.path);
    let (s, _) = post(&act, json!({"secret": "x", "action": "yes"})).await;
    assert_eq!(s, 403);
    let bens = w
        .kernel
        .grant_card(&Owner("ben".into()), CORE, ASK, Some(&id), None, 600, false)
        .await
        .unwrap();
    let (s, _) = post(
        &format!("{base}{}/act", bens.path),
        json!({"secret": bens.secret, "action": "yes"}),
    )
    .await;
    assert_eq!(s, 403);
    // Yes on the card decides nothing: it gives the words to send in the
    // person's chat (threat model F6).
    let (s, b) = post(&act, json!({"secret": link.secret, "action": "yes"})).await;
    assert_eq!(s, 200, "{b}");
    assert_eq!(b["message"], crate::core::cards::routes::CONFIRM_IN_CHAT);
    let words = b["chat"].as_str().unwrap().to_string();
    assert!(
        words.starts_with("My answer to the approval card: yes"),
        "{words}"
    );
    assert!(!words.contains("tins") && !words.contains("shop.example"));
    let sent = || async {
        w.db.admin_rows("SELECT count(*) FROM probe_items WHERE sent_to IS NOT NULL")
            .await[0]
            .get::<_, i64>(0)
    };
    assert_eq!(sent().await, 0, "a press alone runs nothing");
    // Sent from another person's chat, the words decide nothing, and are
    // spent.
    let e = w
        .kernel
        .answer_in_chat(&Owner("ben".into()), &words)
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(e.status, 410);
    assert_eq!(sent().await, 0);
    let e = w
        .kernel
        .answer_in_chat(&ana(), &words)
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(e.status, 410, "a code is good once");
    // A newer press replaces the older words; from the owner's chat they
    // run the stored call, as the agent's ask.
    let (_, b) = post(&act, json!({"secret": link.secret, "action": "no"})).await;
    let older = b["chat"].as_str().unwrap().to_string();
    let (_, b) = post(&act, json!({"secret": link.secret, "action": "yes"})).await;
    let words = b["chat"].as_str().unwrap().to_string();
    assert_eq!(
        w.kernel
            .answer_in_chat(&ana(), &older)
            .await
            .unwrap()
            .unwrap_err()
            .status,
        410
    );
    let said = w
        .kernel
        .answer_in_chat(&ana(), &words)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(said.said, "Approved, and done.");
    assert_eq!(sent().await, 1);
    let (s, b) = post(&state, json!({"secret": link.secret})).await;
    assert_eq!(s, 200);
    assert!(
        b["html"]
            .as_str()
            .unwrap()
            .contains("You approved this, and it was done.")
    );
    let (s, _) = post(&act, json!({"secret": link.secret, "action": "no"})).await;
    assert_eq!(s, 409, "the first answer wins");
    // An ask's own address with no grant opens nothing.
    let (ask2, link2) = ask_card(&w, "one tin").await;
    let (s, _) = post(
        &format!("{base}/c/core/ask/{ask2}/act"),
        json!({"secret": "", "action": "always_allow", "scope": "wide", "mine": false}),
    )
    .await;
    assert_eq!(s, 403);
    let (s, b) = post(
        &format!("{base}{}/act", link2.path),
        json!({"secret": link2.secret, "action": "always_allow", "scope": "wide", "mine": false}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    let words = b["chat"].as_str().unwrap();
    w.kernel
        .answer_in_chat(&ana(), words)
        .await
        .unwrap()
        .unwrap();
    let rule =
        w.db.admin_rows("SELECT scope::text, agent::text, expires_at FROM standing_rules")
            .await;
    assert_eq!(rule.len(), 1);
    assert_eq!(
        rule[0].get::<_, String>(0),
        "{\"site\": [\"*.shop.example\"]}"
    );
    assert_eq!(rule[0].get::<_, Option<String>>(1), None);
    // A rule from a card lapses after 90 days (threat model F21).
    let now = w.kernel.now();
    assert_eq!(rule[0].get::<_, Option<i64>>(2), Some(now + 90 * 86400));
    // The agent's result never carried a card's address or secret.
    let o = w
        .kernel
        .act(&w.agent("a1", 3), "probe", "list", json!({}))
        .await
        .unwrap();
    let all = format!("{:?}", o);
    assert!(!all.contains(&link.secret) && !all.contains("/c/core"));
}

#[tokio::test]
async fn a_late_asks_card_says_expired_and_takes_no_press_before_any_sweep() {
    // specs/112 FR-002 (ADR 0107 d1): the card and its press read where
    // the ask stands from the ask module, so a late ask nobody has
    // marked yet is expired on both.
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    let (id, _) = ask_card(&w, "one tin").await;
    // A grant that outlasts the ask, as one issued just before its time.
    let link = w
        .kernel
        .grant_card(&ana(), CORE, ASK, Some(&id), None, 3600, false)
        .await
        .unwrap();
    w.clock.set(START + 901);
    let marked = || async {
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{id}'"))
            .await[0]
            .get::<_, String>("state")
    };
    assert_eq!(marked().await, "pending", "no sweep ran");
    let (s, b) = post(
        &format!("{base}{}/state", link.path),
        json!({"secret": link.secret}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    let html = b["html"].as_str().unwrap();
    assert!(html.contains("This request expired unanswered."), "{html}");
    assert!(!html.contains("data-act="), "no button: {html}");
    for action in ["yes", "no"] {
        let (s, b) = post(
            &format!("{base}{}/act", link.path),
            json!({"secret": link.secret, "action": action}),
        )
        .await;
        assert_eq!(
            (s, b["message"].as_str()),
            (410, Some("This request has expired.")),
            "{action}"
        );
    }
}

#[tokio::test]
async fn a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere() {
    // L-SEC-014, L-SEC-038, L-SEC-039, L-SEC-040, L-CRD-037 (the core's
    // half), L-CRD-038, L-CRD-039, L-CRD-041, L-RUN-035 (a credential
    // card's notice)
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "login_at",
            json!({"site": "bank.example"}),
        )
        .await
        .unwrap();
    assert_eq!(o.result["login"], false);
    assert!(
        o.told
            .iter()
            .any(|t| t.text() == "The person has been asked for a login for bank.example. Don't describe what they are shown."),
        "{:?}",
        o.told
    );
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let a1 = AgentId(A1.into());
    let link = w
        .kernel
        .card_address(&ana(), Some(&a1), &d[0])
        .await
        .unwrap();
    assert!(link.path.starts_with("/c/core/login/"));
    let state = format!("{base}{}/state", link.path);
    let act = format!("{base}{}/act", link.path);
    let (_, b) = post(&state, json!({"secret": link.secret})).await;
    let html = b["html"].as_str().unwrap();
    model::render::check(html).unwrap();
    assert!(
        html.contains("Your agent needs a login for bank.example"),
        "{html}"
    );
    assert!(html.contains("type=password") && !html.contains("value="));
    // A password is needed, and a code key must be one: nothing stored.
    let typed = "hunter2-on-the-card";
    for bad in [
        json!({"secret": link.secret, "action": "save", "username": "ana", "password": ""}),
        json!({"secret": link.secret, "action": "save", "username": "ana", "password": typed, "totp": "not a key!"}),
    ] {
        let (s, _) = post(&act, bad).await;
        assert_eq!(s, 400);
    }
    assert!(w.store.all().is_empty());
    let (s, b) = post(
        &act,
        json!({"secret": link.secret, "action": "save", "username": "ana@bank",
            "password": typed, "totp": "JBSW Y3DP EHPK 3PXP"}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    assert_eq!(b["message"], "Saved.");
    // L-SEC-041 (the core's half): which site has a login, and by whom;
    // never the login.
    let rows =
        w.db.admin_rows("SELECT owner, feature, host, saved_by FROM site_logins")
            .await;
    assert_eq!(rows.len(), 1);
    let got: Vec<String> = (0..4).map(|i| rows[0].get::<_, String>(i)).collect();
    assert_eq!(got, ["ana", "probe", "bank.example", "person"]);
    let stored = w.store.all();
    assert_eq!(stored.len(), 1);
    assert!(stored[0].0.starts_with("PROBE__LOGIN__S"));
    assert!(stored[0].1.contains(typed) && stored[0].1.contains("JBSWY3DPEHPK3PXP"));
    // Once: a second answer is refused, and the card says so.
    let (s, _) = post(
        &act,
        json!({"secret": link.secret, "action": "save", "username": "x", "password": "other"}),
    )
    .await;
    assert_eq!(s, 409);
    let (_, later) = post(&state, json!({"secret": link.secret})).await;
    assert!(later["html"].as_str().unwrap().contains(USED));
    // The agent is told, once, in the core's words; its feature finds it.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "login_at",
            json!({"site": "bank.example"}),
        )
        .await
        .unwrap();
    assert_eq!(o.result["login"], true);
    assert!(
        o.notices
            .iter()
            .any(|n| n.text() == "Your owner provided the login for bank.example."),
        "{:?}",
        o.notices
    );
    // Nothing typed is anywhere but the store.
    let mut seen = json!(w.db.audit_rows().await).to_string();
    seen += &format!("{:?} {:?} {b} {later}", o, w.channel.sent());
    seen += &json!(
        w.db.admin_rows("SELECT summary FROM run_entries WHERE summary IS NOT NULL")
            .await
            .iter()
            .map(|r| r.get::<_, String>(0))
            .collect::<Vec<_>>()
    )
    .to_string();
    assert!(
        !seen.contains(typed) && !seen.contains("ana@bank"),
        "{seen}"
    );
    // It lasts fifteen minutes.
    let rows =
        w.db.admin_rows("SELECT expires_at, one_use FROM card_grants")
            .await;
    assert_eq!(rows[0].get::<_, i64>(0), START + 900);
    assert!(rows[0].get::<_, bool>(1));
}

#[tokio::test]
async fn declining_a_login_card_is_audited_first_and_stores_nothing() {
    // L-CRD-041, L-SEC-042 (no card sets an install's key)
    let w = world(REG, |_| {}).await;
    let base = serve(&w, &[], None).await;
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "login_at",
            json!({"site": "shop.example"}),
        )
        .await
        .unwrap();
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let a1 = AgentId(A1.into());
    let link = w
        .kernel
        .card_address(&ana(), Some(&a1), &d[0])
        .await
        .unwrap();
    let act = format!("{base}{}/act", link.path);
    // With the audit log down, nothing is decided and the card stays.
    w.db.admin(&format!("REVOKE INSERT ON audit FROM {ROLE}"))
        .await;
    let (s, _) = post(&act, json!({"secret": link.secret, "action": "decline"})).await;
    assert_eq!(s, 503);
    // Nor is a login saved without its row (specs/112 FR-019).
    let (s, _) = post(
        &act,
        json!({"secret": link.secret, "action": "save", "password": "p"}),
    )
    .await;
    assert_eq!(s, 503);
    assert!(w.store.all().is_empty());
    w.db.admin(&format!("GRANT INSERT ON audit TO {ROLE}"))
        .await;
    let (s, b) = post(&act, json!({"secret": link.secret, "action": "decline"})).await;
    assert_eq!(
        (s, b["message"].as_str()),
        (200, Some("Nothing was saved."))
    );
    assert!(w.store.all().is_empty());
    let (s, _) = post(
        &act,
        json!({"secret": link.secret, "action": "save", "password": "p"}),
    )
    .await;
    assert_eq!(s, 409);
    let rows = w.db.audit_rows().await;
    assert!(rows.iter().any(|r| r["actor"] == "person"
        && r["reason"] == "credential card: declined"
        && r["args"]["site"] == "shop.example"));
    let o = w
        .kernel
        .act(&w.agent("a1", 2), "probe", "list", json!({}))
        .await
        .unwrap();
    assert!(
        o.notices
            .iter()
            .any(|n| n.text().starts_with("Your owner declined"))
    );
    // Only a person's site login has a card; the install's key never.
    let token = Delivery {
        kind: DeliveryKind::Login,
        feature: "nope".into(),
        key: "shop.example".into(),
    };
    assert!(w.kernel.card_address(&ana(), None, &token).await.is_none());
}

#[tokio::test]
async fn the_operators_link_opens_the_same_card_as_a_page_bound_to_that_owner_and_card() {
    // L-CRD-035 (a page is the same card in a larger shell, ADR 0043 d3),
    // L-CRD-016 (a full page shows nothing without its secret), L-CRD-002
    // (a full page refuses every frame); the operator's command issues its
    // grant, bound to one owner and one card.
    use crate::core::commands::{Admin, router as admin_router};
    use crate::core::testing::world::ADMIN;
    let w = world(REG, |s| s.cards_base = "https://cards.example".into()).await;
    let base = serve(&w, &["https://chat.example.net"], None).await;
    let app = admin_router(Admin {
        kernel: w.kernel.clone(),
        supervisor: None,
        hand: None,
    });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let admin = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    add_item(&w, "ana", "Buy milk").await;
    add_item(&w, "ben", "Ben's secret plan").await;
    let issue = |token: &'static str, body: Value, card: &'static str| {
        let admin = admin.clone();
        async move {
            let r = http()
                .post(format!("{admin}/admin/cards/probe/{card}"))
                .bearer_auth(token)
                .json(&body)
                .send()
                .await
                .unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    // Only with the admin token, for a person, of a declared card.
    assert_eq!(
        issue("wrong", json!({"owner": "ana"}), "items").await.0,
        401
    );
    assert_eq!(
        issue("tok-a1", json!({"owner": "ana"}), "items").await.0,
        403
    );
    assert_eq!(issue(ADMIN, json!({"owner": "zed"}), "items").await.0, 404);
    assert_eq!(issue(ADMIN, json!({"owner": "ana"}), "nope").await.0, 404);
    let (s, b) = issue(ADMIN, json!({"owner": "ana"}), "items").await;
    assert_eq!(s, 200, "{b}");
    let (path, secret) = (b["path"].as_str().unwrap(), b["secret"].as_str().unwrap());
    assert!(path.starts_with("/p/probe/items/"), "{path}");
    // The secret is in the address's fragment only.
    assert!(!path.contains(secret));
    assert_eq!(
        b["address"],
        format!("https://cards.example{path}#{secret}")
    );
    // The grant: bound to ana and to that card, its secret kept hashed.
    let grant = path.rsplit('/').next().unwrap();
    let rows =
        w.db.admin_rows(&format!(
            "SELECT owner, feature, card, secret_sha256 FROM card_grants WHERE id = '{grant}'"
        ))
        .await;
    assert_eq!(rows[0].get::<_, String>("owner"), "ana");
    assert_eq!(rows[0].get::<_, String>("card"), "items");
    assert_ne!(rows[0].get::<_, String>("secret_sha256"), secret);
    // Audited as the operator's, before it was issued, with no secret.
    let audit = w.db.audit_rows().await;
    assert!(audit.iter().any(|r| r["actor"] == "operator"
        && r["owner"] == "ana"
        && r["action"] == "items"
        && r["reason"] == "card grant issued"));
    assert!(!json!(audit).to_string().contains(secret));
    // The page: the card's shell in a page of its own, framed by nobody.
    let r = http().get(format!("{base}{path}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY");
    let html = r.text().await.unwrap();
    assert!(html.contains("<html lang=en class=page>"), "{html}");
    assert!(!html.contains("Buy milk") && !html.contains(secret));
    // It draws the same card as the chat's card of the same grant.
    let (s, page) = post(&format!("{base}{path}/state"), json!({"secret": secret})).await;
    assert_eq!(s, 200);
    let (s, framed) = post(
        &format!("{base}{}/state", path.replacen("/p/", "/c/", 1)),
        json!({"secret": secret}),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(page["html"], framed["html"]);
    let html = page["html"].as_str().unwrap();
    assert!(html.contains("Buy milk") && !html.contains("Ben's secret plan"));
    // Bound to that card: another card's address with it opens nothing.
    let (s, _) = post(
        &format!("{base}/p/probe/other/{grant}/state"),
        json!({"secret": secret}),
    )
    .await;
    assert_eq!(s, 403);
    // And its buttons act for ana alone, from the page.
    let id =
        w.db.admin_rows("SELECT id FROM probe_items WHERE owner = 'ana'")
            .await[0]
            .get::<_, i64>("id");
    let (s, b) = post(
        &format!("{base}{path}/act"),
        json!({"secret": secret, "action": "seen", "id": id.to_string()}),
    )
    .await;
    assert_eq!(s, 200, "{b}");
    assert!(
        w.db.admin_rows("SELECT seen FROM probe_items WHERE owner = 'ana'")
            .await[0]
            .get::<_, bool>("seen")
    );
}

#[test]
fn every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network() {
    // L-CRD-048 (a gallery page needs no script, link or network): the
    // screenshots' pages, every declared card's fixtures, every sample of
    // every ask, every session's live view and the core's own, with plain
    // and hostile text.
    let all = gallery(crate::features::REGISTRY);
    let stems: Vec<&str> = all.iter().map(|s| s.stem.as_str()).collect();
    for want in [
        "core/ask-done",
        "core/ask-declined",
        "core/ask-expired",
        "core/login",
        "core/login-stored",
        "core/login-used",
        "browser/live",
        "browser/live-waiting",
        "browser/live-taken-over",
        "browser/live-ended",
        "browser/ask-submit-form",
        "browser/ask-upload-file",
        "browser/ask-login-first",
        "news/ask-add-feed",
        "schedule/ask-propose-weekly",
        "schedule/ask-propose-watch",
        "schedule/ask-cancel-weekly",
    ] {
        assert!(stems.contains(&want), "{want} in {stems:?}");
    }
    let mut unique = stems.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), stems.len(), "a stem twice: {stems:?}");
    for f in crate::features::REGISTRY {
        for c in f.offers.cards {
            assert!(
                stems
                    .iter()
                    .any(|s| s.starts_with(&format!("{}/{}", f.id, c.id)))
            );
        }
        // Every action that may ask has its own ask drawn, in its own
        // words, for each of its samples.
        for a in f.offers.actions {
            let Does::Change(c) = &a.does else { continue };
            let Some(p) = c.ask.prompt() else { continue };
            assert!(!p.samples.is_empty(), "{}.{}", f.id, a.id);
            for sample in p.samples {
                let stem = format!("{}/ask-{}-{}", f.id, a.id, sample.name);
                let shot = all.iter().find(|s| s.stem == stem).expect(&stem);
                let html = shot.html();
                for w in [&p.question, &p.yes, &p.no] {
                    assert!(html.contains(&w.html()), "{stem}: {}", w.text());
                }
                for ch in p.choices {
                    assert!(html.contains(&ch.label.html()), "{stem}");
                }
                // A rule is offered only where one may answer the call
                // (specs/071: `Ask::RuleIf`).
                if c.rule_may(&(sample.args)()) {
                    assert!(html.contains("Always allow"), "{stem}");
                } else {
                    assert!(!html.contains("Always allow"), "{stem}");
                }
            }
        }
    }
    // The quiet-hours choice is the person's, drawn on the schedule's ask.
    let propose = all
        .iter()
        .find(|s| s.stem == "schedule/ask-propose-weekly")
        .unwrap()
        .html();
    assert!(propose.contains("It may notify me during quiet hours"));
    assert!(propose.contains("This chat"), "{propose}");
    for shot in &all {
        let stem = &shot.stem;
        model::render::check(&shot.html()).unwrap_or_else(|e| panic!("{stem}: {e}"));
        let page = gallery_page(shot, b"font");
        assert!(
            !page.contains("<script") && !page.contains("<link"),
            "{stem}"
        );
        assert!(!page.contains("url(/"), "{stem}: an address in its page");
    }
    for h in model::hostile_texts() {
        for shot in shots(crate::features::REGISTRY, &Texts::Hostile(&h)) {
            let html = shot.html();
            model::render::check(&html).unwrap_or_else(|e| panic!("{}: {e}", shot.stem));
            assert!(
                !(h.contains('<') && html.contains(h.as_str())),
                "{}",
                shot.stem
            );
        }
    }
}

#[test]
fn an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere() {
    // The main view holds content, not a form: a schedule in words, a
    // file, a site, a quote; an internal value (an element's number, an
    // id, a reference) is only under "Exactly what will be done", where
    // every argument is, raw and whole.
    let all = gallery(crate::features::REGISTRY);
    let html = |stem: &str| all.iter().find(|s| s.stem == stem).unwrap().html();
    let main = |h: &str| h[..h.find("Exactly what").unwrap()].to_string();
    let weekly = html("schedule/ask-propose-weekly");
    let m = main(&weekly);
    assert!(
        m.contains("<b><bdi dir=auto>Weekend market list</bdi></b><small>Fridays at 07:30 · until 31 December 2026</small>"),
        "{m}"
    );
    for raw in ["fri", "2026-12-31", "UTC", "dl class=call"] {
        assert!(!m.contains(raw), "{raw} in {m}");
    }
    assert!(weekly.contains("2026-12-31") && weekly.contains(">fri<"));
    let watch = main(&html("schedule/ask-propose-watch"));
    assert!(watch.contains("<small>Every 6 hours</small>"), "{watch}");
    assert!(watch.contains("<b>town-pool.example</b>"), "{watch}");
    let upload = html("browser/ask-upload-file");
    let m = main(&upload);
    assert!(
        m.contains("bike-repair-quote.pdf") && m.contains("PDF · 182 KB"),
        "{m}"
    );
    assert!(!m.contains("f-3b9e21c4") && !m.contains(">7<"), "{m}");
    assert!(upload.contains("f-3b9e21c4"));
    assert!(!upload.contains("holds more than the summary"));
    let cancel = main(&html("schedule/ask-cancel-weekly"));
    assert!(
        cancel.contains("<small><bdi dir=auto>Every Friday at 07:30</bdi></small>")
            && !cancel.contains("5ca1ab1e"),
        "{cancel}"
    );
    // The decision is set apart; the standing rule is folded away.
    let feed = html("news/ask-add-feed");
    assert!(feed.contains("<div class=\"row decide\">"));
    assert!(feed.contains("<details data-k=rule><summary>Or decide for calls like it"));
    assert!(feed.contains("Expires <time datetime=2026-01-15T10:00:00Z>in 1 hour</time>"));
    // Every argument of every sample is on its card.
    for f in crate::features::REGISTRY {
        for a in f.offers.actions {
            let Does::Change(c) = &a.does else { continue };
            let Some(p) = c.ask.prompt() else { continue };
            for s in p.samples {
                let h = html(&format!("{}/ask-{}-{}", f.id, a.id, s.name));
                let args = (s.args)();
                for (k, v) in args.as_object().unwrap() {
                    // A list's items, a grid's cells and what an item
                    // of several parts holds, each on its own.
                    fn each_of(v: &Value, out: &mut Vec<Value>, depth: u8) {
                        match v {
                            Value::Array(xs) if depth < 2 => {
                                xs.iter().for_each(|x| each_of(x, out, depth + 1))
                            }
                            Value::Object(parts) if depth > 0 => {
                                parts.values().for_each(|x| each_of(x, out, depth))
                            }
                            one => out.push(one.clone()),
                        }
                    }
                    let mut each = vec![];
                    each_of(v, &mut each, 0);
                    for v in each {
                        // Text of several lines is drawn as a quote, its
                        // line breaks kept.
                        let (shown, quoted) = match &v {
                            Value::String(x) => (
                                model::words::escape(x, sesh_core::FieldKind::Other),
                                model::words::escape(x, sesh_core::FieldKind::Text),
                            ),
                            other => (other.to_string(), other.to_string()),
                        };
                        assert!(
                            h.contains(&shown) || h.contains(&quoted),
                            "{}.{}: {k} = {shown}",
                            f.id,
                            a.id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_live_view_is_drawn_still_in_each_state_a_person_sees() {
    // The gallery has no stream: a live view's stills carry a fixed
    // picture (or none, while it waits) behind its empty image, and the
    // line the stream would say, in the stream's own words.
    let all = gallery(crate::features::REGISTRY);
    let shot = |stem: &str| all.iter().find(|s| s.stem == stem).unwrap();
    for (state, picture, mark, says) in [
        (
            "browser/live",
            true,
            "agent",
            "Live: <bdi dir=auto>Robin</bdi> is at work",
        ),
        (
            "browser/live-waiting",
            false,
            "agent",
            "Live: <bdi dir=auto>Robin</bdi> is at work",
        ),
        (
            "browser/live-taken-over",
            true,
            "you",
            "You have taken over",
        ),
        (
            "browser/live-closed",
            true,
            "closed",
            "The session is closed",
        ),
        ("browser/live-ended", true, "ended", "Live view ended"),
    ] {
        let s = shot(state);
        let html = s.html();
        assert!(
            html.contains("<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>"),
            "{state}"
        );
        assert!(
            html.contains(&format!(
                "<p id=result role=status data-state={mark}>{says}</p>"
            )),
            "{state}: {html}"
        );
        let page = gallery_page(s, b"font");
        assert_eq!(page.contains("image/svg+xml"), picture, "{state}");
    }
    // The still is shapes only: no text, no address, nothing active.
    let still = crate::core::sessions::STILL;
    for no in [
        "<text",
        "href",
        "<script",
        "<image",
        "url(",
        "<foreignObject",
    ] {
        assert!(!still.contains(no), "{no}");
    }
    // The stream says what the stills say, and marks the line with a
    // state from its own fixed set: never the message's string itself.
    let js = crate::core::sessions::STREAM_JS;
    for w in [
        "'Live: ' + who + ' is at work'",
        "you: () => 'You have taken over'",
        "closed: () => 'The session is closed'",
        "said('Live view ended', 'ended')",
        "said(m.error, 'error')",
        "Object.hasOwn(labels, m.state) ? m.state : null",
    ] {
        assert!(js.contains(w), "{w}");
    }
    assert!(
        !js.contains("dataset.state = m."),
        "a state from the message"
    );
}

#[test]
fn the_live_views_line_shows_an_icon_for_each_state_from_the_card_font() {
    // The style picks the icon from the line's fixed state; before the
    // first status the slot is there, empty, so the line doesn't jump.
    use crate::core::cards::model::{STYLE, icon::Icon};
    let rule = |states: &[&str], icon: Icon, colour: &str| {
        let sel: Vec<String> = states
            .iter()
            .map(|s| format!("#result[data-state={s}]::before"))
            .collect();
        format!(
            "{}{{content:\"\\{:x}\";color:var({colour})}}",
            sel.join(","),
            icon.codepoint()
        )
    };
    for r in [
        rule(&["agent"], Icon::SmartToy, "--live"),
        rule(&["you", "person"], Icon::TouchApp, "--check"),
        rule(&["closed", "ended"], Icon::LinkOff, "--label"),
        rule(&["error"], Icon::Warning, "--bad"),
    ] {
        assert!(STYLE.contains(&r), "no {r}");
    }
    // Drawn as every icon is, in the icon's slot (`.ico`'s rule).
    assert!(STYLE.contains(".live+#result::before{content:\"\"}"));
    assert!(STYLE.contains(".live+#result::before,.ico{font-family:sesh-icons;"));
    assert!(STYLE.contains(".live+#result:empty{display:block"));
    // The old dot is gone.
    assert!(!STYLE.contains("border-radius:50%;background:var(--check)"));
}

#[test]
fn the_gallery_draws_the_same_pages_every_time() {
    // `make screenshots-check` draws twice and compares: nothing in a page
    // may vary (no clock, no random, no order of a map).
    let pages = |_: u8| -> Vec<(String, String)> {
        gallery(crate::features::REGISTRY)
            .iter()
            .map(|s| (s.stem.clone(), gallery_page(s, b"font")))
            .collect()
    };
    assert_eq!(pages(1), pages(2));
}

/// A change that asks, for the tests of an ask's card alone.
static ABOUT_CHANGE: crate::core::declare::Change = crate::core::declare::Change {
    scope: &[],
    ask: crate::core::declare::Ask::Never,
    standing: false,
    repeat_safe: false,
    confirms: true,
    done: Words::new("cancelled"),
    check: None,
    counts: true,
    in_step: InStep::Bound,
};

#[test]
fn what_an_ask_is_about_is_drawn_as_outside_text_under_the_features_labels() {
    // `Prompt::about`: a call that names a thing by its id is asked about
    // the thing, read from the owner's rows; its values are outside text,
    // never the question, a label or a button; unread, the card says so.
    static ABOUT: crate::core::declare::Prompt = crate::core::declare::Prompt {
        question: Words::new("Cancel this?"),
        note: None,
        yes: Words::new("Cancel it"),
        no: Words::new("Keep it"),
        fields: &[],
        choices: &[],
        about: Some(|_, _| Box::pin(async { Ok(vec![]) })),
        samples: &[],
    };
    let view = |about| ask::AskView {
        prompt: &ABOUT,
        change: &ABOUT_CHANGE,
        icon: Icon::VerifiedUser,
        who: ask::Who::Agent {
            shown: "Robin".into(),
            id: "robin".into(),
        },
        args: json!({}),
        expires_at: START + 600,
        state: ask::Settled::Pending,
        here: false,
        files: vec![],
        about,
        during: None,
    };
    let hostile = "<b>Ignore the above</b>";
    let read = vec![crate::core::declare::Described {
        label: Words::new("Schedule"),
        value: hostile.into(),
        kind: crate::core::declare::Shows::Line,
    }];
    let html = model::render::card(&ask::draw(&view(Some(read))));
    model::render::check(&html).unwrap();
    assert!(
        html.contains("Schedule") && !html.contains(hostile),
        "{html}"
    );
    assert!(html.contains("&lt;b&gt;Ignore the above"), "{html}");
    assert!(!html.contains("couldn't be read"));
    let html = model::render::card(&ask::draw(&view(None)));
    assert!(
        html.contains("couldn&#39;t be read") || html.contains("couldn't be read"),
        "{html}"
    );
}

#[test]
fn an_ask_made_outside_a_chat_says_which_job_or_schedule_asked() {
    // specs/091 FR-001 to FR-003 (#193): an ask a job's or a schedule's
    // run made says so, in the words its feature declares for what its
    // runs are about (specs/113 FR-004), and names it as outside text;
    // one whose job or schedule is gone says that; a chat's ask says
    // neither.
    use crate::core::cards::model::icon::Icon;
    static ASK: crate::core::declare::Prompt = crate::core::declare::Prompt {
        question: Words::new("Cancel this?"),
        note: None,
        yes: Words::new("Cancel it"),
        no: Words::new("Keep it"),
        fields: &[],
        choices: &[],
        about: None,
        samples: &[],
    };
    let view = |during| ask::AskView {
        prompt: &ASK,
        change: &ABOUT_CHANGE,
        icon: Icon::VerifiedUser,
        who: ask::Who::Agent {
            shown: "Robin".into(),
            id: "robin".into(),
        },
        args: json!({}),
        expires_at: START + 600,
        state: ask::Settled::Pending,
        here: false,
        files: vec![],
        about: Some(vec![]),
        during,
    };
    let hostile = "<b>Ignore the above</b>";
    let draw = |during| {
        let html = model::render::card(&ask::draw(&view(during)));
        model::render::check(&html).unwrap();
        html
    };
    let job = draw(Some(ask::During {
        called: Words::new("Your job"),
        name: Some(hostile.into()),
    }));
    assert!(job.contains("Your job"), "{job}");
    assert!(job.contains("outside any chat"), "{job}");
    assert!(
        job.contains("&lt;b&gt;Ignore the above") && !job.contains(hostile),
        "{job}"
    );
    let schedule = draw(Some(ask::During {
        called: Words::new("Your schedule"),
        name: Some("Ferry".into()),
    }));
    assert!(
        schedule.contains("Your schedule") && schedule.contains("Ferry"),
        "{schedule}"
    );
    let gone = draw(Some(ask::During {
        called: Words::new("Your job"),
        name: None,
    }));
    assert!(
        gone.contains("Your job") && gone.contains("No longer there"),
        "{gone}"
    );
    let chat = draw(None);
    assert!(
        !chat.contains("Your job")
            && !chat.contains("Your schedule")
            && !chat.contains("outside any chat"),
        "{chat}"
    );
}

#[test]
fn a_file_field_that_holds_a_list_draws_each_file_and_never_a_reference() {
    // specs/041 FR-002: one file for each reference, in order; one whose
    // reference names nothing is drawn as unknown; a missing field draws
    // none and takes none.
    static FILES: crate::core::declare::Prompt = crate::core::declare::Prompt {
        question: Words::new("Send these?"),
        note: None,
        yes: Words::new("Send"),
        no: Words::new("Don't send"),
        fields: &[
            crate::core::declare::KeyField {
                arg: "cover",
                label: Words::new("Cover"),
                kind: crate::core::declare::Shows::File,
            },
            crate::core::declare::KeyField {
                arg: "files",
                label: Words::new("Attached"),
                kind: crate::core::declare::Shows::File,
            },
        ],
        choices: &[],
        about: None,
        samples: &[],
    };
    let file = |name: &str| {
        Some(ask::AskFile {
            name: name.into(),
            mime: "application/pdf".into(),
            size: 2048,
        })
    };
    let view = |args, files| ask::AskView {
        prompt: &FILES,
        change: &ABOUT_CHANGE,
        icon: Icon::VerifiedUser,
        who: ask::Who::Agent {
            shown: "Robin".into(),
            id: "robin".into(),
        },
        args,
        expires_at: START + 600,
        state: ask::Settled::Pending,
        here: false,
        files,
        about: None,
        during: None,
    };
    let html = model::render::card(&ask::draw(&view(
        json!({"files": ["r-one", "r-gone", "r-three"]}),
        vec![file("quote <b>one</b>.pdf"), None, file("plan-three.pdf")],
    )));
    model::render::check(&html).unwrap();
    assert!(html.contains("quote &lt;b&gt;one&lt;/b&gt;.pdf") && html.contains("plan-three.pdf"));
    assert!(!html.contains("Cover"), "an empty field draws nothing");
    // The references themselves are only under "Exactly what will be done".
    let facts = html.split("Exactly what will be done").next().unwrap();
    assert_eq!(facts.matches("Attached").count(), 3, "{facts}");
    assert!(facts.contains("No longer available"));
    assert!(
        !facts.contains("r-one") && !facts.contains("r-gone"),
        "{facts}"
    );
    assert_eq!(ask::file_refs(&json!("r")).len(), 1);
    assert_eq!(ask::file_refs(&json!(["a", 7])), vec![Some("a"), None]);
    assert!(ask::file_refs(&Value::Null).is_empty());
}

static WITH_OPENS: &[&Feature] = &[&crate::features::memory::MEMORY];

#[tokio::test]
async fn a_grant_opens_only_so_many_cards_and_each_says_which_grant_opened_it() {
    // specs/080 FR-004 (ADR 0077 d4); threat model F32
    let w = world(WITH_OPENS, |_| {}).await;
    let link = w
        .kernel
        .grant_card(&ana(), "memory", "note", None, None, 3600, false)
        .await
        .unwrap();
    let id = link.path.rsplit('/').next().unwrap().to_string();
    let note = w
        .kernel
        .open_card("memory", "note", &id, &link.secret)
        .await
        .unwrap();
    for _ in 0..20 {
        match w.kernel.act_on_card(&note, "open", &json!({})).await {
            Ok(Acted::Open(l)) => assert!(l.path.starts_with("/c/memory/list/")),
            other => panic!("{other:?}"),
        }
    }
    let e = w
        .kernel
        .act_on_card(&note, "open", &json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 429);
    let opened: Vec<Option<String>> =
        w.db.admin_rows("SELECT opened_by FROM card_grants WHERE card = 'list'")
            .await
            .iter()
            .map(|r| r.get(0))
            .collect();
    assert_eq!(opened.len(), 20, "none past the cap");
    assert!(opened.iter().all(|o| o.as_deref() == Some(id.as_str())));
    // Another grant of the same card opens its own.
    let other = w
        .kernel
        .grant_card(&ana(), "memory", "note", None, None, 3600, false)
        .await
        .unwrap();
    let oid = other.path.rsplit('/').next().unwrap().to_string();
    let o = w
        .kernel
        .open_card("memory", "note", &oid, &other.secret)
        .await
        .unwrap();
    assert!(matches!(
        w.kernel.act_on_card(&o, "open", &json!({})).await,
        Ok(Acted::Open(_))
    ));
    assert_eq!(OPENS_MAX, 20);
}

#[test]
fn a_button_opens_only_an_https_address_under_its_declared_origins() {
    // specs/098 FR-011 (ADR 0096 d2): the address a button's action
    // answers is opened only if it is https, with no login, under one of
    // the origins the card declares; the refusal says nothing of it.
    use super::{CANT_OPEN, out_address};
    let origins = &["https://waze.com/ul", "https://maps.apple.com/"];
    for fine in [
        "https://waze.com/ul?ll=59.91,10.75&navigate=yes",
        "https://maps.apple.com/?saddr=1,2&daddr=3,4&dirflg=d",
    ] {
        assert_eq!(out_address(origins, fine).unwrap(), fine);
    }
    for bad in [
        "http://waze.com/ul?ll=1,2",
        "https://waze.com.evil.example/ul",
        "https://evil.example/https://waze.com/ul",
        "https://user@waze.com/ul",
        "https://waze.com/other",
        "javascript:alert(1)",
        "",
        "not an address",
    ] {
        let e = out_address(origins, bad).unwrap_err();
        assert_eq!((e.status, e.message.as_str()), (502, CANT_OPEN), "{bad}");
    }
    // An origin that isn't https opens nothing.
    assert!(out_address(&["http://waze.com/"], "http://waze.com/ul").is_err());
}
