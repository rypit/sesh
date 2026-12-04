//! The "Your logins" card (specs/033 US5, ADR 0039), on the approvals
//! listener: what sesh keeps for a person, by name only, with a way to
//! replace or forget each. It is shown in a frame in the chat, opened by
//! a grant bound to that person and this page. No agent reaches it, and
//! it never shows a stored value.

use super::*;
use crate::schedule::store::Page;

/// How long the card's grant lasts: a page with buttons, shown in the
/// chat, gets an hour, like the memory card.
pub const LOGINS_SECS: u64 = 3600;

/// The card's address for `owner`: a new grant, its secret in the
/// fragment.
pub async fn logins_card(gw: &Gateway, owner: &str) -> Option<String> {
    let (grant, secret) = gw
        .schedules
        .grant_for(owner, Page::Logins, LOGINS_SECS, approvals::now())
        .await
        .ok()?;
    Some(format!(
        "{}/logins-card/{grant}#{secret}",
        gw.settings.approvals_base_url.trim_end_matches('/')
    ))
}

async fn owner_of(gw: &Gateway, grant: &str, b: &Value) -> Result<String, Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .schedules
        .grant_owner_for(grant, secret, Page::Logins, approvals::now())
        .await
    {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(msg(
            StatusCode::FORBIDDEN,
            "This card expired. Ask your agent to show your logins again.",
        )),
        Err(_) => Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Your logins are unavailable.",
        )),
    }
}

/// `GET /logins-card/{grant}`: the card's shell.
pub(super) async fn logins_card_page(Path(_grant): Path<String>) -> Response {
    super::card::legacy_shell("Your logins", "", LIST_JS)
}

/// Forgetting takes a second tap, in place: a frame can't ask with a
/// dialog. Replacing turns the frame into that site's login card.
const LIST_JS: &str = r##"const secret = location.hash.slice(1), base = location.pathname;
function show(s, t) {
  document.getElementById("body").innerHTML = t.html || "";
  say(t.html ? (t.message || "") : (t.message || ("Error " + s)));
  // The day it was saved, in the reader's own calendar.
  for (const t of document.querySelectorAll("time[data-at]"))
    t.textContent = new Date(Number(t.dataset.at) * 1000).toLocaleDateString(undefined, {day: "numeric", month: "long", year: "numeric"});
  for (const b of document.querySelectorAll("button[data-act]")) b.addEventListener("click", async () => {
    const row = b.closest(".item"), act = b.dataset.act, site = b.dataset.site || "";
    if (act === "ask") {
      row.querySelector(".sp").hidden = true; row.querySelector(".sure").hidden = false; return tell();
    }
    if (act === "keep") {
      row.querySelector(".sp").hidden = false; row.querySelector(".sure").hidden = true; return tell();
    }
    for (const x of document.querySelectorAll("button")) x.disabled = true;
    const [s2, t2] = await post(base + "/act", {secret, action: act, site});
    if (t2.card) { location.replace(t2.card + "#" + t2.secret); return; }
    show(s2, t2);
  });
  tell();
}
post(base + "/state", {secret}).then(([s, t]) => show(s, t));"##;

/// The list, in the gateway's words: host names it validated when they
/// were saved, and nothing of a login.
async fn list(gw: &Gateway, owner: &str) -> Result<String, Response> {
    let unavailable = || {
        msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Your logins are unavailable.",
        )
    };
    let sites = gw.logins.list(owner).await.map_err(|_| unavailable())?;
    let google = matches!(
        gw.google.status(&gw.secrets, owner).await.as_deref(),
        Ok("connected")
    );
    let mut rows = String::new();
    for l in &sites {
        let site = escape(&l.site, FieldKind::Text);
        let by = if l.saved_by == "person" {
            " by you"
        } else {
            " by the operator"
        };
        rows.push_str(&format!(
            "<div class=item><div><b><bdi>{site}</bdi></b><small>Saved <time data-at={}></time>{by}</small></div>\
<div class=sp><button class='sm alt' data-act=replace data-site='{site}'>Replace</button>\
<button class='sm danger' data-act=ask>Forget</button></div>\
<div class=sure hidden><small>Forget this login? Your agent can't log in there until you add one again.</small>\
<button class='sm sure-go' data-act=forget data-site='{site}'>Forget it</button>\
<button class='sm alt' data-act=keep>Keep</button></div></div>",
            l.saved_at
        ));
    }
    if google {
        rows.push_str(
            "<div class=item><div><b>Google</b><small>Connected: mail, calendar, contacts and documents, as you allowed</small></div>\
<div class=sp><button class='sm danger' data-act=ask>Disconnect</button></div>\
<div class=sure hidden><small>Disconnect Google? Your agent can't use it until you connect it again.</small>\
<button class='sm sure-go' data-act=disconnect>Disconnect</button>\
<button class='sm alt' data-act=keep>Keep</button></div></div>",
        );
    }
    if rows.is_empty() {
        return Ok(
            "<p class=who>Your logins</p><h1>sesh keeps no login for you</h1>\
<p class=note>When your agent needs one, it asks you on a card in the chat.</p>"
                .into(),
        );
    }
    Ok(format!(
        "<p class=who>Your logins</p><h1>What sesh keeps for you</h1>\
<p class=note>Your agent can use each only on its own site, and never sees it.</p>{rows}"
    ))
}

/// `POST /logins-card/{grant}/state`: the list now.
pub(super) async fn logins_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match list(&gw, &owner).await {
        Ok(html) => Json(json!({"html": html})).into_response(),
        Err(r) => r,
    }
}

/// Forgets `owner`'s login for `site`: recorded first, then deleted from
/// the secret store and from the list. The record names the credential,
/// never a value.
pub(super) async fn forget_login(gw: &Gateway, owner: &str, site: &str) -> Result<(), Response> {
    let name = crate::browser::sites::credential_name(owner, site);
    if !audit(
        gw,
        "person",
        Some("browser"),
        None,
        "allowed",
        format!("credential.forgotten browser/{name}, by its owner"),
    )
    .await
    {
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing changed: the record of it couldn't be written.",
        ));
    }
    let gone = gw
        .secrets
        .delete(&sesh_core::credential_key("browser", &name))
        .await
        .is_ok()
        && gw.logins.remove(owner, site).await.is_ok();
    if !gone {
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "The secret store is unavailable; nothing was forgotten.",
        ));
    }
    Ok(())
}

/// `POST /logins-card/{grant}/act` with `{action, site?}`: `forget` or
/// `replace` one of the person's own listed sites, or `disconnect`
/// Google. A site that isn't in the person's list is refused: the card
/// can't name another.
pub(super) async fn logins_card_act(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let site = b["site"].as_str().unwrap_or("");
    let action = b["action"].as_str().unwrap_or("");
    if matches!(action, "forget" | "replace")
        && !matches!(gw.logins.has(&owner, site).await, Ok(true))
    {
        return msg(StatusCode::NOT_FOUND, "That login is no longer there.");
    }
    let message = match action {
        "forget" => {
            if let Err(r) = forget_login(&gw, &owner, site).await {
                return r;
            }
            "Forgotten."
        }
        "replace" => {
            return match super::credential_card::replace_form(&gw, &owner, site).await {
                Some((id, secret)) => {
                    Json(json!({"card": format!("/credential-card/{id}"), "secret": secret}))
                        .into_response()
                }
                None => msg(StatusCode::SERVICE_UNAVAILABLE, "Forms are unavailable."),
            };
        }
        "disconnect" => {
            if !audit(
                &gw,
                "person",
                Some("google"),
                None,
                "allowed",
                format!("google.disconnected {owner}, by its owner"),
            )
            .await
            {
                return msg(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Nothing changed: the record of it couldn't be written.",
                );
            }
            if gw
                .google
                .disconnect(&gw.settings.upstreams, &gw.secrets, &owner)
                .await
                .is_err()
            {
                return msg(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The secret store is unavailable; Google is still connected.",
                );
            }
            "Google is disconnected."
        }
        _ => return msg(StatusCode::BAD_REQUEST, "unknown action"),
    };
    match list(&gw, &owner).await {
        Ok(html) => Json(json!({"html": html, "message": message})).into_response(),
        Err(r) => r,
    }
}
