//! The "Your logins" card (specs/033 US5, ADR 0039), on the approvals
//! listener: what sesh keeps for a person, by name only, with a way to
//! replace or forget each. It is shown in a frame in the chat, opened by
//! a grant bound to that person and this page. No agent reaches it, and
//! it never shows a stored value.

use super::card::words::{Host, Line, Outside, Slot, Time, TimeStyle, Words};
use super::card::{Action, Block, Card, CardKind, Row, RowId, Style, Target};
use super::*;
use crate::browser::logins::SiteLogin;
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
    card::page(CardKind::Logins, LABEL)
}

const LABEL: Words = Words::new("Your logins");

/// The card (specs/035 Phase 7): each stored login by its site's host
/// name, which was validated when it was saved, when and by whom; a way
/// to replace it (the frame becomes that site's login card) or forget it
/// (a second tap, in place); and Google, if it is connected. Nothing of
/// a login is on it.
pub(crate) fn card_of(sites: &[SiteLogin], google: bool) -> Card {
    if sites.is_empty() && !google {
        return Card::new(CardKind::Logins, LABEL)
            .with(Block::Heading(Line::from("sesh keeps no login for you")))
            .with(Block::Note(Line::from(
                "When your agent needs one, it asks you on a card in the chat.",
            )));
    }
    let mut rows: Vec<Row> = sites.iter().map(site_row).collect();
    if google {
        rows.push(Row {
            title: Line::from("Google"),
            sub: Some(Line::from(
                "Connected: mail, calendar, contacts and documents, as you allowed",
            )),
            actions: vec![Action {
                verb: "disconnect",
                label: Words::new("Disconnect"),
                style: Style::Danger {
                    ask: Words::new(
                        "Disconnect Google? Your agent can't use it until you connect it again.",
                    ),
                    go: Words::new("Disconnect"),
                    keep: Words::new("Keep"),
                },
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            }],
            id: None,
        });
    }
    Card::new(CardKind::Logins, LABEL)
        .with(Block::Heading(Line::from("What sesh keeps for you")))
        .with(Block::Note(Line::from(
            "Your agent can use each only on its own site, and never sees it.",
        )))
        .with(Block::List { rows, more: 0 })
}

fn site_row(l: &SiteLogin) -> Row {
    let saved = Time::new(l.saved_at as i64, TimeStyle::Date);
    let sub = if l.saved_by == "person" {
        Words::fill("Saved {} by you", vec![Slot::Time(saved)])
    } else {
        Words::fill("Saved {} by the operator", vec![Slot::Time(saved)])
    };
    // A site is a host name the gateway validated; anything else, which
    // the store never holds, is shown as outside text and can't be acted
    // on.
    let (title, id) = match Host::new(&l.site) {
        Some(h) => (
            Line::from(Words::fill("{}", vec![Slot::Host(h)])),
            RowId::new(&l.site),
        ),
        None => (Line::from(Outside::new(&l.site, 253)), None),
    };
    let actions = if id.is_some() {
        vec![
            Action {
                verb: "replace",
                label: Words::new("Replace"),
                style: Style::Small,
                target: Target::Replace {
                    path: "act",
                    kind: CardKind::SiteLogin,
                },
            },
            Action {
                verb: "forget",
                label: Words::new("Forget"),
                style: Style::Danger {
                    ask: Words::new(
                        "Forget this login? Your agent can't log in there until you add one again.",
                    ),
                    go: Words::new("Forget it"),
                    keep: Words::new("Keep"),
                },
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            },
        ]
    } else {
        Vec::new()
    };
    Row {
        title,
        sub: Some(Line::from(sub)),
        actions,
        id,
    }
}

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
    Ok(card::render::card(&card_of(&sites, google)))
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
    // The card sends the row's id; an older caller, `site`.
    let site = b["site"].as_str().or(b["id"].as_str()).unwrap_or("");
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
                    let card = format!("/credential-card/{id}");
                    Json(json!({
                        "card": card,
                        "secret": secret,
                        "replace": {"kind": "credential-card", "address": format!("{card}#{secret}")},
                    }))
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
