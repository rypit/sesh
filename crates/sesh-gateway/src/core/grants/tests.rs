//! A person's grant, end to end against a fake authority (specs/039
//! FR-001 to FR-008; contracts/grant.md).

use crate::core::credentials::client_key;
use crate::core::cx::Owner;
use crate::core::effects::DeliveryKind;
use crate::core::grants::Back;
use crate::core::kernel::Refused;
use crate::core::testing::linked::{
    APART, APART_AUTHORITY, AUTHORITY, LINKED, Linked, OTHER, linked, linked_many,
};
use crate::core::testing::world::{ADMIN, Pressed, TestCard};
use serde_json::json;

const SECRETS: &[&str] = &[
    "cs-secret-1",
    "rt-1",
    "rt-2",
    "rt-rotating",
    "at-1",
    "at-2",
    "good-code",
];

async fn peek(l: &Linked, agent: &str, n: i64) -> serde_json::Value {
    l.w.kernel
        .act(
            &l.w.agent(agent, n),
            "linked_thing",
            "peek",
            json!({"q": "x"}),
        )
        .await
        .expect("answered")
        .result
}

/// The connect card `agent`'s run `n` was given.
async fn card(l: &Linked, owner: &str, agent: &str, run: i64) -> TestCard {
    let d =
        l.w.kernel
            .deliveries(&Owner(owner.into()), crate::core::cx::RunId(run))
            .await
            .into_iter()
            .find(|d| d.kind == DeliveryKind::Connect)
            .expect("a connect card on the run");
    assert_eq!(
        (d.feature.as_str(), d.key.as_str()),
        ("linked_thing", "linked_thing")
    );
    l.w.delivered(owner, agent, &d).await.expect("its address")
}

/// Presses Connect and follows the window to the authority: the state,
/// and the cookie the window was given.
async fn begin(l: &Linked, c: &TestCard) -> (String, String) {
    let Pressed::Left(path) = l.w.press(c, "connect", json!({})).await.unwrap() else {
        panic!("a window")
    };
    let nonce = path
        .strip_prefix("/grant/go/")
        .expect("the gateway's own address");
    let went = l.w.kernel.grant_go(nonce).await.expect("good once");
    assert!(l.w.kernel.grant_go(nonce).await.is_none(), "only once");
    let to = went.to;
    let u = url::Url::parse(&to).unwrap();
    assert!(to.starts_with(&format!("{}/authorize?", l.authority.url)));
    let q = |k: &str| {
        u.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    assert_eq!(q("client_id"), "cid-1");
    assert_eq!(q("redirect_uri"), "https://sesh.example/grant/back");
    // Which account consents is asked too, hinting the person's own
    // (threat model F31).
    assert_eq!(q("scope"), "s.read s.write openid email");
    assert_eq!(q("login_hint"), "ana@example.org");
    assert_eq!(q("code_challenge_method"), "S256");
    assert_eq!(q("access_type"), "offline");
    assert!(!to.contains("cs-secret-1") && !to.contains(&went.binder));
    (q("state"), went.binder)
}

#[tokio::test]
async fn with_no_grant_an_agent_is_answered_and_the_person_asked_to_connect() {
    // FR-001, FR-002: no grant gives the connect card and a note; nothing
    // is sent anywhere; anyone but an agent is refused.
    let l = linked().await;
    let r = peek(&l, "a1", 1).await;
    assert_eq!(r["connected"], false);
    assert!(r["note"].as_str().unwrap().contains("connect"));
    card(&l, "ana", "a1", 1).await;
    assert!(l.service.seen().is_empty() && l.authority.seen().is_empty());
    let row = l.w.db.audit_rows().await.pop().unwrap();
    assert_eq!(row["outcome"], "asked");
    let entries =
        l.w.db
            .admin_rows("SELECT outcome FROM run_entries WHERE run = 1")
            .await;
    assert_eq!(entries[0].get::<_, String>("outcome"), "asked");
    // A second call in the run adds no second card.
    peek(&l, "a1", 1).await;
    let n =
        l.w.kernel
            .deliveries(&Owner("ana".into()), crate::core::cx::RunId(1))
            .await
            .len();
    assert_eq!(n, 1);
    let op = l.w.kernel.operator(ADMIN, "ana").await.unwrap();
    // The operator's command is answered with the card's page to hand
    // the person: only they connect.
    let o =
        l.w.kernel
            .act(&op, "linked_thing", "peek", json!({"q": "x"}))
            .await
            .unwrap();
    assert_eq!(o.result["connected"], false);
    assert!(
        o.result["note"]
            .as_str()
            .unwrap()
            .starts_with("Not connected")
    );
    assert!(matches!(
        o.effects.as_slice(),
        [crate::core::cx::Effect::NeedGrant]
    ));
    assert!(l.service.seen().is_empty());
    // `sesh card linked_thing connect ana`: the same card as her page.
    let page =
        l.w.kernel
            .issue_card(&op, "linked_thing", "connect", None)
            .await
            .unwrap();
    assert!(page.path.starts_with("/p/core/connect/") && !page.secret.is_empty());
    let agent = l.w.agent("a1", 1);
    assert!(
        l.w.kernel
            .issue_card(&agent, "linked_thing", "connect", None)
            .await
            .is_err()
    );
    let o =
        l.w.kernel
            .act(&op, "linked_thing", "status", json!({}))
            .await
            .unwrap();
    assert_eq!(o.result, json!({"client": false, "connected": false}));
}

#[tokio::test]
async fn the_card_takes_a_client_once_and_a_consent_stores_the_grant() {
    // FR-003 to FR-006, SC-003
    let l = linked().await;
    peek(&l, "a1", 1).await;
    let c = card(&l, "ana", "a1", 1).await;
    let html = l.w.draw(&c).await.unwrap();
    assert!(html.contains("Connect Linked Thing") && html.contains("Client secret"));
    assert!(html.contains("type=password"));
    // Each button belongs to one state.
    for early in ["connect", "forget", "disconnect"] {
        assert_eq!(
            l.w.press(&c, early, json!({})).await.unwrap_err().status,
            409
        );
    }
    for bad in [
        json!({}),
        json!({"client_id": "cid-1"}),
        json!({"client_id": "cid 1", "client_secret": "cs-secret-1"}),
        json!({"client_id": "cid-1", "client_secret": "x".repeat(301)}),
    ] {
        assert_eq!(l.w.press(&c, "save", bad).await.unwrap_err().status, 400);
    }
    assert!(l.w.store.all().is_empty(), "nothing stored yet");
    let sent = json!({"client_id": "cid-1", "client_secret": "cs-secret-1"});
    let Pressed::Said(said) = l.w.press(&c, "save", sent.clone()).await.unwrap() else {
        panic!("words")
    };
    assert_eq!(said, "Saved.");
    assert_eq!(l.w.press(&c, "save", sent).await.unwrap_err().status, 409);
    let (client_at, token_at) = Linked::keys("ana");
    // specs/042 FR-001: the client's place is the authority's and the
    // person's, never a feature's, and no feature's credential's.
    assert!(client_at.starts_with("GRANT__CLIENT__LINKED_AUTHORITY__G"));
    assert!(!client_at.contains("ana") && !client_at.contains("THING"));
    assert!(token_at.starts_with("LINKED_THING__ACCOUNT__G"));
    assert_ne!(client_at, token_at);
    assert!(l.stored(&client_at).is_some() && l.stored(&token_at).is_none());
    let html = l.w.draw(&c).await.unwrap();
    assert!(html.contains("data-leave=/grant/go/") && !html.contains("cs-secret-1"));
    assert!(!html.contains("cid-1"), "nothing typed is echoed");

    let (state, binder) = begin(&l, &c).await;
    let Back::Connected(service) =
        l.w.kernel
            .grant_back(&state, Some("good-code"), Some(&binder))
            .await
    else {
        panic!("connected")
    };
    assert_eq!(service.text(), "Linked Thing");
    assert_eq!(l.stored(&token_at).as_deref(), Some("rt-1"));
    let exchange = l.authority.last();
    assert_eq!(exchange.path, "/token");
    assert_eq!(
        exchange.field("redirect_uri").as_deref(),
        Some("https://sesh.example/grant/back")
    );
    assert!(
        exchange
            .field("code_verifier")
            .is_some_and(|v| v.len() >= 43)
    );
    assert!(
        l.w.draw(&c)
            .await
            .unwrap()
            .contains("Linked Thing is connected")
    );

    // The agent is told, and its next call goes out with the access token.
    let o =
        l.w.kernel
            .act(
                &l.w.agent("a1", 1),
                "linked_thing",
                "peek",
                json!({"q": "now"}),
            )
            .await
            .unwrap();
    assert_eq!(o.result, json!({"tool": "peek_tool", "q": "now"}));
    assert!(
        o.notices
            .iter()
            .any(|n| n.text().starts_with("Your owner connected Linked Thing")),
        "{:?}",
        o.notices
    );
    let call = l.service.last();
    assert_eq!(call.bearer.as_deref(), Some("at-1"));
    assert_eq!(call.path, "/mcp/v1");
    assert_eq!(call.header("mcp-protocol-version"), Some("2026-07-28"));
    assert!(call.header("accept").unwrap().contains("text/event-stream"));
    // specs/044 FR-001, FR-002: the headers repeat the body.
    assert_eq!(call.header("mcp-method"), Some("tools/call"));
    assert_eq!(call.header("mcp-name"), Some("peek_tool"));
    let body = call.json();
    assert_eq!(body["method"], "tools/call");
    assert_eq!(
        body["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"],
        json!({"elicitation": {"form": {}}})
    );
    assert_eq!(
        body["params"]["_meta"]["io.modelcontextprotocol/clientInfo"]["name"],
        "sesh"
    );
    assert!(body["params"].get("requestState").is_none());
    // The exchange's access token served it: no refresh was needed.
    assert_eq!(l.authority.seen().len(), 1);

    // No value anywhere it could be read.
    let everything = format!("{} {o:?} {html}", l.everything().await);
    for s in SECRETS {
        assert!(!everything.contains(s), "{s} leaked");
    }
    assert!(!everything.contains(&state));
}

#[tokio::test]
async fn a_bad_state_or_a_lesser_consent_stores_nothing() {
    // FR-004, FR-005
    let l = linked().await;
    peek(&l, "a1", 1).await;
    let c = card(&l, "ana", "a1", 1).await;
    l.w.press(
        &c,
        "save",
        json!({"client_id": "cid-1", "client_secret": "cs-secret-1"}),
    )
    .await
    .unwrap();
    let (_, token_at) = Linked::keys("ana");
    let not = |b: Back| match b {
        Back::Not(why) => why,
        Back::Connected(_) => panic!("nothing should connect"),
    };
    // Unknown.
    not(l
        .w
        .kernel
        .grant_back("no-such-state", Some("good-code"), None)
        .await);
    // No code: the person said no.
    let (state, binder) = begin(&l, &c).await;
    assert!(not(l.w.kernel.grant_back(&state, None, Some(&binder)).await).contains("not finished"));
    // Used: that state is gone whatever came of it.
    assert!(
        not(l
            .w
            .kernel
            .grant_back(&state, Some("good-code"), Some(&binder))
            .await)
        .contains("lapsed")
    );
    // Lapsed.
    let (state, binder) = begin(&l, &c).await;
    l.w.clock
        .set(l.w.clock.now() + crate::core::grants::CONSENT_SECS + 1);
    assert!(
        not(l
            .w
            .kernel
            .grant_back(&state, Some("good-code"), Some(&binder))
            .await)
        .contains("lapsed")
    );
    // Fewer scopes than declared; no refresh token; a code the authority
    // refuses.
    for (code, says) in [
        ("narrow-code", "not everything"),
        ("norefresh-code", "no lasting grant"),
        ("bad-code", "refused"),
    ] {
        let (state, binder) = begin(&l, &c).await;
        let why = not(l
            .w
            .kernel
            .grant_back(&state, Some(code), Some(&binder))
            .await);
        assert!(why.contains(says), "{code}: {why}");
    }
    // Threat model F31: the code came back in another browser (no
    // cookie, or another's), or another account consented.
    for cookie in [None, Some("0".repeat(48))] {
        let (state, _) = begin(&l, &c).await;
        let why = not(l
            .w
            .kernel
            .grant_back(&state, Some("good-code"), cookie.as_deref())
            .await);
        assert!(why.contains("another browser"), "{why}");
    }
    let (state, binder) = begin(&l, &c).await;
    let why = not(l
        .w
        .kernel
        .grant_back(&state, Some("stranger-code"), Some(&binder))
        .await);
    assert!(why.contains("account other than your own"), "{why}");
    // A person sesh has no address for can't connect.
    let (state, binder) = begin(&l, &c).await;
    l.w.dir
        .change(|_, u| u.users.iter_mut().for_each(|x| x.email = None));
    let why = not(l
        .w
        .kernel
        .grant_back(&state, Some("good-code"), Some(&binder))
        .await);
    assert!(why.contains("no email address"), "{why}");
    l.w.dir.change(|_, u| {
        u.users
            .iter_mut()
            .for_each(|x| x.email = Some(format!("{}@example.org", x.name)))
    });
    assert!(l.stored(&token_at).is_none());
    assert_eq!(peek(&l, "a1", 2).await["connected"], false);
    // A person removed meanwhile: nothing.
    let (state, binder) = begin(&l, &c).await;
    l.w.dir.change(|a, u| {
        a.agents.retain(|x| x.owner != "ana");
        u.users.retain(|x| x.name != "ana");
    });
    not(l
        .w
        .kernel
        .grant_back(&state, Some("good-code"), Some(&binder))
        .await);
    assert!(l.stored(&token_at).is_none());
    let audit = json!(l.w.db.audit_rows().await).to_string();
    assert!(audit.contains("grant: not connected: fewer scopes were granted than declared"));
}

#[tokio::test]
async fn one_refresh_serves_calls_at_once_and_a_rotated_token_replaces_the_old() {
    // FR-006, FR-007
    let l = linked().await;
    l.connect("ana", "rt-rotating");
    let (_, token_at) = Linked::keys("ana");
    let (a, b) = tokio::join!(peek(&l, "a1", 1), peek(&l, "a1", 2));
    assert_eq!(a["tool"], "peek_tool");
    assert_eq!(b["tool"], "peek_tool");
    assert_eq!(l.authority.seen().len(), 1, "one refresh for both");
    assert_eq!(l.stored(&token_at).as_deref(), Some("rt-2"));
    // Until it is about to lapse, the token in memory serves.
    l.w.clock.set(l.w.clock.now() + 3000);
    peek(&l, "a1", 3).await;
    assert_eq!(l.authority.seen().len(), 1);
    l.w.clock.set(l.w.clock.now() + 600);
    peek(&l, "a1", 3).await;
    assert_eq!(l.authority.seen().len(), 2);
    assert_eq!(
        l.authority.last().field("refresh_token").as_deref(),
        Some("rt-2")
    );
    assert_eq!(l.service.last().bearer.as_deref(), Some("at-2"));
    // The authority says the grant is gone: forgotten, and asked again.
    l.w.store.set(&token_at, "rt-dead");
    l.w.clock.set(l.w.clock.now() + 4000);
    assert_eq!(peek(&l, "a1", 4).await["connected"], false);
    assert!(l.stored(&token_at).is_none());
    // A client the authority refuses, and an authority that is down.
    let (client_at, _) = Linked::keys("ana");
    l.connect("ana", "rt-1");
    l.w.store.set(
        &client_at,
        &json!({"id": "cid-1", "secret": "wrong"}).to_string(),
    );
    let e =
        l.w.kernel
            .act(
                &l.w.agent("a1", 5),
                "linked_thing",
                "peek",
                json!({"q": "x"}),
            )
            .await
            .unwrap_err();
    assert_eq!(e.status, 502);
    assert!(e.message.contains("refused the client"), "{}", e.message);
    assert!(l.stored(&l_token()).is_some(), "the grant is kept");
    fn l_token() -> String {
        Linked::keys("ana").1
    }
}

#[tokio::test]
async fn a_grant_is_one_persons_and_disconnecting_revokes_and_forgets_it() {
    // FR-008, SC-002
    let l = linked().await;
    l.connect("ana", "rt-1");
    assert_eq!(peek(&l, "a1", 1).await["tool"], "peek_tool");
    let sent = l.service.seen().len();
    // Ben's agent has no grant: ana's is never used for him.
    assert_eq!(peek(&l, "b1", 1).await["connected"], false);
    assert_eq!(l.service.seen().len(), sent);
    let bens = card(&l, "ben", "b1", 201).await;
    assert!(l.w.draw(&bens).await.unwrap().contains("Client id"));
    assert_eq!(
        l.w.press(&bens, "disconnect", json!({}))
            .await
            .unwrap_err()
            .status,
        409
    );
    // Ana's card, issued as the operator's `sesh card` would.
    let c =
        l.w.kernel
            .connect_link(&Owner("ana".into()), "linked_thing", None)
            .await
            .map(|link| TestCard::of(&link).unwrap())
            .unwrap();
    assert!(l.w.draw(&l.w.forged(&c)).await.is_err());
    let (client_at, token_at) = Linked::keys("ana");
    let Pressed::Said(said) = l.w.press(&c, "disconnect", json!({})).await.unwrap() else {
        panic!("words")
    };
    assert_eq!(said, "Disconnected.");
    let revoke = l.authority.last();
    assert_eq!(
        (revoke.path.as_str(), revoke.field("token").as_deref()),
        ("/revoke", Some("rt-1"))
    );
    assert!(l.stored(&token_at).is_none() && l.stored(&client_at).is_some());
    // The access token in memory went with it.
    assert_eq!(peek(&l, "a1", 2).await["connected"], false);
    l.w.press(&c, "forget", json!({})).await.unwrap();
    assert!(l.stored(&client_at).is_none());
    let audit = json!(l.w.db.audit_rows().await).to_string();
    assert!(audit.contains("connect card: disconnect done") && !audit.contains("rt-1"));
}

/// `owner`'s connect card for `feature`, as `sesh card` issues it.
async fn card_of(l: &Linked, owner: &str, feature: &str) -> TestCard {
    l.w.kernel
        .connect_link(&Owner(owner.into()), feature, None)
        .await
        .map(|link| TestCard::of(&link).unwrap())
        .unwrap()
}

#[tokio::test]
async fn a_client_is_typed_once_for_every_feature_at_its_authority() {
    // specs/042 FR-001 to FR-003, SC-001, SC-002
    let l = linked_many().await;
    let first = card_of(&l, "ana", "linked_thing").await;
    assert!(l.w.draw(&first).await.unwrap().contains("Client id"));
    let sent = json!({"client_id": "cid-1", "client_secret": "cs-secret-1"});
    l.w.press(&first, "save", sent.clone()).await.unwrap();

    // Another feature at the same authority: no form, only Connect.
    let other = card_of(&l, "ana", "linked_other").await;
    let html = l.w.draw(&other).await.unwrap();
    assert!(html.contains("Connect Linked Other") && html.contains("data-leave=/grant/go/"));
    assert!(!html.contains("Client id") && !html.contains("cs-secret-1"));
    assert_eq!(
        l.w.press(&other, "save", sent.clone())
            .await
            .unwrap_err()
            .status,
        409,
        "there is nothing to type twice"
    );
    assert_eq!(
        l.w.store.all().len(),
        1,
        "one client, whichever card it was typed on"
    );
    // Not another person's, and not another authority's.
    let bens = card_of(&l, "ben", "linked_other").await;
    assert!(l.w.draw(&bens).await.unwrap().contains("Client id"));
    let apart = card_of(&l, "ana", "apart_thing").await;
    assert!(l.w.draw(&apart).await.unwrap().contains("Client id"));
    assert_ne!(
        client_key(&AUTHORITY, "ana"),
        client_key(&APART_AUTHORITY, "ana")
    );
    assert_ne!(client_key(&AUTHORITY, "ana"), client_key(&AUTHORITY, "ben"));

    // Its consent is its own: the one client, its own scopes, its own
    // grant, and nothing for the feature the client was typed on.
    let Pressed::Left(path) = l.w.press(&other, "connect", json!({})).await.unwrap() else {
        panic!("a window")
    };
    let went =
        l.w.kernel
            .grant_go(path.strip_prefix("/grant/go/").unwrap())
            .await
            .unwrap();
    let u = url::Url::parse(&went.to).unwrap();
    let q = |k: &str| {
        u.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    assert_eq!(
        (q("client_id").as_str(), q("scope").as_str()),
        ("cid-1", "s.read openid email")
    );
    let Back::Connected(service) =
        l.w.kernel
            .grant_back(&q("state"), Some("good-code"), Some(&went.binder))
            .await
    else {
        panic!("connected")
    };
    assert_eq!(service.text(), "Linked Other");
    assert!(l.stored(&Linked::token_of(&OTHER, "ana")).is_some());
    assert!(l.stored(&Linked::token_of(&LINKED, "ana")).is_none());
    assert!(l.stored(&Linked::token_of(&APART, "ana")).is_none());
    assert_eq!(peek(&l, "a1", 1).await["connected"], false);
    assert!(
        l.service.seen().is_empty(),
        "connecting one connects no other"
    );
    assert!(
        l.w.draw(&first)
            .await
            .unwrap()
            .contains("data-leave=/grant/go/")
    );
    assert!(l.w.draw(&other).await.unwrap().contains("is connected"));
    let everything = l.everything().await;
    assert!(!everything.contains("cs-secret-1") && !everything.contains("rt-1"));
}

#[tokio::test]
async fn forgetting_the_client_disconnects_everything_connected_with_it() {
    // specs/042 FR-004, SC-003
    let l = linked_many().await;
    let (client_at, thing_at) = Linked::keys("ana");
    let other_at = Linked::token_of(&OTHER, "ana");
    let apart_at = Linked::token_of(&APART, "ana");
    l.connect("ana", "rt-1");
    l.w.store.set(&other_at, "rt-2");
    l.w.store.set(&apart_at, "rt-apart");
    l.connect("ben", "rt-1");

    // Disconnect is one feature's: the other and the client stay.
    let other = card_of(&l, "ana", "linked_other").await;
    l.w.press(&other, "disconnect", json!({})).await.unwrap();
    assert!(l.stored(&other_at).is_none());
    assert!(l.stored(&thing_at).is_some() && l.stored(&client_at).is_some());
    assert_eq!(peek(&l, "a1", 1).await["tool"], "peek_tool");

    // The card that now offers Forget says what it does.
    let html = l.w.draw(&other).await.unwrap();
    assert!(
        html.contains("Everything you connected with it is disconnected"),
        "{html}"
    );
    let revoked = |l: &Linked| {
        l.authority
            .seen()
            .iter()
            .filter(|a| a.path == "/revoke")
            .filter_map(|a| a.field("token"))
            .collect::<Vec<_>>()
    };
    let before = revoked(&l).len();
    let Pressed::Said(said) = l.w.press(&other, "forget", json!({})).await.unwrap() else {
        panic!("words")
    };
    assert_eq!(said, "Forgotten.");
    assert_eq!(revoked(&l)[before..], ["rt-1".to_string()]);
    assert!(l.stored(&thing_at).is_none() && l.stored(&client_at).is_none());
    // The access token in memory went too: nothing runs until she
    // connects again.
    assert_eq!(peek(&l, "a1", 2).await["connected"], false);
    // Another authority's grant and another person's are untouched.
    assert_eq!(l.stored(&apart_at).as_deref(), Some("rt-apart"));
    let (bens_client, bens_token) = Linked::keys("ben");
    assert!(l.stored(&bens_client).is_some() && l.stored(&bens_token).is_some());
    // Each feature's forgetting is audited by owner and feature, no value.
    let rows = l.w.db.audit_rows().await;
    let forgot = |feature: &str| {
        rows.iter().any(|r| {
            let r = json!(r);
            r["owner"] == "ana"
                && r["feature"] == feature
                && r["outcome"] == "allowed"
                && r["reason"].as_str().is_some_and(|w| w.contains("forget"))
        })
    };
    assert!(forgot("linked_thing") && forgot("linked_other"));
    assert!(!forgot("apart_thing"));
    let audit = json!(rows).to_string();
    assert!(!audit.contains("rt-1") && !audit.contains("cs-secret-1"));
}

async fn fetch(l: &Linked, agent: &str, q: &str) -> Result<serde_json::Value, Refused> {
    l.w.kernel
        .act(
            &l.w.agent(agent, 1),
            "linked_thing",
            "fetch",
            json!({"q": q}),
        )
        .await
        .map(|o| o.result)
}

#[tokio::test]
async fn a_plain_request_carries_the_grant_and_its_refusals_are_fixed_words() {
    // specs/043 FR-001: `cx.rest`.
    let l = linked().await;
    // No grant: the connect card, and nothing sent.
    assert_eq!(fetch(&l, "a1", "x").await.unwrap()["connected"], false);
    assert!(l.service.seen().is_empty());
    l.connect("ana", "rt-1");
    let r = fetch(&l, "a1", "a b&c=d").await.unwrap();
    assert_eq!(r["status"], 200);
    assert_eq!(
        r["said"],
        json!({"q": "a b&c=d", "mask": "a,b", "method": "PATCH", "body": {"q": "a b&c=d"}})
    );
    let sent = l.service.last();
    assert_eq!(sent.path, "/v1/things/t1:change");
    assert_eq!(sent.bearer.as_deref(), Some("at-1"));
    assert_eq!(sent.query.len(), 2, "a value is never another parameter");
    // What the feature reads itself.
    for status in ["400", "404", "409"] {
        let r = fetch(&l, "a1", status).await.unwrap();
        assert_eq!(r["status"].to_string(), status);
    }
    // What the core says, in its own words.
    for (status, words) in [
        ("403", "isn't permitted"),
        ("429", "too much was asked"),
        ("503", "could not do that"),
    ] {
        let e = fetch(&l, "a1", status).await.unwrap_err();
        assert_eq!(e.status, 502);
        assert!(e.message.contains(words), "{}", e.message);
        assert!(!e.message.contains("IGNORE"));
    }
    // A refused token is dropped: the next call gets another.
    assert_eq!(l.authority.seen().len(), 1);
    let e = fetch(&l, "a1", "401").await.unwrap_err();
    assert!(e.message.contains("did not accept"), "{}", e.message);
    fetch(&l, "a1", "x").await.unwrap();
    assert_eq!(l.authority.seen().len(), 2);
    assert_eq!(l.service.last().bearer.as_deref(), Some("at-2"));
    // Another person's agent has no grant to send.
    assert_eq!(fetch(&l, "b1", "x").await.unwrap()["connected"], false);
    let all = l.everything().await;
    for secret in SECRETS {
        assert!(!all.contains(secret), "{secret}");
    }
}
