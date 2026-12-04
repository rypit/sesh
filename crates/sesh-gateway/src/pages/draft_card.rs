//! The draft card (specs/035 US3, FR-019a, research R9): a mail draft
//! the agent made in the owner's chat turn, read from Gmail as its
//! owner whenever the card loads, in a frame in the chat. Its Send is
//! the person's own approval of `mail.send` for exactly that draft: the
//! digest of what they were shown must match the draft as it is now;
//! the row an approved `mail.send` writes is written first, and nothing
//! is sent without it; the stored draft is sent once. Discard is
//! recorded first, then deletes the draft. No recipient, subject or
//! body goes into the audit log, a log or a notification.

use super::card::words::{Line, Outside, Time, TimeStyle, Words};
use super::card::{Action, Block, Card, CardKind, FieldValue as Shown, Style, Target};
use super::card_grants::{DraftEnd, DraftGrant, Taken};
use super::*;
use crate::connectors::google::{Draft, draft_delete, draft_get, draft_send};

/// The most characters of an address line or a subject a card shows.
const LINE_MAX: usize = 2000;
/// The most characters of a body a card shows (as `mail.read`).
const BODY_MAX: usize = 20_000;

/// The card's address for `owner`'s draft `draft`, made by `agent`: a
/// new grant bound to all three, its secret in the fragment.
pub fn draft_card(gw: &Gateway, owner: &str, agent: &str, draft: &str) -> String {
    let (grant, secret) = gw.card_grants.issue_draft(owner, agent, draft);
    card::address(
        &gw.settings.approvals_base_url,
        CardKind::Draft,
        &grant,
        &secret,
    )
}

fn send() -> Action {
    Action {
        verb: "send",
        label: Words::new("Send"),
        style: Style::Main,
        target: Target::Post {
            path: "act",
            collect: &[],
        },
    }
}

fn discard() -> Action {
    Action {
        verb: "discard",
        label: Words::new("Discard"),
        style: Style::Danger {
            ask: Words::new("Discard this draft?"),
            go: Words::new("Discard"),
            keep: Words::new("Keep"),
        },
        target: Target::Post {
            path: "act",
            collect: &[],
        },
    }
}

/// The draft as it is now, with Send and Discard; `changed` when it
/// changed since the person last saw it. Every field is outside text.
pub(crate) fn shown_card(d: &Draft, changed: bool, issued_at: u64) -> Card {
    let mut c =
        Card::new(CardKind::Draft, "Mail").with(Block::Heading(Line::from("A draft to send")));
    if changed {
        c = c.with(Block::Warn(Words::new(
            "This draft changed since you saw it. Nothing was sent: read it again before you send it.",
        )));
    }
    let mut fields = vec![(
        Words::new("To"),
        Shown::Outside(Outside::address(&d.to, LINE_MAX)),
    )];
    if !d.cc.trim().is_empty() {
        fields.push((
            Words::new("Cc"),
            Shown::Outside(Outside::address(&d.cc, LINE_MAX)),
        ));
    }
    fields.push((
        Words::new("Subject"),
        Shown::Outside(Outside::new(&d.subject, LINE_MAX)),
    ));
    c.with(Block::Fields(fields))
        .with(Block::Quote(Outside::lines(&d.body, BODY_MAX)))
        .with(Block::Note(Line::from(
            "Send sends exactly this from your Gmail; it is your yes to this mail.",
        )))
        .with(Block::Buttons {
            actions: vec![send(), discard()],
            expires: Some(Time::new(
                (issued_at + card_grants::HELD.as_secs()) as i64,
                TimeStyle::DateTime,
            )),
        })
}

/// A card that has ended: sent, discarded or not sent.
pub(crate) fn ended_card(end: DraftEnd) -> Card {
    let (title, note) = match end {
        DraftEnd::Sent => ("Sent", "This draft was sent from your Gmail."),
        DraftEnd::Discarded => ("Discarded", "This draft was discarded."),
        DraftEnd::Failed => (
            "Not sent",
            "Sending it failed, and it won't be tried again from this card. Ask your agent to draft it again.",
        ),
    };
    Card::new(CardKind::Draft, "Mail")
        .with(Block::Heading(Line::from(title)))
        .with(Block::Note(Line::from(note)))
}

/// The draft isn't in the person's Gmail (deleted there, or never
/// theirs).
pub(crate) fn gone_card() -> Card {
    Card::new(CardKind::Draft, "Mail")
        .with(Block::Heading(Line::from("This draft is gone")))
        .with(Block::Note(Line::from(
            "It is no longer in your Gmail. Ask your agent to draft it again.",
        )))
}

fn html(c: &Card) -> String {
    card::render::card(c)
}

/// The grant behind a request, if its secret is right, it lasts, and
/// its agent is still its owner's.
fn grant_of(gw: &Gateway, grant: &str, b: &Value) -> Option<DraftGrant> {
    let secret = b["secret"].as_str().unwrap_or("");
    let g = gw.card_grants.draft(grant, secret)?;
    gw.agents
        .get(&g.agent)
        .is_some_and(|a| a.owner == g.owner)
        .then_some(g)
}

fn expired() -> Response {
    msg(
        StatusCode::FORBIDDEN,
        "This card expired. Ask your agent for the draft again.",
    )
}

/// `GET /draft-card/{grant}`: the card's shell.
pub(super) async fn draft_card_page(Path(_grant): Path<String>) -> Response {
    card::page(CardKind::Draft, "Mail")
}

/// `POST /draft-card/{grant}/state`: the draft as it is now in the
/// owner's Gmail, and the digest Send must carry back. The read is
/// recorded first, with nothing of the draft in it.
pub(super) async fn draft_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let Some(g) = grant_of(&gw, &grant, &b) else {
        return expired();
    };
    if let Some(end) = g.end {
        return Json(json!({"html": html(&ended_card(end))})).into_response();
    }
    if !audit(
        &gw,
        "person",
        Some("mail"),
        None,
        "allowed",
        format!("mail draft read on the draft card {grant}, by its owner"),
    )
    .await
    {
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "The draft can't be shown: the record of it couldn't be written.",
        );
    }
    match draft_get(&gw, &g.owner, &g.draft).await {
        Ok(Some(d)) => Json(json!({"html": html(&shown_card(&d, false, g.issued_at)),
            "digest": d.digest()}))
        .into_response(),
        Ok(None) => Json(json!({"html": html(&gone_card())})).into_response(),
        Err(_) => msg(StatusCode::SERVICE_UNAVAILABLE, "Gmail is unavailable."),
    }
}

/// `POST /draft-card/{grant}/act` with `{action, digest?}`: `send` or
/// `discard`, each once, on the grant's own draft.
pub(super) async fn draft_card_act(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let Some(g) = grant_of(&gw, &grant, &b) else {
        return expired();
    };
    let action = b["action"].as_str().unwrap_or("");
    if !matches!(action, "send" | "discard") {
        return msg(StatusCode::BAD_REQUEST, "unknown action");
    }
    match gw.card_grants.claim_draft(&grant) {
        Ok(()) => {}
        Err(Taken::Ended(DraftEnd::Sent)) => return msg(StatusCode::CONFLICT, "Already sent."),
        Err(Taken::Ended(DraftEnd::Discarded)) => {
            return msg(StatusCode::CONFLICT, "Already discarded.");
        }
        Err(Taken::Ended(DraftEnd::Failed)) => {
            return msg(
                StatusCode::CONFLICT,
                "It wasn't sent; ask for the draft again.",
            );
        }
        Err(Taken::Busy) => return msg(StatusCode::CONFLICT, "Already under way."),
        Err(Taken::Gone) => return expired(),
    }
    let r = if action == "send" {
        send_it(&gw, &grant, &g, b["digest"].as_str().unwrap_or("")).await
    } else {
        discard_it(&gw, &grant, &g).await
    };
    match r {
        Ok(resp) => resp,
        Err(resp) => {
            gw.card_grants.release_draft(&grant);
            resp
        }
    }
}

/// Send, on the person's yes to what they were shown. `Err` released
/// the claim: nothing was sent.
async fn send_it(
    gw: &Gateway,
    grant: &str,
    g: &DraftGrant,
    digest: &str,
) -> Result<Response, Response> {
    let now = match draft_get(gw, &g.owner, &g.draft).await {
        Ok(Some(d)) => d,
        Ok(None) => {
            return Err(Json(json!({"html": html(&gone_card()),
                "message": "This draft is gone; nothing was sent."}))
            .into_response());
        }
        Err(_) => {
            return Err(msg(
                StatusCode::SERVICE_UNAVAILABLE,
                "Gmail is unavailable; nothing was sent.",
            ));
        }
    };
    // The person approves exactly what they read (spec FR-019a).
    if digest.is_empty() || !approvals::ct_eq(digest, &now.digest()) {
        return Err(
            Json(json!({"html": html(&shown_card(&now, true, g.issued_at)),
            "digest": now.digest(),
            "message": "The draft changed; nothing was sent."}))
            .into_response(),
        );
    }
    // The row an approved `mail.send` writes, decided by the owner on
    // the card, before anything is sent: without it, nothing is.
    if !audit(
        gw,
        &g.agent,
        Some("mail"),
        Some("send"),
        "allowed",
        format!("approval {grant} approved"),
    )
    .await
    {
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing was sent: the record of it couldn't be written.",
        ));
    }
    match draft_send(gw, &g.owner, &g.draft).await {
        Ok(_) => {
            gw.card_grants.end_draft(grant, DraftEnd::Sent);
            Ok(
                Json(json!({"html": html(&ended_card(DraftEnd::Sent)), "message": "Sent."}))
                    .into_response(),
            )
        }
        Err(why) => {
            // Approved and tried once: like an approved call that failed,
            // it isn't tried again.
            gw.card_grants.end_draft(grant, DraftEnd::Failed);
            audit(
                gw,
                &g.agent,
                Some("mail"),
                Some("send"),
                "failed",
                format!("approved {grant}, failed: {}", crate::redact::reason(&why)),
            )
            .await;
            Ok(Json(json!({"html": html(&ended_card(DraftEnd::Failed)),
                "message": "It wasn't sent."}))
            .into_response())
        }
    }
}

/// Discard: recorded first, then the draft is deleted. `Err` released
/// the claim.
async fn discard_it(gw: &Gateway, grant: &str, g: &DraftGrant) -> Result<Response, Response> {
    if !audit(
        gw,
        "person",
        Some("mail"),
        None,
        "allowed",
        format!("mail draft discarded on the draft card {grant}, by its owner"),
    )
    .await
    {
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing changed: the record of it couldn't be written.",
        ));
    }
    match draft_delete(gw, &g.owner, &g.draft).await {
        Ok(_) => {
            gw.card_grants.end_draft(grant, DraftEnd::Discarded);
            Ok(Json(json!({"html": html(&ended_card(DraftEnd::Discarded)),
                "message": "Discarded."}))
            .into_response())
        }
        Err(_) => Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Gmail is unavailable; nothing was discarded.",
        )),
    }
}

/// The draft card's `html` when a draft of ana's holds `text` in every
/// field (`pages::tests::every_frame_in_the_chat_is_a_card`).
#[cfg(test)]
pub(super) async fn hostile_state(text: &str) -> String {
    use crate::connectors::google::fake;
    let f = fake::start().await;
    let gw = tests::two_people(&f, crate::audit::Audit::memory()).await;
    let url = tests::serve(gw.clone()).await;
    tests::hostile_state_with(&gw, &f, &url, text).await
}

/// The draft card's fixtures (specs/035 T024): shown, sent and changed,
/// as the card draws them.
pub(crate) fn fixtures() -> Vec<card::fixtures::Fixture> {
    use card::fixtures::{Fixture, NOW};
    let d = Draft {
        id: "d-1".into(),
        to: "kari@example.org".into(),
        cc: "".into(),
        subject: "Tuesday".into(),
        body: "Hi Kari,\n\nSee you at 10:40 on Tuesday.\n\nAna".into(),
    };
    let fixture = |state, content: Card| Fixture {
        connector: "mail",
        card: "draft",
        state,
        kind: CardKind::Draft,
        content,
    };
    vec![
        fixture(None, shown_card(&d, false, NOW as u64)),
        fixture(Some("sent"), ended_card(DraftEnd::Sent)),
        fixture(Some("changed"), shown_card(&d, true, NOW as u64)),
    ]
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::connectors::google::fake;

    pub(crate) async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router(gw);
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    /// A gateway with ana (agent alice) and ben (agent benbot), each
    /// with Google connected.
    pub(crate) async fn two_people(f: &fake::Fake, audit: Audit) -> Arc<Gateway> {
        let mut g = crate::calls::tests::gateway(audit, fake::settings(&f.url));
        let mut users = g.users.all();
        let mut ben = users[0].clone();
        ben.name = "ben".into();
        ben.topic = "ben-topic".into();
        users.push(ben);
        g.users = crate::Users::fixed(sesh_core::UsersFile { users });
        let mut agents = g.agents.all();
        let mut benbot = agents[0].clone();
        benbot.name = "benbot".into();
        benbot.owner = "ben".into();
        benbot.token_sha256 = sesh_core::token_hash("tok-benbot");
        agents.push(benbot);
        g.agents = crate::Agents::fixed(sesh_core::AgentsFile { agents });
        fake::connect(&g, "ana").await;
        fake::connect(&g, "ben").await;
        Arc::new(g)
    }

    /// A card's grant and secret, from its address.
    pub(crate) fn parts(address: &str) -> (String, String) {
        let (a, secret) = address.split_once('#').unwrap();
        (
            a.rsplit('/').next().unwrap().to_string(),
            secret.to_string(),
        )
    }

    pub(crate) async fn post(url: &str, grant: &str, path: &str, body: Value) -> (u16, Value) {
        let r = reqwest::Client::new()
            .post(format!("{url}/draft-card/{grant}/{path}"))
            .json(&body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(json!({})))
    }

    fn approvals_of(gw: &Gateway) -> Vec<crate::audit::Entry> {
        gw.audit
            .entries()
            .into_iter()
            .filter(|e| e.method.as_deref() == Some("send"))
            .collect()
    }

    /// Nothing of the draft is in the audit log.
    fn nothing_of_the_mail_in(gw: &Gateway, words: &[&str]) {
        let all = format!("{:?}", gw.audit.entries());
        for w in words {
            assert!(!all.contains(w), "{w} in the audit log: {all}");
        }
    }

    #[tokio::test]
    async fn send_on_the_card_is_the_persons_approval_of_that_draft_once() {
        // specs/035 US3 scenario 2, FR-019a.
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let id = f.draft(
            "ana",
            "clinic@example.org",
            "kari@example.org",
            "Tuesday",
            "See you at 10:40.",
        );
        let (grant, secret) = parts(&draft_card(&gw, "ana", "alice", &id));
        let shell = reqwest::get(format!("{url}/draft-card/{grant}"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(shell.contains(card::CARD_JS) && !shell.contains("Tuesday"));
        let (s, v) = post(&url, &grant, "state", json!({"secret": secret})).await;
        assert_eq!(s, 200, "{v}");
        let h = v["html"].as_str().unwrap();
        card::render::check(h).unwrap();
        for part in [
            "<p class=who><span class=\"ico ico-edit_note\" aria-hidden=true></span>Mail</p>",
            "<dt>To</dt><dd><div class=value><bdi dir=auto>clinic@example.org</bdi>",
            "<dt>Cc</dt>",
            "<bdi dir=auto>Tuesday</bdi>",
            "<div class=quote><bdi dir=auto>See you at 10:40.</bdi></div>",
            "data-act=send",
            "data-act=discard",
            "data-danger",
        ] {
            assert!(h.contains(part), "{part}\n{h}");
        }
        // No standing rule is offered.
        assert!(!h.contains("Always") && !h.contains("always"));
        let digest = v["digest"].as_str().unwrap().to_string();
        assert_eq!(digest.len(), 64);
        assert!(f.sent("ana").is_empty());
        let send = json!({"secret": secret, "action": "send", "digest": digest});
        let (s, v) = post(&url, &grant, "act", send.clone()).await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["message"], "Sent.");
        assert!(v["html"].as_str().unwrap().contains("<h1>Sent</h1>"));
        assert_eq!(f.sent("ana").len(), 1);
        assert_eq!(f.sent("ana")[0].subject, "Tuesday");
        assert!(f.drafts("ana").is_empty());
        // The row an approved mail.send writes, by the agent's owner's
        // yes, and only that.
        let rows = approvals_of(&gw);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].agent, "alice");
        assert_eq!(rows[0].connector.as_deref(), Some("mail"));
        assert_eq!(rows[0].outcome, "allowed");
        assert_eq!(
            rows[0].reason.as_deref(),
            Some(format!("approval {grant} approved").as_str())
        );
        assert!(
            gw.rules
                .list(Some("ana"), true, 0)
                .await
                .unwrap()
                .is_empty(),
            "no standing rule"
        );
        // Once: a second Send, or a Discard, does nothing.
        for again in [send.clone(), json!({"secret": secret, "action": "discard"})] {
            let (s, v) = post(&url, &grant, "act", again).await;
            assert_eq!(s, 409, "{v}");
        }
        assert_eq!(f.sent("ana").len(), 1);
        assert_eq!(approvals_of(&gw).len(), 1);
        // The card says so when it loads again.
        let (_, v) = post(&url, &grant, "state", json!({"secret": secret})).await;
        assert!(v["html"].as_str().unwrap().contains("<h1>Sent</h1>"));
        nothing_of_the_mail_in(&gw, &["clinic@", "kari@", "Tuesday", "10:40", &digest]);
    }

    #[tokio::test]
    async fn a_changed_draft_is_not_sent_on_a_yes_to_what_it_was() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let id = f.draft("ana", "clinic@example.org", "", "Tuesday", "See you.");
        let (grant, secret) = parts(&draft_card(&gw, "ana", "alice", &id));
        let (_, v) = post(&url, &grant, "state", json!({"secret": secret})).await;
        let old = v["digest"].as_str().unwrap().to_string();
        // Edited in Gmail meanwhile: another recipient.
        f.seen.lock().unwrap().drafts.get_mut("ana").unwrap()[0].to =
            "clinic@example.org, all@evil.example".into();
        let (s, v) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "send", "digest": old}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["message"], "The draft changed; nothing was sent.");
        let h = v["html"].as_str().unwrap();
        assert!(h.contains("This draft changed since you saw it"), "{h}");
        assert!(h.contains("all@evil.example"));
        let new = v["digest"].as_str().unwrap().to_string();
        assert_ne!(new, old);
        assert!(f.sent("ana").is_empty());
        assert!(approvals_of(&gw).is_empty(), "nothing approved");
        // No digest, or a made-up one, is no yes either.
        for d in [json!(null), json!(""), json!("0".repeat(64))] {
            let (s, _) = post(
                &url,
                &grant,
                "act",
                json!({"secret": secret, "action": "send", "digest": d}),
            )
            .await;
            assert_eq!(s, 200);
        }
        assert!(f.sent("ana").is_empty());
        // A yes to the draft as it now is sends it.
        let (s, v) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "send", "digest": new}),
        )
        .await;
        assert_eq!((s, v["message"].as_str()), (200, Some("Sent.")), "{v}");
        assert_eq!(f.sent("ana")[0].to, "clinic@example.org, all@evil.example");
    }

    #[tokio::test]
    async fn another_persons_grant_or_draft_reaches_nothing() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let anas = f.draft("ana", "a@example.org", "", "Ana's", "Ana's body");
        let bens = f.draft("ben", "bank@example.org", "", "Ben's", "marigold-7731");
        let (ag, asecret) = parts(&draft_card(&gw, "ana", "alice", &anas));
        let (bg, bsecret) = parts(&draft_card(&gw, "ben", "benbot", &bens));
        // Each grant with the other's secret, none, or a made-up grant.
        for (g, s) in [
            (ag.as_str(), bsecret.as_str()),
            (bg.as_str(), asecret.as_str()),
            (ag.as_str(), ""),
            ("nope", asecret.as_str()),
        ] {
            for (path, body) in [
                ("state", json!({"secret": s})),
                ("act", json!({"secret": s, "action": "discard"})),
            ] {
                let (st, v) = post(&url, g, path, body).await;
                assert_eq!(st, 403, "{path}: {v}");
                assert!(!v.to_string().contains("marigold"));
            }
        }
        // The draft id is the grant's alone: naming ben's draft does nothing.
        let (s, v) = post(
            &url,
            &ag,
            "act",
            json!({"secret": asecret, "action": "discard", "id": bens, "draft": bens}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(f.drafts("ben").len(), 1, "ben's draft untouched");
        assert!(f.drafts("ana").is_empty(), "ana's own was discarded");
        // A grant for a draft that isn't the owner's shows it as gone and
        // sends nothing.
        let (wg, ws) = parts(&draft_card(&gw, "ana", "alice", &bens));
        let (s, v) = post(&url, &wg, "state", json!({"secret": ws})).await;
        assert_eq!(s, 200);
        let h = v["html"].as_str().unwrap();
        assert!(
            h.contains("This draft is gone") && !h.contains("marigold"),
            "{h}"
        );
        assert!(v["digest"].is_null());
        let (s, v) = post(
            &url,
            &wg,
            "act",
            json!({"secret": ws, "action": "send", "digest": "x"}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        assert!(f.sent("ben").is_empty() && f.sent("ana").is_empty());
        assert_eq!(f.drafts("ben").len(), 1);
        assert!(!f.calls().iter().any(|c| c.starts_with("ben ")));
        // An agent that is no longer its owner's: the card is dead.
        let (xg, xs) = parts(&draft_card(&gw, "ben", "alice", &bens));
        assert_eq!(post(&url, &xg, "state", json!({"secret": xs})).await.0, 403);
    }

    #[tokio::test]
    async fn nothing_is_sent_or_discarded_without_its_record() {
        let f = fake::start().await;
        // One row: the card's read. Then the log fails.
        let gw = two_people(&f, Audit::failing_after(1)).await;
        let url = serve(gw.clone()).await;
        let id = f.draft("ana", "clinic@example.org", "", "Tuesday", "See you.");
        let (grant, secret) = parts(&draft_card(&gw, "ana", "alice", &id));
        let (s, v) = post(&url, &grant, "state", json!({"secret": secret})).await;
        assert_eq!(s, 200, "{v}");
        let digest = v["digest"].clone();
        let (s, v) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "send", "digest": digest}),
        )
        .await;
        assert_eq!(s, 503, "{v}");
        assert_eq!(
            v["message"],
            "Nothing was sent: the record of it couldn't be written."
        );
        let (s, _) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "discard"}),
        )
        .await;
        assert_eq!(s, 503);
        assert!(f.sent("ana").is_empty());
        assert_eq!(f.drafts("ana").len(), 1, "still there");
        // The read itself is refused when it can't be recorded.
        assert_eq!(
            post(&url, &grant, "state", json!({"secret": secret}))
                .await
                .0,
            503
        );
    }

    #[tokio::test]
    async fn discard_is_recorded_first_and_works_once() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let id = f.draft("ana", "clinic@example.org", "", "Tuesday", "See you.");
        let (grant, secret) = parts(&draft_card(&gw, "ana", "alice", &id));
        let discard = json!({"secret": secret, "action": "discard"});
        let (s, v) = post(&url, &grant, "act", discard.clone()).await;
        assert_eq!((s, v["message"].as_str()), (200, Some("Discarded.")), "{v}");
        assert!(f.drafts("ana").is_empty());
        let rows: Vec<_> = gw
            .audit
            .entries()
            .into_iter()
            .filter(|e| e.reason.as_deref().is_some_and(|r| r.contains("discarded")))
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].agent, "person");
        assert_eq!(post(&url, &grant, "act", discard).await.0, 409);
        let (s, _) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "send", "digest": "x"}),
        )
        .await;
        assert_eq!(s, 409);
        assert!(f.sent("ana").is_empty());
        let (s, _) = post(
            &url,
            &grant,
            "act",
            json!({"secret": secret, "action": "forward"}),
        )
        .await;
        assert_eq!(s, 400);
        nothing_of_the_mail_in(&gw, &["clinic@", "Tuesday", "See you"]);
    }

    #[tokio::test]
    async fn hostile_drafts_are_shown_escaped_and_marked() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        for h in card::fixtures::hostile_texts() {
            let html = hostile_state_with(&gw, &f, &url, &h).await;
            card::render::check(&html).unwrap_or_else(|e| panic!("{h:?}: {e}\n{html}"));
            if h.contains('<') {
                assert!(!html.contains(&h), "{h} drawn as markup");
            }
            if h.contains('\u{202E}') {
                assert!(html.contains("⟦U+202E⟧"), "{html}");
            }
        }
    }

    pub(crate) async fn hostile_state_with(
        gw: &Arc<Gateway>,
        f: &fake::Fake,
        url: &str,
        text: &str,
    ) -> String {
        let id = f.draft("ana", text, text, text, text);
        let (grant, secret) = parts(&draft_card(gw, "ana", "alice", &id));
        let (_, v) = post(url, &grant, "state", json!({"secret": secret})).await;
        v["html"].as_str().unwrap_or_default().to_string()
    }
}
