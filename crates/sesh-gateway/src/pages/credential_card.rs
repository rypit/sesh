//! Credential cards (specs/033, ADR 0039), on the approvals listener: a
//! card the gateway adds to a reply when a call in the person's chat
//! turn was refused for a secret that isn't stored. A website login is
//! typed in the card itself, a frame in the chat; it goes from the card
//! to the gateway and from there to the secret store, and nowhere else.
//! Every word on a card is the gateway's, except the site's host name.
//! No agent reaches any of it.

use super::*;
use crate::approvals::Form;

/// How long a card can be used (specs/033 FR-005).
pub const CARD_SECS: u64 = 900;

/// A card for `owner`'s login to `site`: a one-time form, shown in a
/// frame. Its address, with the form's secret in the fragment. The
/// caller has checked that `site` is a host name.
pub async fn login_card(gw: &Gateway, owner: &str, site: &str) -> Option<String> {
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
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    Some(format!("{base}/credential-card/{}#{secret}", f.id))
}

const CARD_JS: &str = r#"const secret = location.hash.slice(1), base = location.pathname;
async function post(path, body) {
  const r = await fetch(base + path, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  return [r.status, await r.json().catch(() => ({}))];
}
// The frame is as tall as its content: the card tells the chat a number
// and nothing else, and acts on nothing the chat sends.
const tell = () => { if (parent !== window) parent.postMessage({type: "iframe:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*"); };
const say = (m) => { document.getElementById("result").textContent = m || ""; };
function show(s, t) {
  document.getElementById("body").innerHTML = t.html || "";
  say(t.html ? "" : (t.message || ("Error " + s)));
  const save = document.getElementById("save");
  if (save) save.addEventListener("click", async () => {
    const v = (id) => document.getElementById(id).value;
    save.disabled = true;
    const [s2, t2] = await post("", {username: v("u"), password: v("p"), totp: v("t")});
    if (s2 === 200) {
      // What was typed is gone from the page as soon as it is saved.
      for (const id of ["u", "p", "t"]) document.getElementById(id).value = "";
      return show(s2, t2);
    }
    save.disabled = false;
    say(t2.message || ("Error " + s2));
  });
  tell();
}
async function load() { const [s, t] = await post("/state", {}); show(s, t); }
new ResizeObserver(tell).observe(document.body);
load();"#;

const STYLE: &str = "body{font:14px system-ui;margin:2px}#card{border:1px solid #d4d4dc;border-radius:12px;padding:14px 16px}\
.who{font-size:13px;opacity:.7;margin:0 0 2px}h1{font-size:20px;margin:0 0 8px;overflow-wrap:anywhere}\
.note{font-size:13px;opacity:.8;margin:0 0 10px}bdi{unicode-bidi:isolate}\
label{display:block;font-size:13px;margin:8px 0 0}\
input{display:block;box-sizing:border-box;width:100%;max-width:420px;min-height:38px;margin-top:3px;font-size:16px;padding:6px 10px;\
border-radius:8px;border:1px solid #9a9aa6;background:transparent;color:inherit}\
details{font-size:13px;margin-top:10px}details>summary{opacity:.75;cursor:pointer}\
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:14px 0 2px}\
button{min-height:40px;border-radius:9px;padding:8px 18px;font-size:15px;font-weight:600;border:1px solid #1b1b1f;background:#1b1b1f;color:#fff}\
.exp{font-size:13px;opacity:.7;margin-left:auto}#result{font-size:14px;margin:8px 0 0}\
@media(prefers-color-scheme:dark){body{background:#111;color:#eee}button{background:#ececf1;color:#171717;border-color:#ececf1}}";

/// `GET /credential-card/{id}`: the card's shell, for a frame in the
/// chat. It holds nothing of the request: its script asks with the
/// secret in the frame's own address. No cookie, no stored state.
pub(super) async fn credential_card(Path(_id): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>Login needed</title><style>{STYLE}</style>\
<div id=card><div id=body>Loading…</div><p id=result></p></div><script nonce={nonce}>{CARD_JS}</script>"
    );
    (super::my_schedules::headers(&nonce, true), Html(html)).into_response()
}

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
fn body(f: &Form, site: &str, now: u64) -> String {
    let site = format!("<bdi>{}</bdi>", escape(site));
    if f.used_at.is_some() {
        return format!(
            "<p class=who>Login saved</p><h1>Your login for {site} is saved</h1>\
<p class=note>Ask again and your agent can log in to {site}. It never sees the login.</p>"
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
    format!(
        "<p class=who>Login needed</p><h1>Add your login for {site}?</h1>\
<p class=note>It goes straight to sesh's secret store. Your agent can use it only on {site} and never sees it.</p>\
{}{}<details><summary>Two-factor sign-in</summary>{}</details>\
<div class=row><button id=save>Save</button><span class=exp>Expires in {mins} minute{}</span></div>",
        field("u", "User name or email", "text"),
        field("p", "Password", "password"),
        field(
            "t",
            "Authenticator key (optional: the key shown when you set up two-factor sign-in)",
            "password"
        ),
        if mins == 1 { "" } else { "s" },
    )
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
            let state = if f.used_at.is_some() {
                "saved"
            } else if f.expires_at <= now {
                "expired"
            } else {
                "open"
            };
            Json(json!({"state": state, "kind": "login", "site": site, "html": body(&f, &site, now)}))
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
    match gw.approvals.get_form(&id).await {
        Ok(Some(f)) => Json(json!({"state": "saved", "kind": "login", "site": site,
            "html": body(&f, &site, approvals::now())}))
        .into_response(),
        _ => msg(StatusCode::OK, "Saved."),
    }
}
