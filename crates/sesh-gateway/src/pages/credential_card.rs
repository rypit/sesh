//! Credential cards (specs/033, ADR 0039), on the approvals listener: a
//! card the gateway adds to a reply when a call in the person's chat
//! turn was refused for a secret that isn't stored. A website login is
//! typed in the card itself, a frame in the chat; it goes from the card
//! to the gateway and from there to the secret store, and nowhere else.
//! Every word on a card is the gateway's, except the site's host name.
//! No agent reaches any of it.

use super::card::words::{Line, Time, TimeStyle, Words};
use super::card::{Action, Block, Card, CardKind, Style, Target};
use super::*;
use crate::approvals::Form;

/// How long a card can be used (specs/033 FR-005).
pub const CARD_SECS: u64 = 900;

/// A one-time form for `owner`'s login to `site`, for a card: its id
/// and its secret. The caller has checked that `site` is a host name.
pub(super) async fn login_form(gw: &Gateway, owner: &str, site: &str) -> Option<(String, String)> {
    let name = crate::browser::sites::credential_name(owner, site);
    gw.browser
        .site_forms
        .locked()
        .insert(name.clone(), (owner.into(), site.into()));
    let secret = approvals::new_secret();
    let at = approvals::now();
    let f = Form {
        id: approvals::new_id(),
        connector: "browser".into(),
        name,
        secret_sha256: approvals::sha256_hex(&secret),
        created_at: at,
        expires_at: at + CARD_SECS,
        used_at: None,
    };
    gw.approvals.insert_form(&f).await.ok()?;
    Some((f.id, secret))
}

/// A card for `owner`'s login to `site`: a one-time form, shown in a
/// frame. Its address, with the form's secret in the fragment. With
/// `refused`, the card says the site didn't take the stored login.
pub async fn login_card(gw: &Gateway, owner: &str, site: &str, refused: bool) -> Option<String> {
    let (id, secret) = login_form(gw, owner, site).await?;
    if refused {
        gw.browser.refused_forms.locked().insert(id.clone());
    }
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    Some(format!("{base}/credential-card/{id}#{secret}"))
}

/// A form for `owner` to replace the login stored for `site`, asked for
/// from their own list of logins.
pub(super) async fn replace_form(
    gw: &Gateway,
    owner: &str,
    site: &str,
) -> Option<(String, String)> {
    let (id, secret) = login_form(gw, owner, site).await?;
    gw.browser.replace_forms.locked().insert(id.clone());
    Some((id, secret))
}

/// A card for `owner` to connect Google: the face of a one-time consent
/// link. Nothing is typed in it, and it opens nothing: a tab opened from
/// a card is sandboxed, so the relay writes the link into the reply
/// (`relay::lines`, the Google row) and the card says how things stand.
pub fn google_card(gw: &Gateway, owner: &str) -> String {
    let (id, secret) = gw.google.new_consent(owner);
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    format!("{base}/google-card/{id}#{secret}")
}

/// The login card: `card(base, secret, task)` shows the form at `base`
/// and saves what is typed. `task` is set on a waiting task's card.
const LOGIN_JS: &str = r#"function card(base, secret, task) {
  function show(s, t) {
    document.getElementById("body").innerHTML = t.html || "";
    say(t.html ? "" : (t.message || ("Error " + s)));
    const save = document.getElementById("save"), cancel = document.getElementById("cancel");
    if (save) save.addEventListener("click", async () => {
      const v = (id) => document.getElementById(id).value;
      save.disabled = true;
      const [s2, t2] = await post(base, {secret, task: !!task, username: v("u"), password: v("p"), totp: v("t")});
      if (s2 === 200) {
        // What was typed is gone from the page as soon as it is saved.
        for (const id of ["u", "p", "t"]) document.getElementById(id).value = "";
        return show(s2, t2);
      }
      save.disabled = false;
      say(t2.message || ("Error " + s2));
    });
    if (cancel && task) cancel.addEventListener("click", task.cancel);
    const no = document.getElementById("no"), forget = document.getElementById("forget");
    if (no) no.addEventListener("click", async () => {
      no.disabled = true;
      const [s2, t2] = await post(base + "/decline", {secret});
      show(s2, t2);
    });
    // Forgetting takes a second tap: a frame can't ask with a dialog.
    if (forget) forget.addEventListener("click", async () => {
      if (!forget.dataset.sure) { forget.dataset.sure = "1"; forget.textContent = "Tap again to forget it"; forget.className = "sure-go"; return tell(); }
      forget.disabled = true;
      const [s2, t2] = await post(base + "/forget", {secret});
      show(s2, t2);
    });
    tell();
  }
  post(base + "/state", {secret, task: !!task}).then(([s, t]) => show(s, t));
}"#;

/// What a login card adds to the shared look: its fields, and the
/// command the Google card names.
const FORM_STYLE: &str = "label{display:block;font-size:13px;margin:8px 0 0}\
input{display:block;box-sizing:border-box;width:100%;max-width:420px;min-height:38px;margin-top:3px;font-size:16px;padding:6px 10px;\
border-radius:8px;border:1px solid #9a9aa6;background:transparent;color:inherit}\
code{display:block;font:13px ui-monospace,monospace;background:#8882;border-radius:8px;padding:8px 10px;overflow-wrap:anywhere}";

/// A credential card: the shared shell with the fields' rules.
fn shell(title: &str, script: &str) -> Response {
    super::card::legacy_shell(title, FORM_STYLE, script)
}

/// `GET /credential-card/{id}`: a login card.
pub(super) async fn credential_card(Path(_id): Path<String>) -> Response {
    shell(
        "Login needed",
        &format!("{LOGIN_JS}\ncard(location.pathname, location.hash.slice(1), null);"),
    )
}

/// `GET /task-login/{grant}/{task}`: the card in the message of a task
/// that waits for a site login (specs/023 R6, specs/033 US1). It holds
/// nothing of the task. With the grant's secret from the frame's own
/// address it asks for a one-time form for the site the task waits on,
/// and shows that form here; the same grant cancels the task.
pub(super) async fn task_login_frame(Path((_grant, _task)): Path<(String, String)>) -> Response {
    shell("Login needed", &format!("{LOGIN_JS}\n{TASK_JS}"))
}

const TASK_JS: &str = r#"const parts = location.pathname.split("/"), task = parts.pop(), grant = parts.pop();
const act = (action) => post("/schedules-card/" + grant + "/act", {secret: location.hash.slice(1), task, action});
const only = (s, t) => { document.getElementById("body").textContent = ""; say(t.message || ("Error " + s)); tell(); };
act("login_card").then(([s, t]) => {
  if (s !== 200 || !t.card) return only(s, t);
  card(t.card, t.secret, {cancel: async () => { const [s2, t2] = await act("cancel_task"); only(s2, t2); }});
});"#;

/// What a card that can't be used says: one answer for a wrong secret,
/// an unknown card and one whose site is no longer known.
const GONE: &str = "This card expired. Ask your agent again and a new one appears.";

/// The form behind a card, and the site it is for, if `secret` is its
/// secret.
async fn form_of(gw: &Gateway, id: &str, b: &Value) -> Result<(Form, String), Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    let gone = || msg(StatusCode::FORBIDDEN, GONE);
    let f = match gw.approvals.get_form(id).await {
        Ok(Some(f)) => f,
        Ok(None) => return Err(gone()),
        Err(_) => {
            return Err(msg(
                StatusCode::SERVICE_UNAVAILABLE,
                "The card is unavailable.",
            ));
        }
    };
    if f.connector != "browser"
        || !approvals::ct_eq(&approvals::sha256_hex(secret), &f.secret_sha256)
    {
        return Err(gone());
    }
    let site = gw.browser.site_forms.locked().get(&f.name).cloned();
    match site {
        Some((_, site)) => Ok((f, site)),
        None => Err(gone()),
    }
}

/// The card's words: the gateway's own, with the site's host name as
/// text, set apart. Nothing an agent wrote is here, and no stored value.
fn body(f: &Form, site: &str, now: u64, how: How) -> String {
    let site = format!("<bdi>{}</bdi>", escape(site, FieldKind::Text));
    if how.forgotten {
        return format!(
            "<p class=who>Login forgotten</p><h1>sesh no longer has a login for {site}</h1>\
<p class=note>Your agent can't log in there until you add one again.</p>"
        );
    }
    if how.declined {
        return if how.refused || how.replace {
            format!(
                "<p class=who>Login unchanged</p><h1>Your login for {site} is unchanged</h1>\
<p class=note>Your agent carries on without logging in. Ask it again if you change your mind.</p>"
            )
        } else {
            format!(
                "<p class=who>Login not added</p><h1>No login added for {site}</h1>\
<p class=note>Your agent carries on without it. Ask it again if you change your mind.</p>"
            )
        };
    }
    if f.used_at.is_some() {
        let next = if how.task {
            "The task carries on by itself."
        } else if how.live {
            "Your agent is carrying on."
        } else {
            "Your agent can log in now. If it has stopped, ask it again."
        };
        return format!(
            "<p class=who>Login saved</p><h1>Your login for {site} is saved</h1>\
<p class=note>{next} Your agent never sees the login.</p>"
        );
    }
    if f.expires_at <= now {
        return format!(
            "<p class=who>Login needed</p><h1>This card expired</h1><p class=note>{GONE}</p>"
        );
    }
    let mins = (f.expires_at - now).div_ceil(60);
    let field = |id: &str, label: &str, kind: &str| {
        format!(
            "<label>{label}<input id={id} type={kind} autocomplete=off autocapitalize=none autocorrect=off spellcheck=false></label>"
        )
    };
    let (who, ask, note, save) = if how.replace {
        (
            "Your logins",
            format!("Replace your login for {site}?"),
            "Saving a new one replaces what sesh has. Your agent never sees it.".to_string(),
            "Replace",
        )
    } else if how.refused {
        (
            "Login refused",
            format!("Replace your login for {site}?"),
            format!(
                "{site} didn't seem to accept the login sesh has for you. Saving a new one replaces it. Your agent never sees it."
            ),
            "Replace",
        )
    } else {
        (
            if how.task {
                "Login needed · a task is waiting"
            } else {
                "Login needed"
            },
            format!("Add your login for {site}?"),
            format!(
                "It goes straight to sesh's secret store. Your agent can use it only on {site} and never sees it.{}",
                if how.task {
                    " The task carries on once it is saved."
                } else {
                    ""
                }
            ),
            "Save",
        )
    };
    format!(
        "<p class=who>{who}</p><h1>{ask}</h1><p class=note>{note}</p>\
{}{}<details><summary>Two-factor sign-in</summary>{}</details>\
<div class=row><button id=save>{save}</button>{}<span class=exp>Expires in {mins} minute{}</span></div>",
        field("u", "User name or email", "text"),
        field("p", "Password", "password"),
        field(
            "t",
            "Authenticator key (optional: the key shown when you set up two-factor sign-in)",
            "password"
        ),
        if how.task {
            "<button id=cancel class=alt>Cancel the task</button>"
        } else if how.refused {
            "<button id=no class=alt>Keep the current one</button><button id=forget class=danger>Forget it</button>"
        } else if how.replace {
            "<button id=no class=alt>Keep the current one</button>"
        } else {
            "<button id=no class=alt>Not now</button>"
        },
        if mins == 1 { "" } else { "s" },
    )
}

/// Which of the gateway's own wordings a login card uses. `task` is the
/// card's own say (it is a waiting task's card); `refused` is the
/// gateway's (the site didn't take the stored login).
#[derive(Clone, Copy, Default)]
struct How {
    task: bool,
    refused: bool,
    /// The person asked to replace it, from their list of logins.
    replace: bool,
    /// The person answered "Not now".
    declined: bool,
    /// The person chose to forget the stored login.
    forgotten: bool,
    /// An agent's reply was still waiting when the login was saved.
    live: bool,
}

fn how(gw: &Gateway, id: &str, b: &Value) -> How {
    How {
        task: b["task"].as_bool().unwrap_or(false),
        refused: gw.browser.refused_forms.locked().contains(id),
        replace: gw.browser.replace_forms.locked().contains(id),
        declined: gw.browser.declined_forms.locked().contains(id),
        forgotten: gw.browser.forgotten_forms.locked().contains(id),
        live: false,
    }
}

/// `POST /credential-card/{id}/state`: what the card shows now.
pub(super) async fn credential_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    match form_of(&gw, &id, &b).await {
        Ok((f, site)) => {
            let now = approvals::now();
            let state = if gw.browser.forgotten_forms.locked().contains(&id) {
                "forgotten"
            } else if gw.browser.declined_forms.locked().contains(&id) {
                "declined"
            } else if f.used_at.is_some() {
                "saved"
            } else if f.expires_at <= now {
                "expired"
            } else {
                "open"
            };
            Json(json!({"state": state, "kind": "login", "site": site, "html": body(&f, &site, now, how(&gw, &id, &b))}))
                .into_response()
        }
        Err(r) => r,
    }
}

/// `POST /credential-card/{id}` with `{secret, username, password,
/// totp}`: the person's login for the card's site. It is stored by the
/// one handler every one-time form uses; what was typed is in no reply.
pub(super) async fn credential_card_save(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let (_, site) = match form_of(&gw, &id, &b).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    let text = |k: &str| b[k].as_str().unwrap_or("").to_string();
    let value =
        json!({"username": text("username"), "password": text("password"), "totp": text("totp")})
            .to_string();
    let secret = b["secret"].as_str().unwrap_or("");
    let (status, message) = super::approve::fill(&gw, &id, secret, &value, "person").await;
    if status != StatusCode::OK {
        return msg(status, message);
    }
    // An agent's reply waiting on this card hears of it, and carries on.
    let live = gw
        .turns
        .settle_card(&id, crate::relay::turns::CardEnd::Saved);
    match gw.approvals.get_form(&id).await {
        Ok(Some(f)) => Json(json!({"state": "saved", "kind": "login", "site": site,
            "html": body(&f, &site, approvals::now(), How { live, ..how(&gw, &id, &b) })}))
        .into_response(),
        _ => msg(StatusCode::OK, "Saved."),
    }
}

/// `POST /credential-card/{id}/decline`: the person doesn't want to add
/// (or replace) the login now. The card can't be used any more, nothing
/// is stored or removed, and a waiting agent is told. Recorded first.
pub(super) async fn credential_card_decline(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let (f, site) = match form_of(&gw, &id, &b).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    if f.used_at.is_some() || f.expires_at <= approvals::now() {
        return msg(StatusCode::CONFLICT, GONE);
    }
    if !audit(
        &gw,
        "person",
        Some("browser"),
        None,
        "allowed",
        format!("credential.declined browser/{}", f.name),
    )
    .await
    {
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing changed: the record of it couldn't be written.",
        );
    }
    if !matches!(gw.approvals.use_form(&id, approvals::now()).await, Ok(true)) {
        return msg(StatusCode::CONFLICT, GONE);
    }
    gw.browser.declined_forms.locked().insert(id.clone());
    gw.turns
        .settle_card(&id, crate::relay::turns::CardEnd::Declined);
    Json(json!({"state": "declined", "kind": "login", "site": site,
        "html": body(&f, &site, approvals::now(), how(&gw, &id, &b))}))
    .into_response()
}

/// `GET /google-card/{id}`: the card that connects Google.
pub(super) async fn google_card_page(Path(_id): Path<String>) -> Response {
    super::card::page(CardKind::Google, "Google needed")
}

/// Where connecting Google stands, as the Google card shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoogleShown {
    Expired,
    Declined,
    Connected,
    /// The install's Google client isn't stored: the operator's to add.
    NotSetUp,
    /// The consent link was opened, in another tab.
    Started,
    /// Not yet opened; it lasts until `until` (Unix seconds).
    Open {
        until: u64,
    },
}

impl GoogleShown {
    fn state(self) -> &'static str {
        match self {
            GoogleShown::Expired => "expired",
            GoogleShown::Declined => "declined",
            GoogleShown::Connected => "connected",
            GoogleShown::NotSetUp => "not_set_up",
            GoogleShown::Started => "started",
            GoogleShown::Open { .. } => "open",
        }
    }
}

/// The Google card in the gateway's words (specs/035 Phase 7). It asks
/// again every few seconds while it waits, so it shows "connected" once
/// the person has finished on Google's page in the other tab. It types
/// nothing and opens nothing: the link is in the reply.
pub(crate) fn google_card_of(shown: GoogleShown) -> Card {
    let card = |label: &'static str, heading: &'static str, note: &'static str| {
        Card::new(label)
            .with(Block::Heading(Line::from(heading)))
            .with(Block::Note(Line::from(note)))
    };
    match shown {
        GoogleShown::Expired => card("Google needed", "This card expired", GONE),
        GoogleShown::Declined => card(
            "Google not connected",
            "Google isn't connected",
            "Your agent carries on without it. Ask it again if you change your mind.",
        ),
        GoogleShown::Connected => card(
            "Google connected",
            "Your Google account is connected",
            "Ask again and your agent can use it.",
        ),
        GoogleShown::NotSetUp => card(
            "Not set up",
            "Google isn't set up on this sesh yet",
            "It needs a key that the whole install shares. Ask whoever runs sesh to add it:",
        )
        .with(Block::Code(Words::new(
            "sesh credential request google CLIENT_ID",
        ))),
        GoogleShown::Started => card(
            "Google needed",
            "Finish on Google's page",
            "It opened in another tab. If you closed it, ask your agent again and a new card appears.",
        )
        .poll(4),
        GoogleShown::Open { until } => card(
            "Google needed",
            "Connect your Google account?",
            "Your agent asked for your mail, calendar, contacts or documents. Use the Connect Google link \
in this reply: Google asks you what sesh may do, on its own page in a new tab. Your agent never sees your Google password.",
        )
        .with(Block::Buttons {
            actions: vec![Action {
                verb: "decline",
                label: Words::new("Not now"),
                style: Style::Alt,
                target: Target::Post {
                    path: "decline",
                    collect: &[],
                },
            }],
            expires: Some(Time::new(until as i64, TimeStyle::Relative)),
        })
        .poll(4),
    }
}

/// `POST /google-card/{id}/state`: what the card shows now. Every word
/// is the gateway's.
pub(super) async fn google_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let shown = match gw.google.consent(&id, secret) {
        None => GoogleShown::Expired,
        Some(link) if link.end == Some(crate::google::LinkEnd::Declined) => GoogleShown::Declined,
        Some(link) => {
            let connected = matches!(
                gw.google.status(&gw.secrets, &link.owner).await.as_deref(),
                Ok("connected")
            );
            if connected {
                GoogleShown::Connected
            } else if !gw.google.set_up(&gw.secrets).await {
                GoogleShown::NotSetUp
            } else if link.used {
                GoogleShown::Started
            } else {
                GoogleShown::Open {
                    until: approvals::now() + link.left.max(1),
                }
            }
        }
    };
    let html = super::card::render::card(&google_card_of(shown));
    if shown == GoogleShown::Expired {
        return Json(json!({"state": shown.state(), "html": html})).into_response();
    }
    Json(json!({"state": shown.state(), "kind": "google", "html": html})).into_response()
}

/// `POST /credential-card/{id}/forget`: on the card of a login the
/// site refused, the person drops the stored login instead of replacing
/// it. Only that card offers it. Recorded first; the card is then over,
/// and a waiting agent is told there is no login.
pub(super) async fn credential_card_forget(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let (f, site) = match form_of(&gw, &id, &b).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    if f.used_at.is_some() || f.expires_at <= approvals::now() {
        return msg(StatusCode::CONFLICT, GONE);
    }
    if !gw.browser.refused_forms.locked().contains(&id) {
        return msg(StatusCode::CONFLICT, "This card can't forget a login.");
    }
    let owner = gw.browser.site_forms.locked().get(&f.name).cloned();
    let Some((owner, _)) = owner else {
        return msg(StatusCode::FORBIDDEN, GONE);
    };
    if let Err(r) = super::logins_card::forget_login(&gw, &owner, &site).await {
        return r;
    }
    let _ = gw.approvals.use_form(&id, approvals::now()).await;
    gw.browser.forgotten_forms.locked().insert(id.clone());
    gw.turns
        .settle_card(&id, crate::relay::turns::CardEnd::Declined);
    Json(json!({"state": "forgotten", "kind": "login", "site": site,
        "html": body(&f, &site, approvals::now(), how(&gw, &id, &b))}))
    .into_response()
}

/// `POST /google-card/{id}/decline`: the person doesn't want to
/// connect Google now. The link can't be used any more, and a waiting
/// agent is told. Recorded first: if the record can't be written,
/// nothing changes and the link still works (specs/035 FR-021).
pub(super) async fn google_card_decline(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let open = gw
        .google
        .consent(&id, secret)
        .is_some_and(|l| !l.used && l.end.is_none());
    if !open {
        return msg(StatusCode::CONFLICT, GONE);
    }
    if !audit(
        &gw,
        "person",
        Some("google"),
        None,
        "allowed",
        "google.consent declined, by its owner".to_string(),
    )
    .await
    {
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing changed: the record of it couldn't be written.",
        );
    }
    if !gw.google.decline(&id, secret) {
        return msg(StatusCode::CONFLICT, GONE);
    }
    gw.turns
        .settle_card(&id, crate::relay::turns::CardEnd::Declined);
    msg(StatusCode::OK, "Not connected.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::calls::tests::gateway;
    use crate::relay::turns::CardEnd;
    use crate::schedule::tests::scope;
    use sesh_core::GatewaySettings;
    use std::time::Duration;

    async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router(gw);
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    /// A card's path on the test listener, and its secret.
    fn parts(card: &str) -> (String, String) {
        let (at, secret) = card.split_once('#').unwrap();
        let path = at.trim_start_matches("http://127.0.0.1:7002");
        (path.to_string(), secret.to_string())
    }

    async fn ask(url: &str, path: &str, b: Value) -> (u16, Value) {
        let r = reqwest::Client::new()
            .post(format!("{url}{path}"))
            .json(&b)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    fn key(owner: &str, site: &str) -> String {
        sesh_core::credential_key(
            "browser",
            &crate::browser::sites::credential_name(owner, site),
        )
    }

    #[tokio::test]
    async fn a_login_is_typed_in_the_card_stored_once_and_echoed_nowhere() {
        // specs/033 US1, FR-004..FR-009.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = login_card(&gw, "ana", "fake-bank.test", false)
            .await
            .unwrap();
        let (path, secret) = parts(&card);
        // The shell holds nothing of the card.
        let shell = reqwest::get(format!("{url}{path}")).await.unwrap();
        assert!(
            crate::pages::framed_page(&path),
            "only the chat may frame it"
        );
        let html = shell.text().await.unwrap();
        assert!(
            !html.contains("fake-bank") && !html.contains("ana"),
            "{html}"
        );

        // Without the secret a card says one thing, whatever is wrong.
        for (p, s) in [
            (path.clone(), "wrong".to_string()),
            ("/credential-card/nope".to_string(), secret.clone()),
        ] {
            let (status, v) = ask(&url, &format!("{p}/state"), json!({"secret": s})).await;
            assert_eq!((status, v["message"].as_str()), (403, Some(GONE)));
            let (status, _) = ask(
                &url,
                &p,
                json!({"secret": s, "username": "a", "password": "b"}),
            )
            .await;
            assert_eq!(status, 403);
        }

        let (status, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        let words = v["html"].as_str().unwrap();
        assert_eq!((status, v["state"].as_str()), (200, Some("open")));
        assert!(
            words.contains("Add your login for <bdi>fake-bank.test</bdi>?")
                && words.contains("Expires in 15 minutes")
                && words.contains(">Save<")
                && !words.contains("Cancel the task"),
            "{words}"
        );

        let save = |user: &str, pass: &str, totp: &str| {
            ask(
                &url,
                &path,
                json!({"secret": secret, "username": user, "password": pass, "totp": totp}),
            )
        };
        assert_eq!(save("ana", "", "").await.0, 400, "a password is needed");
        assert_eq!(save("ana", "hunter2-x", "not base32!").await.0, 400);
        assert_eq!(
            gw.secrets.get(&key("ana", "fake-bank.test")).await.unwrap(),
            None
        );
        let (status, v) = save("ana", "hunter2-x", "").await;
        assert_eq!((status, v["state"].as_str()), (200, Some("saved")), "{v}");
        assert!(!v.to_string().contains("hunter2-x"), "{v}");
        let stored: Value = serde_json::from_str(
            &gw.secrets
                .get(&key("ana", "fake-bank.test"))
                .await
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(stored["password"], "hunter2-x");
        // Once: the same card stores nothing more, and shows no field.
        assert_ne!(save("ana", "other-pass", "").await.0, 200);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        let words = v["html"].as_str().unwrap();
        assert!(
            v["state"] == "saved" && !words.contains("<input") && !words.contains("hunter2"),
            "{v}"
        );
        // The record names the credential and never its value.
        let e = gw.audit.entries();
        assert!(
            e.iter().any(|x| x
                .reason
                .as_deref()
                .is_some_and(|r| r.starts_with("credential.fill browser/"))),
            "{e:?}"
        );
        assert!(!format!("{e:?}").contains("hunter2-x"));
    }

    #[tokio::test]
    async fn nothing_is_saved_when_the_record_of_it_cant_be_written() {
        // FR-008: audited first.
        let gw = Arc::new(gateway(Audit::failing_after(0), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = login_card(&gw, "ana", "fake-bank.test", false)
            .await
            .unwrap();
        let (path, secret) = parts(&card);
        let (status, _) = ask(
            &url,
            &path,
            json!({"secret": secret, "username": "ana", "password": "hunter2-x", "totp": ""}),
        )
        .await;
        assert_eq!(status, 503);
        assert_eq!(
            gw.secrets.get(&key("ana", "fake-bank.test")).await.unwrap(),
            None
        );
        // The card is still good once the record can be written.
        let f = gw
            .approvals
            .get_form(path.rsplit('/').next().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(f.used_at, None);
    }

    #[tokio::test]
    async fn an_expired_card_and_a_refused_login_say_so_in_the_gateways_words() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let f = Form {
            id: "f1".into(),
            connector: "browser".into(),
            name: "n".into(),
            secret_sha256: String::new(),
            created_at: 0,
            expires_at: 100,
            used_at: None,
        };
        let old = body(&f, "x.org", 100, How::default());
        assert!(
            old.contains("This card expired") && !old.contains("<input"),
            "{old}"
        );
        let refused = body(
            &f,
            "x.org",
            40,
            How {
                refused: true,
                ..How::default()
            },
        );
        assert!(
            refused.contains("Replace your login for <bdi>x.org</bdi>?")
                && refused.contains(">Replace<")
                && refused.contains("Expires in 1 minute<"),
            "{refused}"
        );
        // Which wording is the gateway's to say, by the card's own id.
        let card = login_card(&gw, "ana", "x.org", true).await.unwrap();
        let id = parts(&card).0.rsplit('/').next().unwrap().to_string();
        assert!(how(&gw, &id, &json!({})).refused);
        assert!(!how(&gw, "another", &json!({"refused": true})).refused);
    }

    #[tokio::test]
    async fn a_missing_login_gets_one_card_a_site_only_in_the_owners_chat_turn() {
        // FR-001..FR-003.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let ana = scope("ana");
        let missing = || crate::browser::missing_login(&gw, &ana, "anabot", "fake-bank.test");
        // Outside a chat turn: no card, the operator's command.
        let why = missing().await.unwrap();
        assert!(why.contains("sesh browser login"), "{why}");
        assert!(gw.turns.take_cards("anabot").is_empty());
        let turn = gw.turns.begin("anabot", None);
        let why = missing().await.unwrap();
        assert!(
            why.contains("a card in this reply") && !why.contains("/credential-card/"),
            "the agent is told of a card, never its address: {why}"
        );
        assert_eq!(missing().await.unwrap(), why, "asked twice, one card");
        let cards = gw.turns.take_cards("anabot");
        assert_eq!(cards.len(), 1, "{cards:?}");
        assert!(cards[0].contains("/credential-card/") && cards[0].contains('#'));
        // What the person did with it is told to the agent's waiting
        // reply once, in the gateway's words.
        let id = parts(&cards[0]).0.rsplit('/').next().unwrap().to_string();
        let waiting = gw.turns.wait_cards("anabot", Duration::from_secs(5));
        let answer = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            gw.turns.settle_card(&id, CardEnd::Declined)
        };
        let (told, live) = tokio::join!(waiting, answer);
        assert!(live, "a reply was waiting");
        assert_eq!(
            told,
            vec![(
                "the login for fake-bank.test".to_string(),
                Some(CardEnd::Declined)
            )]
        );
        assert!(
            gw.turns
                .wait_cards("anabot", Duration::from_secs(5))
                .await
                .is_empty()
        );
        let why = missing().await.unwrap();
        assert!(why.contains("chose not to add one"), "{why}");
        // No more than CARDS_MAX in a turn.
        for i in 0..5 {
            let site = format!("site{i}.test");
            let _ = crate::browser::missing_login(&gw, &ana, "anabot", &site).await;
        }
        assert_eq!(
            gw.turns.take_cards("anabot").len(),
            crate::relay::turns::CARDS_MAX - 1
        );
        // Nobody answers: the wait ends at its limit and says so.
        let told = gw
            .turns
            .wait_cards("anabot", Duration::from_millis(30))
            .await;
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told.iter().all(|(_, end)| end.is_none()));
        // A turn's cards end with it.
        drop(turn);
        assert!(gw.turns.take_cards("anabot").is_empty());
    }

    #[tokio::test]
    async fn the_google_card_types_nothing_and_says_where_things_stand() {
        // specs/033 US2 and US3.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = google_card(&gw, "ana");
        let (path, secret) = parts(&card);
        assert!(path.starts_with("/google-card/"), "{path}");
        assert!(crate::pages::framed_page(&path));
        let html = reqwest::get(format!("{url}{path}"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!html.contains("ana") && !html.contains("<input"), "{html}");
        let at = format!("{path}/state");
        let state = |s: &str| ask(&url, &at, json!({"secret": s}));
        let (_, v) = state("wrong").await;
        assert_eq!(v["state"], "expired", "{v}");
        // The install's Google client isn't stored: the person is told
        // whom to ask, and can set nothing.
        let (_, v) = state(&secret).await;
        let words = v["html"].as_str().unwrap();
        assert_eq!(v["state"], "not_set_up");
        assert!(
            words.contains("sesh credential request google CLIENT_ID")
                && !words.contains("<input")
                && !words.contains("<a "),
            "{words}"
        );
        gw.secrets.put("GOOGLE__CLIENT_ID", "cid").await.unwrap();
        gw.secrets.put("GOOGLE__CLIENT_SECRET", "cs").await.unwrap();
        let (_, v) = state(&secret).await;
        let words = v["html"].as_str().unwrap();
        assert_eq!(v["state"], "open");
        assert!(
            words.contains("Connect your Google account?")
                && !words.contains("<a ")
                && !words.contains("<input")
                && !words.contains("cid"),
            "{words}"
        );
        // specs/035: on the card model. The card script declines by the
        // button's verb, asks again every four seconds while it waits,
        // and shows the expiry in the person's words.
        assert!(
            words.contains(
                "<button type=button data-act=decline data-path=decline class=alt>Not now</button>"
            ) && words.starts_with("<div id=card data-poll=4><p class=who>Google needed</p>")
                && words.contains("data-style=relative"),
            "{words}"
        );
        let html = |s| super::super::card::render::card(&google_card_of(s));
        for done in [
            GoogleShown::Expired,
            GoogleShown::Declined,
            GoogleShown::Connected,
            GoogleShown::NotSetUp,
        ] {
            assert!(!html(done).contains("data-poll"), "{done:?}");
        }
        assert!(html(GoogleShown::Started).contains("data-poll=4"));
    }

    #[tokio::test]
    async fn not_now_stores_nothing_ends_the_card_and_is_recorded() {
        // specs/033 FR-015.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = login_card(&gw, "ana", "fake-bank.test", false)
            .await
            .unwrap();
        let (path, secret) = parts(&card);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert!(v["html"].as_str().unwrap().contains(">Not now<"), "{v}");
        let no = format!("{path}/decline");
        assert_eq!(ask(&url, &no, json!({"secret": "wrong"})).await.0, 403);
        let (status, v) = ask(&url, &no, json!({"secret": secret})).await;
        assert_eq!(
            (status, v["state"].as_str()),
            (200, Some("declined")),
            "{v}"
        );
        let words = v["html"].as_str().unwrap();
        assert!(
            words.contains("No login added for <bdi>fake-bank.test</bdi>")
                && !words.contains("<input"),
            "{words}"
        );
        // The card is over: nothing can be saved through it.
        let (status, _) = ask(
            &url,
            &path,
            json!({"secret": secret, "username": "ana", "password": "hunter2-x", "totp": ""}),
        )
        .await;
        assert_ne!(status, 200);
        assert_eq!(
            gw.secrets.get(&key("ana", "fake-bank.test")).await.unwrap(),
            None
        );
        assert_eq!(ask(&url, &no, json!({"secret": secret})).await.0, 409);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert_eq!(v["state"], "declined");
        let e = gw.audit.entries();
        assert!(
            e.iter().any(|x| x
                .reason
                .as_deref()
                .is_some_and(|r| r.starts_with("credential.declined browser/"))),
            "{e:?}"
        );
        // A refused login's card keeps what is stored.
        gw.secrets.put(&key("ana", "x.org"), "{}").await.unwrap();
        let card = login_card(&gw, "ana", "x.org", true).await.unwrap();
        let (path, secret) = parts(&card);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains(">Keep the current one<"),
            "{v}"
        );
        let (_, v) = ask(&url, &format!("{path}/decline"), json!({"secret": secret})).await;
        assert!(v["html"].as_str().unwrap().contains("is unchanged"), "{v}");
        assert!(
            gw.secrets
                .get(&key("ana", "x.org"))
                .await
                .unwrap()
                .is_some()
        );

        // With the audit log down, nothing changes.
        let gw = Arc::new(gateway(Audit::failing_after(0), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = login_card(&gw, "ana", "fake-bank.test", false)
            .await
            .unwrap();
        let (path, secret) = parts(&card);
        let (status, _) = ask(&url, &format!("{path}/decline"), json!({"secret": secret})).await;
        assert_eq!(status, 503);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert_eq!(v["state"], "open");
    }

    #[tokio::test]
    async fn google_can_be_declined_and_the_link_is_then_dead() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        gw.secrets.put("GOOGLE__CLIENT_ID", "cid").await.unwrap();
        gw.secrets.put("GOOGLE__CLIENT_SECRET", "cs").await.unwrap();
        let url = serve(gw.clone()).await;
        let card = google_card(&gw, "ana");
        let (path, secret) = parts(&card);
        let at = format!("{path}/state");
        let (_, v) = ask(&url, &at, json!({"secret": secret})).await;
        assert!(v["html"].as_str().unwrap().contains(">Not now<"), "{v}");
        let no = format!("{path}/decline");
        assert_eq!(ask(&url, &no, json!({"secret": "wrong"})).await.0, 409);
        assert_eq!(ask(&url, &no, json!({"secret": secret})).await.0, 200);
        let (_, v) = ask(&url, &at, json!({"secret": secret})).await;
        assert_eq!(v["state"], "declined", "{v}");
        // The consent link behind the card no longer starts anything.
        let start = path.replace("/google-card/", "/google/start/");
        assert_eq!(ask(&url, &start, json!({"secret": secret})).await.0, 403);
    }

    #[tokio::test]
    async fn declining_google_is_recorded_first_and_nothing_ends_without_the_record() {
        // specs/035 FR-021: with the audit log down, declining changes
        // nothing: the consent link still works and no waiting agent is
        // told the person declined.
        let gw = Arc::new(gateway(Audit::failing_after(0), GatewaySettings::default()));
        gw.secrets.put("GOOGLE__CLIENT_ID", "cid").await.unwrap();
        gw.secrets.put("GOOGLE__CLIENT_SECRET", "cs").await.unwrap();
        let url = serve(gw.clone()).await;
        let card = google_card(&gw, "ana");
        gw.turns.note_card("agent-ana", "google", "Google", &card);
        let (path, secret) = parts(&card);
        let no = format!("{path}/decline");
        assert_eq!(ask(&url, &no, json!({"secret": secret})).await.0, 503);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert_eq!(v["state"], "open", "{v}");
        assert_eq!(gw.turns.card_end("agent-ana", "google"), None);
        let id = path.trim_start_matches("/google-card/");
        let link = gw.google.consent(id, &secret).unwrap();
        assert!(!link.used && link.end.is_none());
        // A wrong secret is still refused before anything is recorded.
        assert_eq!(ask(&url, &no, json!({"secret": "wrong"})).await.0, 409);

        // With the record written, the decline ends the card.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let card = google_card(&gw, "ana");
        gw.turns.note_card("agent-ana", "google", "Google", &card);
        let (path, secret) = parts(&card);
        let no = format!("{path}/decline");
        assert_eq!(ask(&url, &no, json!({"secret": secret})).await.0, 200);
        assert_eq!(
            gw.turns.card_end("agent-ana", "google"),
            Some(CardEnd::Declined)
        );
        assert!(gw.audit.entries().iter().any(|e| {
            e.reason
                .as_deref()
                .is_some_and(|r| r.starts_with("google.consent declined"))
        }));
        assert_eq!(ask(&url, &no, json!({"secret": secret})).await.0, 409);
    }

    #[tokio::test]
    async fn a_person_lists_replaces_and_forgets_only_their_own_logins() {
        // specs/033 US5.
        use crate::schedule::store::Page;
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        // Saving on a card lists the site, with no login in the list.
        for (owner, site) in [
            ("ana", "fake-bank.test"),
            ("ana", "ferries.example"),
            ("ben", "bens.example"),
        ] {
            let (path, secret) = parts(&login_card(&gw, owner, site, false).await.unwrap());
            let (status, _) = ask(
                &url,
                &path,
                json!({"secret": secret, "username": "u", "password": "hunter2-x", "totp": ""}),
            )
            .await;
            assert_eq!(status, 200);
        }
        let (path, secret) = parts(&crate::pages::logins_card(&gw, "ana").await.unwrap());
        assert!(crate::pages::framed_page(&path));
        let shell = reqwest::get(format!("{url}{path}"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            !shell.contains("fake-bank") && !shell.contains("ana"),
            "{shell}"
        );
        let state = format!("{path}/state");
        let act = format!("{path}/act");
        let (_, v) = ask(&url, &state, json!({"secret": secret})).await;
        let words = v["html"].as_str().unwrap();
        assert!(
            words.contains("<b>fake-bank.test</b>")
                && words.contains("<b>ferries.example</b>")
                && words.contains("by you")
                && !words.contains("bens.example")
                && !words.contains("hunter2")
                && !words.contains("Google"),
            "{words}"
        );
        // Another page's grant, a wrong secret and another person's site
        // get nothing.
        assert_eq!(ask(&url, &state, json!({"secret": "wrong"})).await.0, 403);
        let (g, s2) = gw
            .schedules
            .grant_for("ana", Page::Memories, 600, approvals::now())
            .await
            .unwrap();
        assert_eq!(
            ask(
                &url,
                &format!("/logins-card/{g}/state"),
                json!({"secret": s2})
            )
            .await
            .0,
            403
        );
        let bens = json!({"secret": secret, "action": "forget", "site": "bens.example"});
        assert_eq!(ask(&url, &act, bens).await.0, 404);
        assert!(
            gw.secrets
                .get(&key("ben", "bens.example"))
                .await
                .unwrap()
                .is_some()
        );

        // Replace: the frame becomes that site's card, in the words for it.
        let (status, v) = ask(
            &url,
            &act,
            json!({"secret": secret, "action": "replace", "site": "ferries.example"}),
        )
        .await;
        assert_eq!(status, 200, "{v}");
        let (card, card_secret) = (v["card"].as_str().unwrap(), v["secret"].as_str().unwrap());
        // specs/035: the card script sends the row's id, and takes the
        // frame to the answer's `replace` address, a login card.
        assert_eq!(
            v["replace"]["address"].as_str().unwrap(),
            format!("{card}#{card_secret}")
        );
        let (status, by_id) = ask(
            &url,
            &act,
            json!({"secret": secret, "action": "replace", "id": "ferries.example"}),
        )
        .await;
        assert_eq!(status, 200, "{by_id}");
        assert!(
            by_id["replace"]["address"]
                .as_str()
                .unwrap()
                .starts_with("/credential-card/"),
            "{by_id}"
        );
        let shell_words = words.to_string();
        assert!(
            shell_words.contains("data-act=replace data-replace=/credential-card/ data-path=act")
                && shell_words.contains("<div class=item data-id=ferries.example>"),
            "{shell_words}"
        );
        let (_, shown) = ask(
            &url,
            &format!("{card}/state"),
            json!({"secret": card_secret}),
        )
        .await;
        let words = shown["html"].as_str().unwrap();
        assert!(
            words.contains("Replace your login for <bdi>ferries.example</bdi>?")
                && words.contains(">Keep the current one<")
                && !words.contains("didn't seem to accept")
                && !words.contains("Forget it"),
            "{words}"
        );
        // Only a refused login's card can forget.
        assert_eq!(
            ask(
                &url,
                &format!("{card}/forget"),
                json!({"secret": card_secret})
            )
            .await
            .0,
            409
        );

        // Forget: recorded, gone from the store and the list.
        let (status, v) = ask(
            &url,
            &act,
            json!({"secret": secret, "action": "forget", "site": "fake-bank.test"}),
        )
        .await;
        assert_eq!(status, 200, "{v}");
        assert!(
            !v["html"].as_str().unwrap().contains("fake-bank.test"),
            "{v}"
        );
        assert_eq!(
            gw.secrets.get(&key("ana", "fake-bank.test")).await.unwrap(),
            None
        );
        assert!(
            gw.secrets
                .get(&key("ana", "ferries.example"))
                .await
                .unwrap()
                .is_some()
        );
        let e = gw.audit.entries();
        assert!(
            e.iter().any(|x| x
                .reason
                .as_deref()
                .is_some_and(|r| r.starts_with("credential.forgotten browser/"))),
            "{e:?}"
        );
        assert_eq!(
            ask(&url, &act, json!({"secret": secret, "action": "nope"}))
                .await
                .0,
            400
        );

        // With the audit log down, nothing is forgotten.
        let gw = Arc::new(gateway(Audit::failing_after(0), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        gw.secrets.put(&key("ana", "x.org"), "{}").await.unwrap();
        gw.logins
            .saved("ana", "x.org", "operator", 1)
            .await
            .unwrap();
        let (path, secret) = parts(&crate::pages::logins_card(&gw, "ana").await.unwrap());
        let (status, _) = ask(
            &url,
            &format!("{path}/act"),
            json!({"secret": secret, "action": "forget", "site": "x.org"}),
        )
        .await;
        assert_eq!(status, 503);
        assert!(
            gw.secrets
                .get(&key("ana", "x.org"))
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_refused_logins_card_can_forget_it_and_the_agent_is_told() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        gw.secrets.put(&key("ana", "x.org"), "{}").await.unwrap();
        gw.logins.saved("ana", "x.org", "person", 1).await.unwrap();
        let _turn = gw.turns.begin("anabot", None);
        let card = login_card(&gw, "ana", "x.org", true).await.unwrap();
        gw.turns
            .note_card("anabot", "x.org", "a new login for x.org", &card);
        let (path, secret) = parts(&card);
        let (_, v) = ask(&url, &format!("{path}/state"), json!({"secret": secret})).await;
        assert!(v["html"].as_str().unwrap().contains(">Forget it<"), "{v}");
        let forget = format!("{path}/forget");
        assert_eq!(ask(&url, &forget, json!({"secret": "wrong"})).await.0, 403);
        let (status, v) = ask(&url, &forget, json!({"secret": secret})).await;
        assert_eq!(
            (status, v["state"].as_str()),
            (200, Some("forgotten")),
            "{v}"
        );
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("sesh no longer has a login for <bdi>x.org</bdi>"),
            "{v}"
        );
        assert_eq!(gw.secrets.get(&key("ana", "x.org")).await.unwrap(), None);
        assert!(!gw.logins.has("ana", "x.org").await.unwrap());
        assert_eq!(ask(&url, &forget, json!({"secret": secret})).await.0, 409);
        assert_eq!(
            gw.turns.wait_cards("anabot", Duration::from_secs(5)).await,
            vec![("a new login for x.org".to_string(), Some(CardEnd::Declined))]
        );
    }

    #[tokio::test]
    async fn the_logins_card_is_shown_only_in_the_owners_chat_turn_and_nothing_waits_for_it() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let ana = scope("ana");
        let none = json!({});
        let call = || crate::browser::call(&gw, &ana, "anabot", "logins", &none);
        let why = call().await.unwrap_err();
        assert!(why.contains("only in a chat with the person"), "{why}");
        let _turn = gw.turns.begin("anabot", None);
        gw.logins.saved("ana", "x.org", "person", 1).await.unwrap();
        let said = call().await.unwrap();
        // specs/035 FR-001: the person was told, and the agent is given
        // the sites the card lists.
        assert_eq!(said["note"], crate::relay::lines::SHOWN);
        assert_eq!(
            crate::connectors::summary_rows(&said)["sites"],
            json!(["x.org"])
        );
        assert_eq!(call().await.unwrap(), said);
        let cards = gw.turns.take_cards("anabot");
        assert_eq!(cards.len(), 1, "one card: {cards:?}");
        assert!(cards[0].contains("/logins-card/") && cards[0].contains('#'));
        let started = std::time::Instant::now();
        assert!(
            gw.turns
                .wait_cards("anabot", Duration::from_secs(30))
                .await
                .is_empty()
        );
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
