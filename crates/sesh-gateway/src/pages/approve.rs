//! The person's approval page and one-time credential form (contracts/approvals.md
//! and credentials.md).

use super::card::words::{Line, Outside, Time, TimeStyle};
use super::card::{Action, Block, Card, CardKind, Pick, PickInput, Style, Target};
use super::*;

/// The request's heading as the person reads it: the gateway's stored
/// text, with "Agent <id>" written as "<display name> (<id>)".
pub(super) fn heading(r: &approvals::Request, shown: Option<&str>) -> String {
    let rest = r
        .shown_text
        .strip_prefix("Agent ")
        .and_then(|t| t.strip_prefix(r.agent.as_str()))
        .filter(|t| t.starts_with(' '));
    match (shown, rest) {
        (Some(_), Some(rest)) => format!("{}{rest}", approvals::asker(shown, &r.agent)),
        _ => r.shown_text.clone(),
    }
}

/// The display name of the agent that asked, if it still exists.
fn shown_name(gw: &Gateway, r: &approvals::Request) -> Option<String> {
    approvals::display_name(&gw.agents, &r.agent)
}

pub(super) async fn approve_page(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.approvals.get(&id).await {
        Ok(Some(r)) => strict_page(
            "Approval",
            &super::card::render::card(&approval_card(
                &r,
                shown_name(&gw, &r).as_deref(),
                approvals::now(),
            )),
        ),
        Ok(None) => (StatusCode::NOT_FOUND, "no such request").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "approvals unavailable").into_response(),
    }
}

/// One request as the person reads it, on its page and on its card
/// (specs/012 contracts/approvals.md, specs/032, specs/035): the
/// gateway's question, a summary of the stored call, the buttons while
/// it waits or what became of it, and the call field by field.
///
/// `name` is the agent's display name, when the agent still exists: the
/// person sees it with the id in brackets (specs/024 FR-003). The stored
/// request is unchanged and names the id only.
pub(super) fn approval_card(r: &approvals::Request, name: Option<&str>, now: u64) -> Card {
    use crate::approvals::{fields, render};
    let (question, yes, no) = render::words(&r.connector, &r.method);
    let open = r.state == "pending" && r.expires_at > now;
    let mut c =
        Card::approval(&r.connector, "Approval Required").with(Block::Heading(question.into()));
    if open || r.state == "running" {
        c = c.poll(3);
    }
    // The request as stored: its heading names the agent, and its
    // description is the agent's.
    let asked = || Block::Note(Line::new().then(Outside::lines(&heading(r, name), 2_000)));
    let shown = r.fields.as_ref().map(fields::from_json);
    let mut look = render::Look::default();
    match &shown {
        // Nothing to summarise: the request as it was stored.
        None => c = c.with(asked()),
        Some(f) => {
            let (summary, l) = render::summary(&r.connector, &r.method, f);
            c.blocks.extend(summary);
            look = l;
        }
    }
    // specs/032 FR-007: what needs a second look says so, above the buttons.
    let warn = match (look.hidden, look.unplaced) {
        (true, true) => Some(
            "Look at this one closely: it contains hidden or look-alike characters, marked where they stand, and there is more to it than this summary shows. The details are open below.",
        ),
        (true, false) => Some(
            "Look at this one closely: it contains hidden or look-alike characters, marked where they stand. The details are open below.",
        ),
        (false, true) => Some(
            "Look at this one closely: there is more to it than this summary shows. The details are open below.",
        ),
        (false, false) => None,
    };
    if let Some(w) = warn {
        c = c.with(Block::Warn(w.into()));
    }
    let note = |w: &'static str| Block::Note(w.into());
    match r.state.as_str() {
        "pending" if open && shown.is_some() => {
            // What only the person chooses on this request (specs/022).
            let picks = r
                .choices
                .as_ref()
                .map(|c| render::choices(&fields::choices_from_json(c)))
                .unwrap_or_default();
            if !picks.is_empty() {
                c = c.with(Block::Pick(picks));
            }
            let expires = Time::new(
                i64::try_from(r.expires_at).unwrap_or(i64::MAX),
                TimeStyle::Relative,
            );
            c = c.with(Block::Buttons {
                actions: vec![
                    Action {
                        verb: "approve",
                        label: yes.into(),
                        style: Style::Main,
                        target: Target::Post {
                            path: "",
                            collect: render::CHOICE_NAMES,
                        },
                    },
                    Action {
                        verb: "deny",
                        label: no.into(),
                        style: Style::Alt,
                        target: Target::Post {
                            path: "",
                            collect: &[],
                        },
                    },
                ],
                expires: Some(expires),
            });
            if let Some(blocks) = standing(r, name) {
                c = c.with(Block::Details {
                    key: "standing",
                    summary: "Always allow or deny requests like this".into(),
                    open: false,
                    blocks,
                });
            }
        }
        "pending" if shown.is_none() => {
            c = c.with(note(
                "This request was made before an update, and can't be approved here. Ask the agent to try again.",
            ));
        }
        "pending" | "expired" => c = c.with(note("This request expired; nothing was done.")),
        "denied" => {
            c = c.with(Block::Note(
                Line::from("Denied (")
                    .then(Outside::new(
                        r.reason.as_deref().unwrap_or("denied by the person"),
                        500,
                    ))
                    .then("); nothing was done."),
            ));
        }
        "running" => c = c.with(note("Approved, and running now.")),
        "done" => {
            c = c
                .with(Block::Quote(Outside::lines(
                    r.outcome_text.as_deref().unwrap_or("Done."),
                    2_000,
                )))
                .with(note(if r.delivered_at.is_some() {
                    "The agent has been told."
                } else {
                    "The agent hasn't collected the outcome yet."
                }));
        }
        other => {
            c = c.with(Block::Note(
                Line::from("State: ").then(Outside::new(other, 40)),
            ));
        }
    }
    // specs/032 FR-006: the whole call, one tap away. Nothing has
    // happened while it waits, so it is told in the future.
    if let Some(f) = &shown {
        let (summary, said) = match r.state.as_str() {
            "pending" if open => (
                "Exactly what will be done",
                "If you approve, this call will be made with exactly these values, shown in full. Nothing has been done yet. Hidden characters appear as ⟦U+…⟧.",
            ),
            "running" | "done" => (
                "Exactly what was done",
                "The call was made with exactly these values, shown in full. Hidden characters appear as ⟦U+…⟧.",
            ),
            _ => (
                "Exactly what was asked",
                "The call would have been made with exactly these values, shown in full. Nothing was done. Hidden characters appear as ⟦U+…⟧.",
            ),
        };
        c = c.with(Block::Details {
            key: "exact",
            summary: summary.into(),
            open: warn.is_some(),
            blocks: vec![asked(), render::call(f), note(said)],
        });
    }
    c
}

/// The names of a standing rule's scope fields' controls, by their place
/// in the action's policy row.
const SCOPE_NAMES: &[&str] = &["f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7"];

/// What Always allow and Always deny collect.
const ALWAYS: &[&str] = &[
    "f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "agents", "expires",
];

/// The standing rule's offer for a request whose action has one.
fn offer_for(
    r: &approvals::Request,
) -> Option<(&'static crate::policy::Policy, crate::policy::Offer)> {
    let args = r.args.as_ref()?;
    let (row, call) = crate::policy::for_request(&r.connector, &r.method, args, r.target.as_ref())?;
    let o = crate::policy::offer(row, &call)?;
    Some((row, o))
}

/// The standing choices for a request whose action offers them (specs/015
/// contracts/approvals.md): the narrowest scope, preselected, each field's
/// widening, which agents, and until when. `name` is the agent's display
/// name, shown with its id as on the rest of the page.
fn standing(r: &approvals::Request, name: Option<&str>) -> Option<Vec<Block>> {
    let (row, o) = offer_for(r)?;
    let mut blocks = vec![];
    let mut picks = vec![];
    for (f, control) in row.scope.iter().zip(SCOPE_NAMES) {
        // Shown as the field boxes are: hidden characters marked.
        let list = |v: &[String]| -> Line {
            if v.is_empty() {
                return Line::from("none");
            }
            let mut line = Line::new();
            for (i, x) in v.iter().enumerate() {
                if i > 0 {
                    line = line.then(", ");
                }
                line = line.then(match f.kind {
                    crate::policy::Kind::Address | crate::policy::Kind::Host => {
                        Outside::address(x, 500)
                    }
                    crate::policy::Kind::Exact => Outside::new(x, 2_000),
                });
            }
            line
        };
        let (n, w) = (&o.narrow[f.name], &o.wide[f.name]);
        if n == w {
            blocks.push(Block::Note(Line::from(f.name).then(": ").and(list(n))));
        } else {
            picks.push(Pick {
                name: control,
                label: Line::from(f.name).then(":"),
                input: PickInput::One(vec![("narrow", list(n), true), ("wide", list(w), false)]),
            });
        }
    }
    picks.push(Pick {
        name: "agents",
        label: "For:".into(),
        input: PickInput::One(vec![
            (
                "this",
                Line::from("only ").then(Outside::new(&approvals::asker(name, &r.agent), 200)),
                true,
            ),
            ("all", "all my agents".into(), false),
        ]),
    });
    picks.push(Pick {
        name: "expires",
        label: "Until:".into(),
        input: PickInput::One(vec![
            ("never", "I revoke it".into(), true),
            ("30d", "30 days".into(), false),
        ]),
    });
    blocks.push(Block::Pick(picks));
    let always = |verb, label: &'static str| Action {
        verb,
        label: label.into(),
        style: Style::Small,
        target: Target::Post {
            path: "",
            collect: ALWAYS,
        },
    };
    blocks.push(Block::Buttons {
        actions: vec![
            always("always_allow", "Always allow"),
            always("always_deny", "Always deny"),
        ],
        expires: None,
    });
    Some(blocks)
}

/// A decision as the card model's controls send it (`action`, and each
/// control by its name: specs/035) in the words the deciding code reads
/// (`decision`, `choices`, `scope`, `agents`, `expires`). The scope is
/// rebuilt here from the request's own offer, so only a narrow or a
/// wide value it offered can be chosen. A body with `decision` is taken
/// as it is.
fn decision_body(r: Option<&approvals::Request>, b: &Value) -> Value {
    let Some(action) = b["action"].as_str().filter(|_| b["decision"].is_null()) else {
        return b.clone();
    };
    let mut out = json!({"secret": b["secret"], "decision": action});
    match action {
        "approve" => {
            if let Some(c) = r.and_then(|r| r.choices.as_ref()) {
                let offered = crate::approvals::fields::choices_from_json(c);
                out["choices"] = crate::approvals::render::answers(&offered, b);
            }
        }
        "always_allow" | "always_deny" => {
            if let Some((row, o)) = r.and_then(offer_for) {
                let mut scope = serde_json::Map::new();
                for (f, control) in row.scope.iter().zip(SCOPE_NAMES) {
                    let from = if b[*control] == "wide" {
                        &o.wide
                    } else {
                        &o.narrow
                    };
                    scope.insert(f.name.to_string(), json!(from[f.name]));
                }
                out["scope"] = Value::Object(scope);
            }
            out["agents"] = b["agents"].clone();
            out["expires"] = b["expires"].clone();
        }
        _ => {}
    }
    out
}

/// Saves the person's standing rule for a pending request, after checking
/// its secret and its scope, and audits it (FR-018). `Err` is the reply.
/// How the person deciding was verified: the request's own secret (the
/// approval page), or an approval card bound to its owner.
#[derive(Clone, Copy)]
pub(super) enum Proof<'a> {
    Secret(&'a str),
    Card,
}

pub(super) async fn save_rule(
    gw: &Gateway,
    r: &approvals::Request,
    proof: Proof<'_>,
    b: &Value,
    effect: crate::policy::Effect,
    via: &str,
    by: &str,
) -> Result<crate::policy::Rule, Response> {
    let now = approvals::now();
    if let Proof::Secret(secret) = proof
        && !approvals::ct_eq(&approvals::sha256_hex(secret), &r.secret_sha256)
    {
        return Err(msg(StatusCode::FORBIDDEN, "This link isn't valid."));
    }
    if r.state != "pending" {
        return Err(msg(StatusCode::CONFLICT, &format!("Already {}.", r.state)));
    }
    if r.expires_at <= now {
        return Err(msg(StatusCode::GONE, "This request expired."));
    }
    let row_call = r
        .args
        .as_ref()
        .and_then(|a| crate::policy::for_request(&r.connector, &r.method, a, r.target.as_ref()));
    let Some((row, call)) = row_call.filter(|(row, _)| row.standing) else {
        return Err(msg(
            StatusCode::BAD_REQUEST,
            "This action can't have a standing rule; approve or deny it once.",
        ));
    };
    let scope = crate::policy::chosen_from_page(row, &call, &b["scope"])
        .map_err(|why| msg(StatusCode::BAD_REQUEST, &why))?;
    let Some(owner) = gw
        .agents
        .get(&r.agent)
        .and_then(|a| crate::owners::scope(gw, &a).ok())
        .map(|s| s.owner)
    else {
        return Err(msg(
            StatusCode::FORBIDDEN,
            "This agent's owner was removed.",
        ));
    };
    let agent = match b["agents"].as_str() {
        Some("all") => None,
        _ => Some(r.agent.clone()),
    };
    let expires_at = (b["expires"] == "30d").then_some(now + 30 * 86_400);
    let rule = crate::policy::Rule {
        id: crate::policy::new_rule_id(),
        owner,
        agent,
        action: row.action.to_string(),
        scope,
        effect,
        expires_at,
        created_at: now,
        created_via: via.into(),
        created_by: by.into(),
        revoked_at: None,
        last_matched_at: None,
        version: 0,
    };
    let saved = gw.rules.insert(&rule).await.map_err(|_| {
        msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Rules are unavailable; nothing was decided.",
        )
    })?;
    if !audit(
        gw,
        &r.agent,
        Some(&r.connector),
        Some(&r.method),
        "allowed",
        format!("policy.rule {} created: {}", saved.id, saved.summary()),
    )
    .await
    {
        let _ = gw.rules.revoke(&saved.id, now).await;
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "The audit log is unavailable; nothing was decided.",
        ));
    }
    Ok(saved)
}

pub(super) async fn approve(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let req = gw.approvals.get(&id).await.ok().flatten();
    let b = decision_body(req.as_ref(), &b);
    let secret = b["secret"].as_str().unwrap_or("");
    let (approve, effect) = match b["decision"].as_str() {
        Some("approve") => (true, None),
        Some("deny") => (false, None),
        Some("always_allow") => (true, Some(crate::policy::Effect::Allow)),
        Some("always_deny") => (false, Some(crate::policy::Effect::Deny)),
        _ => {
            return msg(
                StatusCode::BAD_REQUEST,
                "decision must be approve, deny, always_allow or always_deny",
            );
        }
    };
    let mut rule = None;
    if let Some(effect) = effect {
        let Some(r) = &req else {
            return msg(StatusCode::FORBIDDEN, "This link isn't valid.");
        };
        match save_rule(&gw, r, Proof::Secret(secret), &b, effect, "page", "person").await {
            Ok(saved) => rule = Some(saved),
            Err(resp) => return resp,
        }
    }
    let resp = decide_request(&gw, &id, Proof::Secret(secret), approve, req, &b["choices"]).await;
    match rule {
        None => resp,
        Some(saved) => with_rule(resp, &saved).await,
    }
}

/// Adds the saved rule to a decision's reply (contracts/approvals.md).
async fn with_rule(resp: Response, rule: &crate::policy::Rule) -> Response {
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let mut v: Value = serde_json::from_slice(&bytes).unwrap_or(json!({}));
    v["rule"] = json!({"id": rule.id, "summary": rule.summary()});
    let what = match rule.effect {
        crate::policy::Effect::Allow => "allowed",
        crate::policy::Effect::Deny => "denied",
    };
    let m = v["message"].as_str().unwrap_or("").to_string();
    v["message"] = json!(format!("{m} From now on it's {what} without asking."));
    (status, Json(v)).into_response()
}

/// Decides one request on the person's word (specs/012), approving by
/// running it once, or denying it.
pub(super) async fn decide_request(
    gw: &Arc<Gateway>,
    id: &str,
    proof: Proof<'_>,
    approve: bool,
    req: Option<approvals::Request>,
    answers: &Value,
) -> Response {
    let gw = gw.clone();
    let id = id.to_string();
    // The person's choices (specs/022 R10), checked against what this
    // request offers before anything is decided: an answer to a choice it
    // doesn't offer is refused, whoever sent it. A denial takes none.
    let offered = req
        .as_ref()
        .and_then(|r| r.choices.as_ref())
        .map(crate::approvals::fields::choices_from_json)
        .unwrap_or_default();
    let chosen = if approve {
        match crate::approvals::fields::accept(&offered, answers) {
            Ok(v) => (!offered.is_empty()).then_some(v),
            Err(why) => return msg(StatusCode::BAD_REQUEST, &why),
        }
    } else if !answers.is_null() {
        return msg(StatusCode::BAD_REQUEST, "a denial takes no choices");
    } else {
        None
    };
    let (agent, c, m) = req
        .as_ref()
        .map(|r| {
            (
                r.agent.clone(),
                Some(r.connector.clone()),
                Some(r.method.clone()),
            )
        })
        .unwrap_or(("unknown".into(), None, None));
    let (c, m) = (c.as_deref(), m.as_deref());
    let now = approvals::now();
    let decided = match proof {
        Proof::Secret(secret) => approvals::decide(&gw.approvals, &id, secret, approve, now).await,
        Proof::Card => approvals::decide_verified(&gw.approvals, &id, approve, now).await,
    };
    match decided {
        Ok(Decided::Approved(r)) => {
            // The decision is recorded before anything runs: if it can't
            // be, nothing runs (specs/012 research.md R6).
            if !audit(
                &gw,
                &agent,
                c,
                m,
                "allowed",
                format!("approval {id} approved"),
            )
            .await
            {
                return msg(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The audit log is unavailable; nothing was done.",
                );
            }
            match gw.approvals.start_run(&id, now).await {
                Ok(true) => {}
                Ok(false) => return msg(StatusCode::CONFLICT, "Already decided."),
                Err(_) => {
                    return msg(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Approvals are unavailable; nothing was done.",
                    );
                }
            }
            let o = crate::calls::run_approved(&gw, &r, chosen.as_ref()).await;
            let hold = now + gw.settings.approval_outcome_hold_secs;
            // If this fails, the request stays running, and the next start
            // marks its outcome unknown; it never runs again.
            let _ = gw.approvals.finish_run(&id, &o, hold).await;
            gw.decided.notify_waiters();
            (
                StatusCode::OK,
                Json(json!({"state": "done", "outcome": o.kind, "message": o.text})),
            )
                .into_response()
        }
        Ok(Decided::Denied) => {
            gw.decided.notify_waiters();
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval {id} denied"),
            )
            .await;
            (
                StatusCode::OK,
                Json(json!({"state": "denied", "message": "Denied. It won't run."})),
            )
                .into_response()
        }
        Ok(Decided::Forbidden) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                "approval refused: wrong secret".into(),
            )
            .await;
            msg(StatusCode::FORBIDDEN, "This link isn't valid.")
        }
        Ok(Decided::NotFound) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                "approval refused: unknown".into(),
            )
            .await;
            msg(StatusCode::FORBIDDEN, "This link isn't valid.")
        }
        Ok(Decided::Conflict(state)) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval refused: already {state}"),
            )
            .await;
            msg(StatusCode::CONFLICT, &format!("Already {state}."))
        }
        Ok(Decided::Gone) => {
            gw.decided.notify_waiters();
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval {id} expired"),
            )
            .await;
            msg(StatusCode::GONE, "This request expired.")
        }
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Approvals are unavailable.",
        ),
    }
}

pub(super) async fn form_page(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.approvals.get_form(&id).await {
        Ok(Some(f)) if f.used_at.is_some() => (StatusCode::GONE, "This link was already used.").into_response(),
        Ok(Some(f)) if f.connector == "browser" => {
            let label = gw.browser.site_forms.locked().get(&f.name).cloned();
            let Some((owner, site)) = label else {
                return (StatusCode::GONE, "This link expired; ask for a new one.").into_response();
            };
            let field = |id: &str, label: &str, kind: &str, auto: &str| {
                format!("<p><label>{label}<br><input id={id} type={kind} autocomplete={auto} style='width:100%;font-size:16px;padding:8px'></label></p>")
            };
            page(
                &format!("Login for {}", escape(&site, FieldKind::Text)),
                &format!(
                    "<p>Your login for <b>{}</b> ({}). It goes straight to sesh's secret store; the agent can use it only on {} and never sees it.</p>{}{}{}\
<p><button onclick='send({{value: JSON.stringify({{username: document.getElementById(\"u\").value, password: document.getElementById(\"p\").value, totp: document.getElementById(\"t\").value}})}})'>Save</button></p>",
                    escape(&site, FieldKind::Text),
                    escape(&owner, FieldKind::Text),
                    escape(&site, FieldKind::Text),
                    field("u", "User name or email", "text", "off"),
                    field("p", "Password", "password", "off"),
                    field("t", "Authenticator key (optional, the code shown when setting up two-factor sign-in)", "password", "off"),
                ),
            )
            .into_response()
        }
        Ok(Some(f)) => page(
            &format!("Credential for {}", f.connector),
            &format!(
                "<p>Paste the value of <b>{}</b> for <b>{}</b>. It goes straight to sesh's secret store; no agent will see it.</p>\
<input id=v type=password autocomplete=off style='width:100%;font-size:16px;padding:8px'><p>\
<button onclick='send({{value: document.getElementById(\"v\").value}})'>Save</button></p>",
                escape(&f.name, FieldKind::Text),
                escape(&f.connector, FieldKind::Text)
            ),
        )
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no such form").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable").into_response(),
    }
}

pub(super) async fn form_submit(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let value = b["value"].as_str().unwrap_or("");
    let (status, message) = fill(&gw, &id, secret, value, "operator").await;
    msg(status, message)
}

/// Stores `value` as the secret of one-time form `id`, if `secret` is
/// the form's and it is unused and in time. `who` is whose act the audit
/// log records: the operator's form, or the person's card (specs/033).
/// It is recorded before the value is stored, with what it is for and
/// never the value; with the audit log down nothing is stored.
pub(super) async fn fill(
    gw: &Gateway,
    id: &str,
    secret: &str,
    value: &str,
    who: &str,
) -> (StatusCode, &'static str) {
    let Ok(Some(f)) = gw.approvals.get_form(id).await else {
        return (StatusCode::FORBIDDEN, "This link isn't valid.");
    };
    let what = format!("{}/{}", f.connector, f.name);
    if !approvals::ct_eq(&approvals::sha256_hex(secret), &f.secret_sha256) {
        audit(
            gw,
            who,
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: wrong secret"),
        )
        .await;
        return (StatusCode::FORBIDDEN, "This link isn't valid.");
    }
    if f.used_at.is_some() {
        audit(
            gw,
            who,
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: already used"),
        )
        .await;
        return (StatusCode::CONFLICT, "This link was already used.");
    }
    if f.expires_at <= approvals::now() {
        return (StatusCode::GONE, "This link expired.");
    }
    if value.is_empty() || value.len() > 8192 {
        return (
            StatusCode::BAD_REQUEST,
            "The value must be 1 to 8192 characters.",
        );
    }
    if f.connector == "browser" {
        let v: Value = serde_json::from_str(value).unwrap_or(Value::Null);
        let filled = |k: &str| v[k].as_str().is_some_and(|s| !s.is_empty());
        if !filled("username") || !filled("password") {
            return (
                StatusCode::BAD_REQUEST,
                "Fill in the user name and the password.",
            );
        }
        if v["totp"].as_str().is_some_and(|t| !t.trim().is_empty())
            && crate::browser::totp::base32(v["totp"].as_str().unwrap_or("")).is_none()
        {
            return (
                StatusCode::BAD_REQUEST,
                "That authenticator key isn't valid (letters A-Z and digits 2-7).",
            );
        }
    }
    if !audit(
        gw,
        who,
        Some(&f.connector),
        None,
        "allowed",
        format!("credential.fill {what}"),
    )
    .await
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing was saved: the record of it couldn't be written.",
        );
    }
    match gw.approvals.use_form(id, approvals::now()).await {
        Ok(true) => {}
        _ => return (StatusCode::CONFLICT, "This link was already used."),
    }
    if gw
        .secrets
        .put(&sesh_core::credential_key(&f.connector, &f.name), value)
        .await
        .is_err()
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "The secret store is unavailable; ask for a new link.",
        );
    }
    // specs/033 US5: the site is listed for its owner's card. The list
    // holds a host name and never the login.
    if f.connector == "browser" {
        let pair = gw.browser.site_forms.locked().get(&f.name).cloned();
        if let Some((owner, site)) = pair {
            let by = if who == "person" {
                "person"
            } else {
                "operator"
            };
            if gw
                .logins
                .saved(&owner, &site, by, approvals::now())
                .await
                .is_err()
            {
                tracing::warn!("a saved login couldn't be listed for its owner's card");
            }
        }
    }
    (StatusCode::OK, "Saved. You can close this page.")
}

/// The card's shell (specs/015 contracts/approvals.md, specs/035): it
/// shows nothing until the card script proves the card's secret, then
/// the request's card. Framed in the Open WebUI message.
pub(super) async fn card_page(Path(_id): Path<String>) -> Response {
    super::card::page(CardKind::Approval, "Approval Required")
}

/// The card's request, drawn as its page is, for the card script.
pub(super) async fn card_state(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let ttl = std::time::Duration::from_secs(gw.settings.browser.live_ttl_secs);
    let Some(card) = gw.cards.check(&id, b["secret"].as_str().unwrap_or(""), ttl) else {
        return msg(
            StatusCode::FORBIDDEN,
            "This card expired. The request is still on your phone.",
        );
    };
    match gw.approvals.get(&card.request).await {
        Ok(Some(r)) => {
            let c = approval_card(&r, shown_name(&gw, &r).as_deref(), approvals::now());
            Json(json!({"state": r.state, "html": super::card::render::card(&c)})).into_response()
        }
        Ok(None) => msg(StatusCode::NOT_FOUND, "This request is gone."),
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Approvals are unavailable.",
        ),
    }
}

/// A decision on the card: the card's secret proves the owner, then the
/// same code as the approval page decides, so the first decision wins.
pub(super) async fn card_decide(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let ttl = std::time::Duration::from_secs(gw.settings.browser.live_ttl_secs);
    let Some(card) = gw.cards.check(&id, b["secret"].as_str().unwrap_or(""), ttl) else {
        return msg(
            StatusCode::FORBIDDEN,
            "This card expired. The request is still on your phone.",
        );
    };
    let req = gw.approvals.get(&card.request).await.ok().flatten();
    let b = decision_body(req.as_ref(), &b);
    let (approve, effect) = match b["decision"].as_str() {
        Some("approve") => (true, None),
        Some("deny") => (false, None),
        Some("always_allow") => (true, Some(crate::policy::Effect::Allow)),
        Some("always_deny") => (false, Some(crate::policy::Effect::Deny)),
        _ => return msg(StatusCode::BAD_REQUEST, "unknown decision"),
    };
    if req.as_ref().is_some_and(|r| r.agent != card.agent) {
        return msg(StatusCode::FORBIDDEN, "This card isn't for that request.");
    }
    let mut rule = None;
    if let Some(effect) = effect {
        let Some(r) = &req else {
            return msg(StatusCode::NOT_FOUND, "This request is gone.");
        };
        match save_rule(&gw, r, Proof::Card, &b, effect, "card", &card.webui_user).await {
            Ok(saved) => rule = Some(saved),
            Err(resp) => return resp,
        }
    }
    let resp = decide_request(&gw, &card.request, Proof::Card, approve, req, &b["choices"]).await;
    match rule {
        None => resp,
        Some(saved) => with_rule(resp, &saved).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_sees_the_display_name_with_the_id() {
        // specs/024 FR-003, US4 scenario 5.
        let mut r = approvals::Request::pending("r1".into(), "ana-main", "mail", "send", 0);
        r.shown_text = approvals::shown_text("ana-main", "mail", "send", "Send an email.");
        assert_eq!(
            heading(&r, Some("sesh")),
            "sesh (ana-main) wants to run mail.send: Send an email."
        );
        assert_eq!(
            heading(&r, Some("max")),
            "max (ana-main) wants to run mail.send: Send an email."
        );
        // An agent that is gone, or a request stored in other words, is
        // shown as stored.
        assert_eq!(heading(&r, None), r.shown_text);
        r.shown_text = "Agent ana-mainframe wants to run x.y: z".into();
        assert_eq!(heading(&r, Some("sesh")), r.shown_text);
        // The name is the operator's text, and still escaped on the page.
        r.shown_text = approvals::shown_text("ana-main", "mail", "send", "Send.");
        let page = super::super::card::render::card(&approval_card(&r, Some("<b>max"), 0));
        assert!(
            page.contains("&lt;b&gt;max (ana-main) wants to run"),
            "{page}"
        );
        // The stored request still names the id only.
        assert!(!r.shown_text.contains("max"));
    }

    #[test]
    fn the_approval_card_shows_the_icon_of_the_connector_that_asks() {
        // specs/035 FR-031: by the stored connector, never by the
        // agent's text (its description, an argument).
        use super::super::card::icon::Icon;
        for (connector, icon) in [
            ("mail", Icon::Mail),
            ("calendar", Icon::CalendarMonth),
            ("browser", Icon::Language),
            ("schedule", Icon::EventRepeat),
            ("feeds", Icon::RssFeed),
            ("docs", Icon::VerifiedUser),
        ] {
            let mut r = approvals::Request::pending("r1".into(), "ana-main", connector, "x", 0);
            r.shown_text = approvals::shown_text("ana-main", connector, "x", "ico-mail calendar");
            let c = approval_card(&r, None, 0);
            assert_eq!(c.icon, icon, "{connector}");
            let html = super::super::card::render::card(&c);
            assert_eq!(html.matches("class=\"ico ").count(), 1, "{html}");
            assert!(html.contains(&icon.html()), "{html}");
        }
    }

    #[test]
    fn the_evals_sample_is_the_approval_pages_own_markup() {
        // `sesh eval` reads an approval's fields from its page
        // (sesh-cli `eval::page_fields`); its test's sample must be what
        // this page draws today, or the eval reads markup that is gone.
        use crate::approvals::fields::{Shown, to_json};
        use sesh_core::FieldKind::{Addresses, Other, Text};
        let mut r = approvals::Request::pending("r1".into(), "ana-main", "mail", "send", 0);
        r.shown_text = approvals::shown_text("ana-main", "mail", "send", "Send an email.");
        r.expires_at = 900;
        r.fields = Some(to_json(&[
            Shown::gateway("To", "bills@example.org", Addresses),
            Shown::gateway("Subject", "Meter reading", Other),
            Shown::gateway("Body", "The reading is 48213 & rising.", Text),
        ]));
        r.args = Some(json!({}));
        let page = super::super::card::render::card(&approval_card(&r, None, 0));
        let eval = include_str!("../../../sesh-cli/src/eval/mod.rs");
        let sample = |name: &str| {
            let head = format!("const {name}: &str = \"");
            let start = eval.find(&head).expect("the eval's sample") + head.len();
            eval[start..start + eval[start..].find("\";").unwrap()].replace("\\\"", "\"")
        };
        for name in ["PAGE", "SUMMARY"] {
            let s = sample(name);
            assert!(
                page.contains(&s),
                "the eval's {name} isn't on the page:\n{s}\n\nthe page:\n{page}"
            );
        }
        assert!(sample("PAGE").contains("<dl class=fields><dt>"));
    }
}
