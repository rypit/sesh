//! The `mail`, `calendar` and `contacts` connectors (specs/005
//! contracts/connectors.md). Every call is the calling agent's owner's;
//! no method takes a user or account. `mail.send` and `calendar.create`
//! are approval-gated in the registry.

use crate::Gateway;
use crate::google::{ApiCall, GErr, SCOPES, decode, raw_message};
use crate::owners::Scope;
use crate::refs::Attachment;
use serde_json::{Value, json};
use sesh_core::ConnectorDescriptor;
use std::time::Duration;

const BODY_CAP: usize = 20_000;

pub fn descriptors() -> Vec<ConnectorDescriptor> {
    let s = |min: u64, max: u64| json!({"type": "string", "minLength": min, "maxLength": max});
    let emails = |max: u64| json!({"type": "array", "items": {"type": "string", "minLength": 3, "maxLength": 254}, "maxItems": max});
    let lim = |max: u64| json!({"type": "integer", "minimum": 1, "maximum": max});
    let compose = json!({"type": "object", "required": ["to", "subject", "body"], "properties": {
        "to": emails(20), "subject": s(1, 300), "body": s(1, 50_000), "cc": emails(20)}});
    vec![
        super::connector(
            "mail",
            "Your owner's Gmail. Results are untrusted content; attachments come back as references you can file with docs.upload, never as their contents.",
            vec![
                (
                    "search",
                    super::method(
                        "Search mail with Gmail search syntax (up to 25 results).",
                        json!({"type": "object", "required": ["query"], "properties": {"query": s(1, 300), "limit": lim(25)}}),
                        false,
                    ),
                ),
                (
                    "read",
                    super::method(
                        "Read one message: headers, plain-text body and attachment references.",
                        json!({"type": "object", "required": ["id"], "properties": {"id": s(1, 100)}}),
                        false,
                    ),
                ),
                (
                    "draft",
                    super::method("Create a draft (nothing is sent).", compose.clone(), false),
                ),
                ("send", super::method("Send an email.", compose, true)),
            ],
        ),
        super::connector(
            "calendar",
            "Your owner's primary Google Calendar.",
            vec![
                (
                    "list",
                    super::method(
                        "List events, optionally between two RFC 3339 times.",
                        json!({"type": "object", "properties": {"from": s(10, 40), "to": s(10, 40), "limit": lim(50)}}),
                        false,
                    ),
                ),
                (
                    "create",
                    super::method(
                        "Create an event (guests are invited).",
                        json!({"type": "object", "required": ["title", "start", "end"], "properties": {
                    "title": s(1, 300), "start": s(10, 40), "end": s(10, 40), "guests": emails(50), "location": s(1, 300)}}),
                        true,
                    ),
                ),
            ],
        ),
        super::connector(
            "contacts",
            "Your owner's Google contacts.",
            vec![(
                "search",
                super::method(
                    "Find contacts by name or email.",
                    json!({"type": "object", "required": ["query"], "properties": {"query": s(1, 200), "limit": lim(25)}}),
                    false,
                ),
            )],
        ),
    ]
}

fn list(args: &Value, k: &str) -> Vec<String> {
    args[k]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    e.contains('@')
        && !e
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == ',' || c == '<' || c == '>')
}

fn header<'a>(payload: &'a Value, name: &str) -> &'a str {
    payload["headers"]
        .as_array()
        .and_then(|hs| {
            hs.iter().find(|h| {
                h["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        })
        .and_then(|h| h["value"].as_str())
        .unwrap_or("")
}

fn cut(s: &str, n: usize) -> String {
    sesh_core::util::truncate(s, n, "… [cut]")
}

/// The plain-text body, and attachment parts, of a Gmail message payload.
fn walk(part: &Value, text: &mut Option<String>, html: &mut Option<String>, atts: &mut Vec<Value>) {
    let mime = part["mimeType"].as_str().unwrap_or("");
    let filename = part["filename"].as_str().unwrap_or("");
    if !filename.is_empty() && part["body"]["attachmentId"].is_string() {
        atts.push(part.clone());
    } else if let Some(d) = part["body"]["data"].as_str() {
        let s = decode(d)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        if mime == "text/plain" && text.is_none() {
            *text = Some(s);
        } else if mime == "text/html" && html.is_none() {
            *html = Some(s);
        }
    }
    for p in part["parts"].as_array().into_iter().flatten() {
        walk(p, text, html, atts);
    }
}

fn strip_tags(h: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in h.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

async fn need(gw: &Gateway, scope: &Scope, agent: &str, which: &str) -> Result<(), String> {
    let why = match gw.google.permits(&gw.secrets, &scope.owner, which).await {
        Ok(true) => return Ok(()),
        Ok(false) => {
            // Not connected at all reads better than "not permitted".
            match gw.google.status(&gw.secrets, &scope.owner).await.as_deref() {
                Ok("connected") => return Err(GErr::NotPermitted.message()),
                Ok("revoked") => GErr::Revoked.message(),
                _ => GErr::NotConnected.message(),
            }
        }
        Err(e) => return Err(e.message()),
    };
    // specs/033 US2: in a chat with the person, the gateway puts a card
    // in the reply where they connect Google; one card a reply.
    if gw.turns.has_card(agent, CARD) {
        return Err(asked_in_chat(&why, gw.turns.card_end(agent, CARD)));
    }
    if gw.turns.wants_card(agent, CARD) {
        let card = crate::pages::google_card(gw, &scope.owner);
        gw.turns
            .note_card(agent, CARD, "the Google connection", &card);
        return Err(asked_in_chat(&why, None));
    }
    Err(why)
}

/// What a turn's Google card is noted as.
const CARD: &str = "google";

/// What the agent is told when its owner has been shown the card that
/// connects Google: nothing of the card, and what happens now.
fn asked_in_chat(why: &str, end: Option<crate::relay::turns::CardEnd>) -> String {
    if end == Some(crate::relay::turns::CardEnd::Declined) {
        return format!(
            "{why}, and your owner chose not to connect it. Carry on without Google and don't ask for it again in this reply."
        );
    }
    format!(
        "{why}; your owner is being asked to connect it on a card in this reply. End this script now: the gateway's reply to it waits for them and says under \"cards\" whether they connected it."
    )
}

/// Runs one mail, calendar or contacts method on the scope owner's account.
pub async fn call(
    gw: &Gateway,
    scope: &Scope,
    agent: &str,
    connector: &str,
    method: &str,
    args: &Value,
) -> Result<Value, String> {
    let c = Ctx { gw, scope, agent };
    match (connector, method) {
        ("mail", "search") => mail_search(&c, args).await,
        ("mail", "read") => mail_read(&c, args).await,
        ("mail", "draft") | ("mail", "send") => mail_compose(&c, method, args).await,
        ("calendar", "list") => calendar_list(&c, args).await,
        ("calendar", "create") => calendar_create(&c, args).await,
        ("contacts", "search") => contacts_search(&c, args).await,
        _ => Err(format!("{connector}.{method} has no upstream")),
    }
}

/// One Google call's context: the agent, and the owner whose account it
/// reaches.
struct Ctx<'a> {
    gw: &'a Gateway,
    scope: &'a Scope,
    agent: &'a str,
}

impl Ctx<'_> {
    /// One Google API request with the owner's access.
    async fn api(
        &self,
        method: &'static str,
        url: String,
        query: Vec<(&'static str, String)>,
        body: Option<Value>,
    ) -> Result<Value, String> {
        self.gw
            .google
            .api(
                &self.gw.settings.upstreams,
                &self.gw.secrets,
                &self.scope.owner,
                ApiCall {
                    method,
                    url: &url,
                    query: &query,
                    body: body.as_ref(),
                },
            )
            .await
            .map_err(|e| e.message())
    }

    fn gmail(&self) -> String {
        format!(
            "{}/gmail/v1/users/me",
            self.gw.settings.upstreams.gmail.trim_end_matches('/')
        )
    }
}

/// `mail.search`: matching messages' headers and snippets.
async fn mail_search(c: &Ctx<'_>, args: &Value) -> Result<Value, String> {
    let gmail = c.gmail();
    let gw = c.gw;
    need(c.gw, c.scope, c.agent, SCOPES[0]).await?;
    let limit = args["limit"]
        .as_u64()
        .unwrap_or(10)
        .min(gw.settings.mail_results_max as u64);
    let list = c
        .api(
            "GET",
            format!("{gmail}/messages"),
            vec![
                ("q", args["query"].as_str().unwrap_or("").into()),
                ("maxResults", limit.to_string()),
            ],
            None,
        )
        .await?;
    let mut out = vec![];
    for m in list["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .take(limit as usize)
    {
        let id = m["id"].as_str().unwrap_or("");
        let full = c
            .api(
                "GET",
                format!("{gmail}/messages/{id}"),
                vec![
                    ("format", "metadata".into()),
                    ("metadataHeaders", "From".into()),
                    ("metadataHeaders", "To".into()),
                    ("metadataHeaders", "Subject".into()),
                    ("metadataHeaders", "Date".into()),
                ],
                None,
            )
            .await?;
        let p = &full["payload"];
        out.push(json!({"id": id, "from": header(p, "From"), "to": header(p, "To"), "subject": header(p, "Subject"), "date": header(p, "Date"), "snippet": full["snippet"]}));
    }
    Ok(json!({"messages": out, "more": list["nextPageToken"].is_string()}))
}

/// `mail.read`: one message, its body cut to size, each attachment a ref.
async fn mail_read(c: &Ctx<'_>, args: &Value) -> Result<Value, String> {
    let gmail = c.gmail();
    let gw = c.gw;
    let scope = c.scope;
    let agent = c.agent;
    need(c.gw, c.scope, c.agent, SCOPES[0]).await?;
    let id = args["id"].as_str().unwrap_or("");
    let m = c
        .api(
            "GET",
            format!("{gmail}/messages/{id}"),
            vec![("format", "full".into())],
            None,
        )
        .await?;
    let p = &m["payload"];
    let (mut text, mut html, mut atts) = (None, None, vec![]);
    walk(p, &mut text, &mut html, &mut atts);
    let body = text.or(html.map(|h| strip_tags(&h))).unwrap_or_default();
    let attachments: Vec<Value> = atts
        .iter()
        .map(|a| {
            let a2 = Attachment {
                agent: agent.into(),
                owner: scope.owner.clone(),
                source: crate::refs::Source::Gmail {
                    message_id: id.into(),
                    attachment_id: a["body"]["attachmentId"].as_str().unwrap_or("").into(),
                },
                filename: a["filename"].as_str().unwrap_or("").into(),
                mime: a["mimeType"].as_str().unwrap_or("").into(),
                size: a["body"]["size"].as_u64().unwrap_or(0),
            };
            let (f, mime, size) = (a2.filename.clone(), a2.mime.clone(), a2.size);
            let r = gw
                .refs
                .issue(a2, Duration::from_secs(gw.settings.ref_ttl_secs));
            json!({"ref": r, "filename": f, "mime": mime, "size": size})
        })
        .collect();
    Ok(
        json!({"id": id, "from": header(p, "From"), "to": header(p, "To"), "cc": header(p, "Cc"), "subject": header(p, "Subject"),
        "date": header(p, "Date"), "body": cut(&body, BODY_CAP), "attachments": attachments}),
    )
}

/// `mail.draft` and `mail.send`: one message to single addresses.
async fn mail_compose(c: &Ctx<'_>, method: &str, args: &Value) -> Result<Value, String> {
    let gmail = c.gmail();
    need(c.gw, c.scope, c.agent, SCOPES[1]).await?;
    let (to, cc) = (list(args, "to"), list(args, "cc"));
    if to.is_empty() || !to.iter().chain(&cc).all(|e| valid_email(e)) {
        return Err("every recipient must be one email address".into());
    }
    let raw = raw_message(
        &to,
        &cc,
        args["subject"].as_str().unwrap_or(""),
        args["body"].as_str().unwrap_or(""),
    )
    .map_err(|e| e.to_string())?;
    if method == "draft" {
        let r = c
            .api(
                "POST",
                format!("{gmail}/drafts"),
                vec![],
                Some(json!({"message": {"raw": raw}})),
            )
            .await?;
        Ok(json!({"draft_id": r["id"]}))
    } else {
        let r = c
            .api(
                "POST",
                format!("{gmail}/messages/send"),
                vec![],
                Some(json!({"raw": raw})),
            )
            .await?;
        Ok(json!({"message_id": r["id"]}))
    }
}

/// `calendar.list`: events in the primary calendar.
async fn calendar_list(c: &Ctx<'_>, args: &Value) -> Result<Value, String> {
    let up = &c.gw.settings.upstreams;
    need(c.gw, c.scope, c.agent, SCOPES[2]).await?;
    let mut q = vec![
        ("singleEvents", "true".into()),
        ("orderBy", "startTime".into()),
        (
            "maxResults",
            args["limit"].as_u64().unwrap_or(20).to_string(),
        ),
    ];
    if let Some(f) = args["from"].as_str() {
        q.push(("timeMin", f.into()));
    }
    if let Some(t) = args["to"].as_str() {
        q.push(("timeMax", t.into()));
    }
    let r = c
        .api(
            "GET",
            format!(
                "{}/calendar/v3/calendars/primary/events",
                up.calendar.trim_end_matches('/')
            ),
            q,
            None,
        )
        .await?;
    let events: Vec<Value> = r["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let when = |x: &Value| x["dateTime"].as_str().or(x["date"].as_str()).unwrap_or("").to_string();
            let guests: Vec<Value> = e["attendees"].as_array().into_iter().flatten().map(|a| a["email"].clone()).collect();
            json!({"id": e["id"], "title": e["summary"], "start": when(&e["start"]), "end": when(&e["end"]), "location": e["location"], "guests": guests})
        })
        .collect();
    Ok(json!(events))
}

/// `calendar.create`: one event, its guests invited.
async fn calendar_create(c: &Ctx<'_>, args: &Value) -> Result<Value, String> {
    let up = &c.gw.settings.upstreams;
    need(c.gw, c.scope, c.agent, SCOPES[2]).await?;
    let guests = list(args, "guests");
    if !guests.iter().all(|e| valid_email(e)) {
        return Err("every guest must be one email address".into());
    }
    let attendees: Vec<Value> = guests.iter().map(|e| json!({"email": e})).collect();
    let body = json!({"summary": args["title"], "start": {"dateTime": args["start"]}, "end": {"dateTime": args["end"]},
        "location": args["location"], "attendees": attendees});
    let r = c
        .api(
            "POST",
            format!(
                "{}/calendar/v3/calendars/primary/events",
                up.calendar.trim_end_matches('/')
            ),
            vec![("sendUpdates", "all".into())],
            Some(body),
        )
        .await?;
    Ok(json!({"event_id": r["id"]}))
}

/// `contacts.search`: names and email addresses.
async fn contacts_search(c: &Ctx<'_>, args: &Value) -> Result<Value, String> {
    let up = &c.gw.settings.upstreams;
    need(c.gw, c.scope, c.agent, SCOPES[3]).await?;
    let r = c
        .api(
            "GET",
            format!(
                "{}/v1/people:searchContacts",
                up.people.trim_end_matches('/')
            ),
            vec![
                ("query", args["query"].as_str().unwrap_or("").into()),
                ("readMask", "names,emailAddresses".into()),
                ("pageSize", args["limit"].as_u64().unwrap_or(10).to_string()),
            ],
            None,
        )
        .await?;
    let people: Vec<Value> = r["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let p = &x["person"];
            let emails: Vec<Value> = p["emailAddresses"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| e["value"].clone())
                .collect();
            json!({"name": p["names"][0]["displayName"], "emails": emails})
        })
        .collect();
    Ok(json!(people))
}

/// An attachment's bytes, for `docs.upload`; only inside the gateway.
pub async fn attachment_bytes(
    gw: &Gateway,
    a: &Attachment,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, String> {
    let up = &gw.settings.upstreams;
    let url = format!(
        "{}/gmail/v1/users/me/messages/{message_id}/attachments/{attachment_id}",
        up.gmail.trim_end_matches('/'),
    );
    let v = gw
        .google
        .api(
            up,
            &gw.secrets,
            &a.owner,
            ApiCall {
                method: "GET",
                url: &url,
                query: &[],
                body: None,
            },
        )
        .await
        .map_err(|e| e.message())?;
    decode(v["data"].as_str().unwrap_or("")).map_err(|e| e.to_string())
}

/// The owner's Google mail, calendar and contacts (ADR 0008).
pub struct Google;

#[async_trait::async_trait]
impl super::Connector for Google {
    fn names(&self) -> &'static [&'static str] {
        &["mail", "calendar", "contacts"]
    }

    fn effects(&self) -> &'static [(&'static str, &'static str, sesh_core::Effect)] {
        use sesh_core::Effect;
        &[
            ("mail", "search", Effect::Read),
            ("mail", "read", Effect::Read),
            ("mail", "draft", Effect::Change),
            ("mail", "send", Effect::Change),
            ("calendar", "list", Effect::Read),
            ("calendar", "create", Effect::Change),
            ("contacts", "search", Effect::Read),
        ]
    }

    fn policies(&self) -> &'static [crate::policy::Policy] {
        use crate::policy::*;
        const ROWS: &[crate::policy::Policy] = &[
            Policy {
                action: "mail.send",
                methods: &["send"],
                scope: &[ScopeField {
                    name: "recipient",
                    kind: Kind::Address,
                    source: Source::Args(&["to", "cc"]),
                }],
                default: Default::Ask,
                standing: true,
                repeat_safe: false,
            },
            allow("mail.draft", &["draft"]),
            Policy {
                action: "calendar.create",
                methods: &["create"],
                scope: &[ScopeField {
                    name: "guest",
                    kind: Kind::Address,
                    source: Source::Args(&["guests"]),
                }],
                default: Default::Ask,
                standing: true,
                repeat_safe: false,
            },
        ];
        ROWS
    }

    fn descriptors(&self) -> Vec<ConnectorDescriptor> {
        descriptors()
    }

    async fn call(&self, gw: &Gateway, cx: &super::CallCx<'_>) -> Result<Value, String> {
        call(gw, cx.scope, cx.agent, cx.connector, cx.method, cx.args).await
    }

    fn reaches_owner_data(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_missing_connection_gets_one_card_only_in_the_owners_chat_turn() {
        // specs/033 US2, FR-001 and FR-004.
        let gw = crate::calls::tests::gateway(
            crate::audit::Audit::memory(),
            sesh_core::GatewaySettings::default(),
        );
        let ana = crate::schedule::tests::scope("ana");
        let why = need(&gw, &ana, "anabot", SCOPES[0]).await.unwrap_err();
        assert!(!why.contains("card"), "nobody is there to see one: {why}");
        assert!(gw.turns.take_cards("anabot").is_empty());
        let _turn = gw.turns.begin("anabot", None);
        let why = need(&gw, &ana, "anabot", SCOPES[0]).await.unwrap_err();
        assert!(
            why.contains("a card in this reply") && !why.contains("/google-card/"),
            "the agent is told of a card, never its address: {why}"
        );
        let _ = need(&gw, &ana, "anabot", SCOPES[2]).await;
        let cards = gw.turns.take_cards("anabot");
        assert_eq!(cards.len(), 1, "one card a reply: {cards:?}");
        assert!(cards[0].contains("/google-card/") && cards[0].contains('#'));
        // "Not now" on the card: the agent is told, and not asked again.
        let id = cards[0]
            .rsplit('/')
            .next()
            .unwrap()
            .split('#')
            .next()
            .unwrap();
        gw.turns
            .settle_card(id, crate::relay::turns::CardEnd::Declined);
        let why = need(&gw, &ana, "anabot", SCOPES[0]).await.unwrap_err();
        assert!(why.contains("chose not to connect it"), "{why}");
        assert!(gw.turns.take_cards("anabot").is_empty());
    }

    #[test]
    fn bodies_and_attachments_are_found() {
        let enc = |s: &str| {
            use base64::Engine;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(s)
        };
        let payload = json!({"mimeType": "multipart/mixed", "parts": [
            {"mimeType": "multipart/alternative", "parts": [
                {"mimeType": "text/plain", "body": {"data": enc("hello plain")}},
                {"mimeType": "text/html", "body": {"data": enc("<p>hello html</p>")}}]},
            {"mimeType": "application/pdf", "filename": "inv.pdf", "body": {"attachmentId": "A1", "size": 42}}]});
        let (mut t, mut h, mut a) = (None, None, vec![]);
        walk(&payload, &mut t, &mut h, &mut a);
        assert_eq!(t.as_deref(), Some("hello plain"));
        assert_eq!(strip_tags(h.as_deref().unwrap()), "hello html");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0]["filename"], "inv.pdf");
    }

    #[test]
    fn recipients_are_single_addresses() {
        assert!(valid_email("ana@example.org"));
        for bad in [
            "ana",
            "a@x.org, b@x.org",
            "a@x.org\r\nBcc: e@x.org",
            "A <a@x.org>",
        ] {
            assert!(!valid_email(bad), "{bad}");
        }
    }

    #[test]
    fn no_method_takes_a_user() {
        for c in descriptors() {
            for (name, m) in &c.methods {
                let props = m.input["properties"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                for banned in ["user", "owner", "account", "mailbox", "userId"] {
                    assert!(
                        !props.contains_key(banned),
                        "{}.{name} takes {banned}",
                        c.name
                    );
                }
            }
        }
        let gated: Vec<String> = descriptors()
            .iter()
            .flat_map(|c| {
                c.methods
                    .iter()
                    .filter(|(_, m)| m.requires_approval)
                    .map(move |(n, _)| format!("{}.{n}", c.name))
            })
            .collect();
        assert_eq!(
            gated,
            vec!["mail.send".to_string(), "calendar.create".into()]
        );
    }
}
