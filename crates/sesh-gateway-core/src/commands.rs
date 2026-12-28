//! The operator's surface (specs/037 contract §11; ADR 0043 d3, d10),
//! on the admin listener only:
//!
//! - `GET /admin/commands`: every feature's actions offered as commands,
//!   with their arguments (the action's input) and help (`Words`), and how
//!   each result is printed. The CLI's one generic client, `sesh <feature>
//!   <action>`, reads this; it holds nothing of any one feature.
//! - `POST /admin/commands/<feature>/<action>` with `{owner, args}`: runs
//!   one, by the kernel, as `Actor::Operator` for the owner named (checked
//!   against the users file): audited before a change and after.
//! - `POST /admin/cards/<feature>/<card>` with `{owner, about?}`: a grant
//!   for one declared card of one feature, bound to the owner named and
//!   that card, and the address of the person's own page that opens it,
//!   its secret in the fragment only (`sesh card`). Audited as the
//!   operator's before it is issued; never one of the core's own cards.
//! - `GET /admin/supervisor`: the supervisor's report, for `sesh doctor`.
//! - `GET /admin/model/check`: the model channel's self-checks.
//! - `GET /admin/secret-store`: whether the gateway can sign in to the
//!   secret store, with a reason when it can't (never a value).
//! - `GET /admin/version`: the gateway's version and the schema it serves.
//! - `POST /admin/credentials/<feature>/<name>` with `{value}`: an
//!   install's credential given a new value in the service it is for,
//!   through the feature's own seam (`Credential::rotate`), install-wide:
//!   `sesh secret rotate` then gives the gateway the new value. Audited
//!   before and after with the feature and the name, never the value.
//! - A test stack's only (`Settings::test_stack`): `POST /admin/test/chat`
//!   with `{agent, message}` (and `chat`, a stored chat's id) starts a
//!   chat for the agent as the relay does (a temporary chat unless `chat`, its run the agent's one in progress), begins its
//!   turn (`runs::turn`, specs/114) and returns the run and the messages
//!   the agent's runtime would be sent, the gateway's lines first;
//!   `POST /admin/test/chat/end` with `{agent, run, reply}` gives that
//!   turn its reply as the runtime's: checked, the features' hooks told
//!   of the turn, the run ended, and answers the reply as checked and
//!   what the turn showed the person (each card's
//!   feature and key); `POST /admin/test/asks` with
//!   `{owner}` gives the cards of the person's pending asks, as their chat
//!   shows them, oldest first; `POST /admin/test/answer` with `{owner,
//!   code}` is a card's answer the person's signed-in page sent back,
//!   taken as the chat app's API takes it (threat model F6); `POST
//!   /admin/test/run` with `{agent}` asks the scheduler for one pass and
//!   hands over the background run it started for the agent, with the
//!   messages its runtime would be sent, and `POST /admin/test/run/end`
//!   with `{agent, run, reply}` gives that run its reply (specs/093
//!   FR-057); `POST /admin/test/clock` with `{forward}` tells the time
//!   that many seconds later from now on (FR-063). The eval's
//!   harness plays the chat app and the runtime with them. A household's
//!   gateway serves none of them (404). Starting a chat is audited as the
//!   operator's.
//! - The core's own commands, served beside the features' by the same
//!   client: `rules` (`sesh rules list|allow|deny|revoke <owner>`), a
//!   person's standing rules, made and revoked as the operator's; and
//!   `folder` (`sesh folder where|list|read|check|reindex|remove <owner>`,
//!   specs/119 FR-007, FR-020), a person's folder as the operator reads
//!   it, checks it for files changed outside sesh, rebuilds its search
//!   from the files (specs/120), and removes it whole.
//!
//! Every route needs the admin token; an agent's token in its place is
//! refused and audited against that agent.

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{AgentId, Owner, RunId};
use super::declare::{Does, Print};
use super::deferred::{JobState, Supervisor};
use super::kernel::{Kernel, Refused};
use super::runs::handed::Handed;
use super::runs::scheduler::{RunRequest, Scheduler};
use super::runs::turn::{Asked, Piece, Turn, Turns};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// What the admin routes serve from.
pub struct Admin {
    pub kernel: Arc<Kernel>,
    pub supervisor: Option<Arc<Supervisor>>,
    /// A test stack's hand-over of background runs; none on a household's
    /// gateway.
    pub hand: Option<Hand>,
}

/// What a test stack's harness plays an agent's runtime through: the
/// scheduler it asks for a pass, where the turns it plays wait, and the
/// chats it has begun.
pub struct Hand {
    pub scheduler: Arc<Scheduler>,
    pub handed: Arc<Handed>,
    /// Where a test stack's chat's turn is made: over the hand-over,
    /// so the harness's reply is heard as a runtime's.
    turns: Turns,
    /// The chats begun and not yet given their reply, by run.
    chats: std::sync::Mutex<HashMap<i64, Turn>>,
}

impl Hand {
    pub fn new(kernel: Arc<Kernel>, scheduler: Arc<Scheduler>, handed: Arc<Handed>) -> Hand {
        Hand {
            scheduler,
            turns: Turns::new(kernel, handed.clone()),
            handed,
            chats: std::sync::Mutex::default(),
        }
    }
}

pub fn router(admin: Admin) -> Router {
    Router::new()
        .route("/admin/commands", get(list))
        .route("/admin/commands/{feature}/{action}", post(run))
        .route("/admin/cards/{feature}/{card}", post(card))
        .route("/admin/supervisor", get(report))
        .route("/admin/model/check", get(model_check))
        .route("/admin/secret-store", get(secret_store))
        .route("/admin/version", get(version))
        .route("/admin/users/{name}/link", post(user_link))
        .route("/admin/users/{name}/signin", get(user_signin))
        .route(
            "/admin/users/{name}/zone",
            get(user_zone).post(user_zone_set),
        )
        .route("/admin/credentials/{feature}/{name}", post(rotate))
        .route("/admin/test/chat", post(test_chat))
        .route("/admin/test/chat/end", post(test_chat_end))
        .route("/admin/test/asks", post(test_asks))
        .route("/admin/test/answer", post(test_answer))
        .route("/admin/test/run", post(test_run))
        .route("/admin/test/run/end", post(test_run_end))
        .route("/admin/test/clock", post(test_clock))
        .route("/admin/test/location", post(test_location))
        .with_state(Arc::new(admin))
}

fn bearer(h: &HeaderMap) -> &str {
    h.get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("")
}

fn refused(r: Refused) -> Response {
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(json!({"message": r.message}))).into_response()
}

impl Kernel {
    /// The admin token, for a route that names no owner. An agent's token
    /// in its place is refused and audited against that agent.
    pub async fn admin(&self, token: &str) -> Result<(), Refused> {
        let ok = self
            .settings
            .admin_token
            .as_deref()
            .is_some_and(|t| !t.is_empty() && super::asks::ct_eq(t, token));
        if ok {
            return Ok(());
        }
        if let Some(a) = self.directory.agent_by_token(token) {
            let mut e = Entry::new(Who::Agent(a.id), Logged::Refused);
            e.reason = Some("an agent's token used as the operator's".into());
            return Err(match self.audit.write(&e).await {
                Ok(()) => Refused {
                    status: 403,
                    message: "an agent's token is not the operator's".into(),
                },
                Err(_) => Refused {
                    status: 503,
                    message: "audit log unavailable".into(),
                },
            });
        }
        Err(Refused {
            status: 401,
            message: "the admin token is missing or wrong".into(),
        })
    }

    /// Every feature's commands: what `sesh <feature> <action>` offers.
    pub fn commands(&self) -> Value {
        let features: Vec<Value> =
            self.registry
                .iter()
                .filter_map(|f| {
                    let cards: Vec<Value> = f
                        .offers
                        .cards
                        .iter()
                        .map(|c| json!({"id": c.id, "label": c.label.text()}))
                        .collect();
                    let actions: Vec<Value> = f
                    .offers.actions
                    .iter()
                    .filter_map(|a| {
                        let print = a.surfaces.command?;
                        Some(json!({
                            "id": a.id,
                            "about": a.about.text(),
                            "input": a.run.input().unwrap_or(Value::Null),
                            "change": matches!(a.does, Does::Change(_)),
                            "print": match print { Print::Json => "json", Print::Lines => "lines" },
                        }))
                    })
                    .collect();
                    (!actions.is_empty() || !cards.is_empty()).then(|| {
                    json!({"id": f.id, "about": f.about.text(), "actions": actions, "cards": cards})
                })
                })
                .collect();
        let mut all = features;
        all.push(rules_commands());
        all.push(folder_commands());
        json!({"features": all})
    }
}

/// The core's own commands' id: no feature may take it.
pub const RULES: &str = "rules";

/// The core's standing-rule commands, in a feature's commands' shape.
fn rules_commands() -> Value {
    let id = json!({"type": "object", "required": ["id"], "properties": {"id": {"type": "string", "minLength": 1, "maxLength": 64}}, "additionalProperties": false});
    let make = json!({
        "type": "object",
        "required": ["action"],
        "properties": {
            "action": {"type": "string", "minLength": 3, "maxLength": 128},
            "agent": {"type": "string", "minLength": 1, "maxLength": 64},
            "site": {"type": "array", "maxItems": 20, "items": {"type": "string", "minLength": 1, "maxLength": 253}},
            "days": {"type": "integer", "minimum": 1, "maximum": 3650},
        },
        "additionalProperties": false,
    });
    json!({
        "id": RULES,
        "about": "The person's standing rules: always allow or always deny one action without asking, for one of their agents or all of them.",
        "actions": [
            {"id": "list", "about": "The person's rules; with all, also those revoked or expired.",
             "input": {"type": "object", "properties": {"all": {"type": "boolean"}}, "additionalProperties": false},
             "change": false, "print": "json"},
            {"id": "allow", "about": "Always allow an action (feature.action) without asking, for the sites given if it is scoped by site; for days if given, else 90 days.",
             "input": make, "change": true, "print": "json"},
            {"id": "deny", "about": "Always refuse an action (feature.action) without asking, for the sites given if it is scoped by site; for days if given, else 90 days.",
             "input": make, "change": true, "print": "json"},
            {"id": "revoke", "about": "Revokes a rule by its id: the next call it matched asks again.",
             "input": id, "change": true, "print": "json"},
        ],
        "cards": [],
    })
}

/// The core's folder commands' id: no feature may take it.
pub const FOLDER: &str = "folder";

/// The core's folder commands, in a feature's commands' shape.
fn folder_commands() -> Value {
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    let path = json!({"type": "object", "required": ["path"], "properties": {"path": {"type": "string", "minLength": 1, "maxLength": 200}}, "additionalProperties": false});
    json!({
        "id": FOLDER,
        "about": "The person's folder on the gateway's volume: the files sesh remembers them by, with their history.",
        "actions": [
            {"id": "where", "about": "Where the person's folder is on the gateway's volume.",
             "input": none, "change": false, "print": "json"},
            {"id": "list", "about": "Every file in the person's folder, with its size and when it last changed.",
             "input": none, "change": false, "print": "json"},
            {"id": "read", "about": "One file's text and its version.",
             "input": path, "change": false, "print": "json"},
            {"id": "check", "about": "Finishes any change that was cut off, and takes in files changed outside sesh, each as a change of its own.",
             "input": none, "change": true, "print": "json"},
            {"id": "reindex", "about": "Rebuilds what search holds of the person's folder from its files alone, for every kind.",
             "input": none, "change": true, "print": "json"},
            {"id": "remove", "about": "Removes the person's folder whole: its files, their history and what search holds of them. It cannot be undone.",
             "input": none, "change": true, "print": "json"},
        ],
        "cards": [],
    })
}

impl Kernel {
    /// One of the core's `folder` commands, as the operator for the
    /// owner `who` names. A read is audited as allowed; a change is
    /// audited before it is made and after (ADR 0107 d4). Nothing of a
    /// file's text or a path goes in the audit log.
    pub async fn folder_command(
        &self,
        who: &super::kernel::Authorised,
        action: &str,
        args: &Value,
    ) -> Result<Value, Refused> {
        use super::folders::whole;
        let stop = |status: u16, m: &str| Refused {
            status,
            message: m.into(),
        };
        let super::cx::Actor::Operator { owner } = who.actor() else {
            return Err(stop(
                403,
                "a person's folder is the operator's to manage here",
            ));
        };
        let obj = args.as_object().cloned().unwrap_or_default();
        let allowed: &[&str] = match action {
            "where" | "list" | "check" | "reindex" | "remove" => &[],
            "read" => &["path"],
            _ => return Err(stop(404, "no such action")),
        };
        if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(stop(
                400,
                &format!("{k} is not an argument of folder.{action}"),
            ));
        }
        let mut entry = Entry::new(Who::Operator, Logged::Allowed);
        entry.owner = Some(owner.0.clone());
        entry.feature = Some(FOLDER.into());
        entry.action = Some(action.into());
        let down = || stop(503, "audit log unavailable; call not completed");
        match action {
            "where" => {
                let at = whole::place(self, owner).map_err(super::kernel::refused_of)?;
                self.audit.write(&entry).await.map_err(|_| down())?;
                Ok(json!({ "folder": at }))
            }
            "list" => {
                let files = self
                    .with_core(owner, |w| Box::pin(async move { whole::list(&w).await }))
                    .await
                    .map_err(|l| super::kernel::refused_of(l.into()))?;
                self.audit.write(&entry).await.map_err(|_| down())?;
                Ok(json!(
                    files
                        .iter()
                        .map(|l| json!({"path": l.path, "size": l.size, "changed_at": l.at}))
                        .collect::<Vec<_>>()
                ))
            }
            "read" => {
                let path = obj
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let found = self
                    .with_core(owner, |w| {
                        Box::pin(async move { whole::read(&w, &path).await })
                    })
                    .await
                    .map_err(|l| super::kernel::refused_of(l.into()))?;
                self.audit.write(&entry).await.map_err(|_| down())?;
                match found {
                    Some(t) => Ok(json!({"text": t.text, "version": t.version})),
                    None => Err(stop(404, "not found")),
                }
            }
            change => {
                let which = change.to_string();
                let step = self.with_core(owner, |w| {
                    Box::pin(async move {
                        match which.as_str() {
                            "remove" => whole::remove(&w).await,
                            "reindex" => whole::reindex(&w).await,
                            _ => super::folders::check(&w).await,
                        }
                    })
                });
                let reindex = change == "reindex";
                let done = self
                    .audit
                    .step(entry, step, |r| match r {
                        Ok(n) if reindex => (Logged::Allowed, Some(format!("{n} places rebuilt"))),
                        Ok(n) => (Logged::Allowed, Some(format!("{n} files"))),
                        Err(_) => (Logged::Failed, None),
                    })
                    .await
                    .map_err(|_| down())?
                    .map_err(|l| super::kernel::refused_of(l.into()))?;
                Ok(match change {
                    "remove" => json!({ "removed": done }),
                    "reindex" => json!({ "rebuilt": done }),
                    _ => json!({ "taken_in": done }),
                })
            }
        }
    }
}

fn rule_json(r: &super::policy::Rule) -> Value {
    json!({
        "id": r.id,
        "agent": r.agent,
        "action": r.action,
        "scope": r.scope,
        "effect": r.effect.as_str(),
        "expires_at": r.expires_at,
        "made_by": r.created_by,
        "revoked_at": r.revoked_at,
        "last_matched_at": r.last_matched_at,
    })
}

impl Kernel {
    /// One of the core's `rules` commands, as the operator for the owner
    /// `who` names: the kernel's own rule calls, which audit each.
    pub async fn rules_command(
        &self,
        who: &super::kernel::Authorised,
        action: &str,
        args: &Value,
    ) -> Result<Value, Refused> {
        let bad = |m: &str| Refused {
            status: 400,
            message: m.into(),
        };
        let obj = args.as_object().cloned().unwrap_or_default();
        let allowed: &[&str] = match action {
            "list" => &["all"],
            "allow" | "deny" => &["action", "agent", "site", "days"],
            "revoke" => &["id"],
            _ => {
                return Err(Refused {
                    status: 404,
                    message: "no such action".into(),
                });
            }
        };
        if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(bad(&format!("{k} is not an argument of rules.{action}")));
        }
        match action {
            "list" => {
                let all = obj.get("all").and_then(Value::as_bool).unwrap_or(false);
                let rules = self.rules(who, all).await?;
                Ok(json!(rules.iter().map(rule_json).collect::<Vec<_>>()))
            }
            "revoke" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                if self.revoke_rule(who, id).await? {
                    Ok(json!({"revoked": id}))
                } else {
                    Err(Refused {
                        status: 404,
                        message: "no such rule".into(),
                    })
                }
            }
            effect => {
                let Some(name) = obj.get("action").and_then(Value::as_str) else {
                    return Err(bad("action is required: feature.action"));
                };
                let hosts = |field: &str| -> Result<Vec<String>, Refused> {
                    match obj.get(field) {
                        None => Ok(vec![]),
                        Some(Value::Array(a)) => a
                            .iter()
                            .map(|v| v.as_str().map(String::from))
                            .collect::<Option<_>>()
                            .ok_or_else(|| bad(&format!("{field} is a list of host names"))),
                        Some(Value::String(s)) => Ok(vec![s.clone()]),
                        Some(_) => Err(bad(&format!("{field} is a list of host names"))),
                    }
                };
                let sites = hosts("site")?;
                // Where a form sends (`browser.submit`, threat model F7):
                // unnamed, a rule for a site covers its forms that send
                // to that same site.
                let mut sends_to = hosts("sends_to")?;
                let has_sends_to = name.split_once('.').is_some_and(|(f, a)| {
                    self.change_of(f, a)
                        .is_some_and(|c| c.scope.iter().any(|s| s.name == "sends_to"))
                });
                if sends_to.is_empty() && has_sends_to {
                    sends_to = sites.clone();
                }
                let expires_at = match obj.get("days") {
                    None => None,
                    Some(d) => match d.as_i64() {
                        Some(n @ 1..=3650) => Some(self.now() + n * 86_400),
                        _ => return Err(bad("days is 1 to 3650")),
                    },
                };
                let mut scope = serde_json::Map::new();
                if !sites.is_empty() {
                    scope.insert("site".into(), json!(sites));
                }
                if !sends_to.is_empty() {
                    scope.insert("sends_to".into(), json!(sends_to));
                }
                let scope = Value::Object(scope);
                let rule = self
                    .make_rule(
                        who,
                        super::kernel::RuleRequest {
                            agent: obj.get("agent").and_then(Value::as_str).map(String::from),
                            action: name.to_string(),
                            scope,
                            effect: effect.to_string(),
                            expires_at,
                        },
                    )
                    .await?;
                Ok(rule_json(&rule))
            }
        }
    }

    /// Gives the install's credential `name` of `feature` a new value in
    /// the service it is for, through the feature's own seam
    /// (`Credential::rotate`): only the operator, only a credential that
    /// declares how, only a value of the generated shape; audited before
    /// and after with the feature and the name, never the value.
    pub async fn rotate_credential(
        &self,
        token: &str,
        feature: &str,
        name: &str,
        value: super::seams::secrets::SecretValue,
    ) -> Result<(), Refused> {
        self.admin(token).await?;
        let none = || Refused {
            status: 404,
            message: "no credential of the install's that can be rotated here".into(),
        };
        let f = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == feature)
            .ok_or_else(none)?;
        let c = f
            .reaches
            .credentials
            .iter()
            .find(|c| c.name == name && c.whose == super::declare::Whose::Install)
            .ok_or_else(none)?;
        let rotate = c.rotate.ok_or_else(none)?;
        if !generated_shape(value.expose()) {
            return Err(Refused {
                status: 400,
                message: "the value must be 24 to 128 of A-Z, a-z, 0-9, - and _".into(),
            });
        }
        let entry = |outcome, reason: &str| {
            let mut e = Entry::new(Who::Operator, outcome);
            e.feature = Some(f.id.into());
            e.action = Some("rotate".into());
            e.args = json!({"name": name});
            e.reason = Some(reason.into());
            e
        };
        let said = |why: &super::cx::Refusal| match why {
            super::cx::Refusal::Invalid(w)
            | super::cx::Refusal::Conflict(w)
            | super::cx::Refusal::Unavailable(w)
            | super::cx::Refusal::Outside(w) => w.text(),
            super::cx::Refusal::NotFound => "not found".to_string(),
            super::cx::Refusal::NeedGrant => "not connected".to_string(),
            super::cx::Refusal::Confirm(_) => "the service asks the person".to_string(),
            super::cx::Refusal::Data(_) => "the database failed".to_string(),
        };
        // Its attempt, the rotation, its outcome: not rotated without the
        // first (ADR 0107 d4).
        let r = self
            .audit
            .step(
                entry(Logged::Attempted, "attempt"),
                self.install_rotate(f, rotate, value),
                |r| match r {
                    Ok(()) => (Logged::Allowed, Some("rotated".to_string())),
                    Err(why) => (Logged::Failed, Some(format!("not rotated: {}", said(why)))),
                },
            )
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "the audit log is unavailable; nothing was changed".into(),
            })?;
        r.map_err(|why| Refused {
            status: 502,
            message: format!("{}; nothing was changed", said(&why)),
        })
    }
}

/// A generated value's shape: 24 to 128 of `A-Za-z0-9-_`.
fn generated_shape(v: &str) -> bool {
    (24..=128).contains(&v.len())
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A person's own page of one card, for the operator to hand them.
pub struct PageLink {
    /// `/p/<feature>/<card>/<grant>`, on the people's listener.
    pub path: String,
    /// For the address's fragment only.
    pub secret: String,
    pub expires_at: i64,
}

impl Kernel {
    /// Issues a grant for `owner`'s card `card` of `feature` (about
    /// `about`, if the card is about one thing): bound to that owner and
    /// that card, lasting the card's lifetime, audited as the operator's
    /// before it is issued. The core's own cards are never issued here.
    pub async fn issue_card(
        &self,
        who: &super::kernel::Authorised,
        feature: &str,
        card: &str,
        about: Option<&str>,
    ) -> Result<PageLink, Refused> {
        let super::cx::Actor::Operator { owner } = who.actor() else {
            return Err(Refused {
                status: 403,
                message: "only the operator issues a card's grant".into(),
            });
        };
        // The core's connect card, as the page of a feature that declares
        // a grant: the operator hands the person the link, and only the
        // person connects.
        if card == super::cards::CONNECT
            && let Some(f) = self.registry.iter().find(|f| f.id == feature)
            && f.grant().is_some()
        {
            let mut e = Entry::new(Who::Operator, Logged::Allowed);
            e.owner = Some(owner.0.clone());
            e.feature = Some(f.id.into());
            e.action = Some(super::cards::CONNECT.into());
            e.reason = Some("card grant issued".into());
            if self.audit.write(&e).await.is_err() {
                return Err(Refused {
                    status: 503,
                    message: "audit log unavailable; no grant was issued".into(),
                });
            }
            let link = self.connect_link(owner, f.id, None).await.ok_or(Refused {
                status: 503,
                message: "cards are unavailable".into(),
            })?;
            return Ok(PageLink {
                path: link.path.replacen("/c/", "/p/", 1),
                secret: link.secret,
                expires_at: self.now() + self.settings.login_card_secs,
            });
        }
        // The core's folder card: the person's page of what sesh keeps
        // for them as files.
        if feature == super::cards::CORE && card == super::cards::folder::FOLDER {
            let mut e = Entry::new(Who::Operator, Logged::Allowed);
            e.owner = Some(owner.0.clone());
            e.feature = Some(super::cards::CORE.into());
            e.action = Some(super::cards::folder::FOLDER.into());
            e.reason = Some("card grant issued".into());
            if self.audit.write(&e).await.is_err() {
                return Err(Refused {
                    status: 503,
                    message: "audit log unavailable; no grant was issued".into(),
                });
            }
            let lifetime = super::cards::folder::LIFETIME;
            let link = self
                .grant_card(
                    owner,
                    super::cards::CORE,
                    super::cards::folder::FOLDER,
                    None,
                    None,
                    lifetime,
                    false,
                )
                .await
                .map_err(|_| Refused {
                    status: 503,
                    message: "the database is unavailable; no grant was issued".into(),
                })?;
            return Ok(PageLink {
                path: link.path.replacen("/c/", "/p/", 1),
                secret: link.secret,
                expires_at: self.now() + lifetime,
            });
        }
        let Some((f, c)) = self.card_decl(feature, card) else {
            return Err(Refused {
                status: 404,
                message: "no such card".into(),
            });
        };
        if about.is_some_and(|a| a.is_empty() || a.len() > 128 || a.contains('/')) {
            return Err(Refused {
                status: 400,
                message: "what the card is about must be one id".into(),
            });
        }
        let mut e = Entry::new(Who::Operator, Logged::Allowed);
        e.owner = Some(owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some(c.id.into());
        e.reason = Some("card grant issued".into());
        if self.audit.write(&e).await.is_err() {
            return Err(Refused {
                status: 503,
                message: "audit log unavailable; no grant was issued".into(),
            });
        }
        let link = self
            .grant_card(owner, f.id, c.id, about, None, c.lifetime.0, false)
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "the database is unavailable; no grant was issued".into(),
            })?;
        Ok(PageLink {
            path: link.path.replacen("/c/", "/p/", 1),
            secret: link.secret,
            expires_at: self.now() + c.lifetime.0,
        })
    }
}

/// `POST /admin/cards/<feature>/<card>` with `{owner, about?}`.
async fn card(
    State(a): State<Arc<Admin>>,
    Path((feature, card)): Path<(String, String)>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    let owner = b["owner"].as_str().unwrap_or("");
    let who = match a.kernel.operator(bearer(&h), owner).await {
        Ok(w) => w,
        Err(r) => return refused(r),
    };
    match a
        .kernel
        .issue_card(&who, &feature, &card, b["about"].as_str())
        .await
    {
        Ok(l) => {
            let mut v = json!({
                "path": l.path,
                "secret": l.secret,
                "address": format!(
                    "{}{}#{}",
                    a.kernel.settings.cards_base.trim_end_matches('/'),
                    l.path,
                    l.secret
                ),
                "expires_at": l.expires_at,
            });
            // A connect page: what it does, for the operator to pass on
            // with the link (specs/096 FR-011).
            if card == super::cards::CONNECT
                && let Some(says) = a.kernel.connect_says(&feature)
            {
                v["says"] = json!(says);
            }
            Json(v).into_response()
        }
        Err(r) => refused(r),
    }
}

/// `GET /admin/commands`.
async fn list(State(a): State<Arc<Admin>>, h: HeaderMap) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    Json(a.kernel.commands()).into_response()
}

/// `POST /admin/commands/<feature>/<action>` with `{owner, args}`.
async fn run(
    State(a): State<Arc<Admin>>,
    Path((feature, action)): Path<(String, String)>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    let owner = b["owner"].as_str().unwrap_or("");
    let who = match a.kernel.operator(bearer(&h), owner).await {
        Ok(w) => w,
        Err(r) => return refused(r),
    };
    let args = match b.get("args") {
        None | Some(Value::Null) => json!({}),
        Some(v) => v.clone(),
    };
    if feature == RULES {
        return match a.kernel.rules_command(&who, &action, &args).await {
            Ok(result) => Json(json!({"result": result, "told": []})).into_response(),
            Err(r) => refused(r),
        };
    }
    if feature == FOLDER {
        return match a.kernel.folder_command(&who, &action, &args).await {
            Ok(result) => Json(json!({"result": result, "told": []})).into_response(),
            Err(r) => refused(r),
        };
    }
    match a.kernel.act(&who, &feature, &action, args).await {
        Ok(o) => {
            // An action that asks the person for a login gives the
            // operator the credential card's page to hand them: its secret
            // in the fragment only, one use, lasting the card's time.
            let mut cards = vec![];
            for e in &o.effects {
                let person = super::cx::Owner(owner.to_string());
                let link = match e {
                    super::cx::Effect::NeedCredential(h) => {
                        a.kernel.login_link(&person, &feature, h, None).await
                    }
                    // A feature's grant: the connect card's page.
                    super::cx::Effect::NeedGrant => {
                        a.kernel.connect_link(&person, &feature, None).await
                    }
                    _ => None,
                };
                if let Some(link) = link {
                    cards.push(format!(
                        "{}{}#{}",
                        a.kernel.settings.cards_base.trim_end_matches('/'),
                        link.path.replacen("/c/", "/p/", 1),
                        link.secret
                    ));
                }
            }
            let mut v = json!({
                "result": o.result,
                "told": o.told.iter().map(|w| w.text()).collect::<Vec<_>>(),
            });
            if !cards.is_empty() {
                v["cards"] = json!(cards);
            }
            Json(v).into_response()
        }
        Err(r) => refused(r),
    }
}

/// `GET /admin/supervisor`: each job's state, restarts and how it last
/// ended, and anything stuck by feature and kind.
async fn report(State(a): State<Arc<Admin>>, h: HeaderMap) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    let Some(sup) = &a.supervisor else {
        return Json(json!({"jobs": [], "stuck": []})).into_response();
    };
    let r = sup.report().await;
    Json(json!({
        "jobs": r.jobs.iter().map(|j| json!({
            "name": j.name,
            "state": match j.state {
                JobState::Running => "running",
                JobState::Restarting => "restarting",
                JobState::Stopped => "stopped",
            },
            "restarts": j.restarts,
            "last_end": j.last_end,
        })).collect::<Vec<_>>(),
        "stuck": r.stuck.iter().map(|s| json!({
            "feature": s.feature, "kind": s.kind, "items": s.items,
        })).collect::<Vec<_>>(),
    }))
    .into_response()
}

/// `GET /admin/secret-store`: whether the gateway can sign in (L-OPS-014).
async fn secret_store(State(a): State<Arc<Admin>>, h: HeaderMap) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    match a.kernel.seams.secrets.check().await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(why) => Json(json!({"ok": false, "reason": why})).into_response(),
    }
}

/// `GET /admin/version`: the gateway's version and the schema it serves.
async fn version(State(a): State<Arc<Admin>>, h: HeaderMap) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    Json(json!({"version": sesh_core::VERSION, "schema": sesh_core::SCHEMA_VERSION}))
        .into_response()
}

/// `POST /admin/users/<name>/link` (specs/123 contracts/cli.md): a new
/// first sign-in link's path, `/first#<token>`; every older one of the
/// user's ends. The token is never logged or audited.
async fn user_link(
    State(a): State<Arc<Admin>>,
    Path(name): Path<String>,
    h: HeaderMap,
) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    match a.kernel.first_link(&super::cx::Owner(name)).await {
        Ok(token) => {
            Json(json!({"path": format!("{}{token}", super::signin::links::PATH)})).into_response()
        }
        Err(e) => refused(signin_refusal(e)),
    }
}

/// `GET /admin/users/<name>/signin`: how the user signs in, by kind and
/// device, never a credential.
async fn user_signin(
    State(a): State<Arc<Admin>>,
    Path(name): Path<String>,
    h: HeaderMap,
) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    if a.kernel.directory.user(&name).is_none() {
        return refused(signin_refusal(super::signin::Refused::NotFound));
    }
    match a.kernel.methods(&super::cx::Owner(name)).await {
        Ok(m) => Json(json!({"methods": m})).into_response(),
        Err(e) => refused(signin_refusal(e)),
    }
}

/// `GET /admin/users/<name>/zone`: the person's zone and where it came
/// from (`browser`, `operator`, or none given), never their location
/// (specs/124 contracts/cli.md).
async fn user_zone(
    State(a): State<Arc<Admin>>,
    Path(name): Path<String>,
    h: HeaderMap,
) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    if a.kernel.directory.user(&name).is_none() {
        return refused(signin_refusal(super::signin::Refused::NotFound));
    }
    match a.kernel.whereabouts_of(&super::cx::Owner(name)).await {
        Ok(w) => Json(json!({
            "zone": w.zone,
            "from": w.zone_from.map(|f| match f {
                super::whereabouts::From::Page => "page",
                super::whereabouts::From::Operator => "operator",
            }),
        }))
        .into_response(),
        Err(_) => refused(signin_refusal(super::signin::Refused::Down)),
    }
}

/// `POST /admin/users/<name>/zone` with `{zone}`: the operator's `sesh
/// user set --zone`; an unknown name is refused (specs/124 T031).
async fn user_zone_set(
    State(a): State<Arc<Admin>>,
    Path(name): Path<String>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    if a.kernel.directory.user(&name).is_none() {
        return refused(signin_refusal(super::signin::Refused::NotFound));
    }
    let zone = b["zone"].as_str().unwrap_or_default();
    match a.kernel.operator_zone(&super::cx::Owner(name), zone).await {
        Ok(changed) => Json(json!({"zone": zone, "changed": changed})).into_response(),
        Err(super::whereabouts::Refused::Bad) => refused(Refused {
            status: 400,
            message: "not a time zone this gateway knows (an IANA name, like Europe/Oslo)".into(),
        }),
        Err(_) => refused(signin_refusal(super::signin::Refused::Down)),
    }
}

fn signin_refusal(e: super::signin::Refused) -> Refused {
    let (status, message) = match e {
        super::signin::Refused::NotFound => (404, "no such user"),
        _ => (503, "the database is unavailable; nothing was done"),
    };
    Refused {
        status,
        message: message.into(),
    }
}

/// `POST /admin/credentials/<feature>/<name>` with `{value}`.
async fn rotate(
    State(a): State<Arc<Admin>>,
    Path((feature, name)): Path<(String, String)>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    let value = super::seams::secrets::SecretValue::new(
        b["value"].as_str().unwrap_or_default().to_string(),
    );
    match a
        .kernel
        .rotate_credential(bearer(&h), &feature, &name, value)
        .await
    {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(r) => refused(r),
    }
}

/// A test stack's chat for `agent`: its owner, or why not (404 on a
/// household's gateway, as if the route weren't there).
async fn test_agent(a: &Admin, h: &HeaderMap, agent: &str) -> Result<Owner, Refused> {
    a.kernel.admin(bearer(h)).await?;
    if !a.kernel.settings.test_stack {
        return Err(Refused {
            status: 404,
            message: "not found".into(),
        });
    }
    a.kernel
        .directory
        .agent(agent)
        .map(|x| Owner(x.owner))
        .ok_or(Refused {
            status: 404,
            message: "no such agent".into(),
        })
}

/// `POST /admin/test/chat` with `{agent, message}`: a test stack's chat,
/// started as the relay starts one, and its turn begun as the relay
/// begins one (`runs::turn`): `{run, messages, tools}`, the messages
/// being what the agent's runtime would be sent. The harness plays the
/// runtime from there.
async fn test_chat(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let agent = b["agent"].as_str().unwrap_or("");
    let owner = match test_agent(&a, &h, agent).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let Some(hand) = &a.hand else {
        return refused(Refused {
            status: 404,
            message: "not found".into(),
        });
    };
    // A stored chat's id, for a past chat (specs/122): the shape a chat's
    // id has in the person's folder (`chats::plain_id`).
    let chat = b["chat"].as_str();
    if chat.is_some_and(|c| {
        c.is_empty() || c.len() > 64 || !c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return refused(Refused {
            status: 400,
            message: "a chat id is letters, digits and dashes".into(),
        });
    }
    let id = AgentId(agent.to_string());
    // A named chat is kept as the relay keeps one (specs/123): made if it
    // is new, the person's message in it before the turn, the reply
    // after.
    if let Some(c) = chat
        && let Err(e) = a.kernel.named_chat(&owner, &id, c).await
    {
        return refused(Refused {
            status: 503,
            message: format!("the chat couldn't be kept: {e:?}"),
        });
    }
    let started = match a.kernel.start_chat(&id, chat).await {
        Ok(s) => s,
        Err(r) => return refused(r),
    };
    if let Some(c) = chat {
        let said = crate::chats::parts::Message {
            who: crate::chats::parts::Who::Person,
            at: String::new(),
            text: b["message"].as_str().unwrap_or("").to_string(),
            marks: vec![],
        };
        if let Err(e) = a.kernel.chat_add(&owner, c, vec![said], None).await {
            let _ = a.kernel.end_chat(&owner, started.run, true).await;
            return refused(Refused {
                status: 503,
                message: format!("the chat couldn't be kept: {e:?}"),
            });
        }
    }
    let mut e = Entry::new(Who::Operator, Logged::Allowed);
    e.agent = Some(agent.to_string());
    e.owner = Some(owner.0.clone());
    e.run = Some(started.run.0);
    e.reason = Some("a test stack's chat started".into());
    if a.kernel.audit.write(&e).await.is_err() {
        let _ = a.kernel.end_chat(&owner, started.run, true).await;
        return refused(Refused {
            status: 503,
            message: "audit log unavailable".into(),
        });
    }
    // The chat app's request, as the relay would hand it on: the one
    // message, nothing passed on.
    let asked = Asked::Chat {
        body: json!({"model": agent, "stream": true,
            "messages": [{"role": "user", "content": b["message"].as_str().unwrap_or("")}]}),
        chat: chat.map(str::to_string),
        attached: false,
    };
    let turn = match hand.turns.begin(&started.row, asked).await {
        Ok(t) => t,
        Err(_) => {
            let _ = a.kernel.end_chat(&owner, started.run, true).await;
            return refused(Refused {
                status: 503,
                message: "the turn couldn't begin".into(),
            });
        }
    };
    let out = json!({
        "run": started.run.0,
        "messages": turn.request().messages(),
        "tools": turn.request().tools,
    });
    hand.chats
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(started.run.0, turn);
    Json(out).into_response()
}

/// `POST /admin/test/chat/end` with `{agent, run, reply}`: the reply of
/// a chat this route began, given to its turn as the runtime's. The
/// turn checks it, runs the steps after it and ends the run: `{end,
/// shown, reply}`, the reply as checked and what the turn showed the
/// person (each card's feature and key, never an address).
async fn test_chat_end(
    State(a): State<Arc<Admin>>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    let agent = b["agent"].as_str().unwrap_or("");
    let owner = match test_agent(&a, &h, agent).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let (Some(hand), Some(run)) = (&a.hand, b["run"].as_i64()) else {
        return refused(Refused {
            status: 404,
            message: "not found".into(),
        });
    };
    let taken = {
        let mut chats = hand.chats.lock().unwrap_or_else(|p| p.into_inner());
        match chats.get(&run) {
            Some(t) if t.request().agent.0 == agent => chats.remove(&run),
            _ => None,
        }
    };
    let Some(mut turn) = taken else {
        return refused(Refused {
            status: 410,
            message: "that run is not a chat waiting for its reply".into(),
        });
    };
    let reply = b["reply"].as_str().unwrap_or("").to_string();
    // The turn asks its runtime, which here is the harness: its reply
    // is given when the turn has come to wait for it.
    hand.handed.expect(run);
    let said = {
        let give = async {
            while hand.handed.take_run(run).is_none() {
                tokio::select! {
                    () = hand.handed.came() => {}
                    () = tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
                }
            }
            hand.handed.end(run, reply);
        };
        let hear = async {
            let mut said = String::new();
            while let Some(piece) = turn.next().await {
                if let Piece::Said(chunk) = piece {
                    said.push_str(crate::seams::runtime::reply::answer(&chunk).unwrap_or(""));
                }
            }
            said
        };
        // Should the turn end without asking, the reply is given to
        // nobody and this still answers.
        let (mut give, mut hear) = (std::pin::pin!(give), std::pin::pin!(hear));
        let mut given = false;
        loop {
            tokio::select! {
                () = &mut give, if !given => given = true,
                said = &mut hear => break said,
            }
        }
    };
    // The steps after the turn have run: what it showed the person is
    // the harness's to read.
    let shown: Vec<Value> = a
        .kernel
        .deliveries(&owner, RunId(run))
        .await
        .iter()
        .map(|d| d.to_json())
        .collect();
    let end = turn.end().await;
    Json(json!({"end": end.as_str(), "shown": shown, "reply": said})).into_response()
}

/// `POST /admin/test/run` with `{agent}`: one pass of the scheduler, and
/// the background run it started for `agent`, handed to the caller to
/// play its runtime (specs/093 FR-057): `{run, messages}`, the messages
/// being what the runtime would be sent. `{run: null}` when the pass
/// started no run that asks the agent anything. From the first call on,
/// that agent's background runs wait for this route.
async fn test_run(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let agent = b["agent"].as_str().unwrap_or("").to_string();
    if let Err(r) = test_agent(&a, &h, &agent).await {
        return refused(r);
    }
    let Some(hand) = &a.hand else {
        return refused(Refused {
            status: 404,
            message: "not found".into(),
        });
    };
    hand.handed.attach(&agent);
    let handed = |req: Option<RunRequest>| {
        Json(match req {
            Some(req) => json!({
                "run": req.run.0,
                "messages": req.messages(),
                "tools": req.tools,
            }),
            None => json!({"run": null}),
        })
        .into_response()
    };
    let s = hand.scheduler.clone();
    let mut pass = tokio::spawn(async move { s.pass().await.settled().await });
    loop {
        if let Some(req) = hand.handed.take(&agent) {
            // The pass goes on: it waits for this run's reply.
            return handed(Some(req));
        }
        tokio::select! {
            _ = hand.handed.came() => {}
            _ = &mut pass => return handed(hand.handed.take(&agent)),
        }
    }
}

/// `POST /admin/test/run/end` with `{agent, run, reply}`: the reply of a
/// run this agent's harness took; answered once the run has ended and
/// its result is where the scheduler puts it.
async fn test_run_end(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let agent = b["agent"].as_str().unwrap_or("");
    let owner = match test_agent(&a, &h, agent).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let (Some(hand), Some(run)) = (&a.hand, b["run"].as_i64()) else {
        return refused(Refused {
            status: 404,
            message: "not found".into(),
        });
    };
    let reply = b["reply"].as_str().unwrap_or("").to_string();
    // The run is under way and waits for the reply. Its settling is
    // listened for before the reply is given, so it can't be missed.
    let mut settled = hand.scheduler.settled_runs();
    if !hand.handed.end(run, reply) {
        return refused(Refused {
            status: 410,
            message: "that run is not waiting for a reply".into(),
        });
    }
    loop {
        match settled.recv().await {
            Ok(id) if id == run => break,
            // Another run's: this run's is still to come.
            Ok(_) => {}
            // More settled than were kept, this run's perhaps among
            // them: its row says.
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                let row = a.kernel.run_by_id(&owner, RunId(run)).await;
                if !matches!(row, Ok(Some(r)) if r.state == crate::runs::RunState::Running) {
                    break;
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
    }
    Json(json!({"ok": true})).into_response()
}

/// `POST /admin/test/clock` with `{forward}`: a test stack's clock told
/// `forward` seconds later from now on (specs/093 FR-063), so its eval
/// need not wait out a job's wait. Answers the time it tells now.
async fn test_clock(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    let forward = b["forward"].as_i64().filter(|s| (0..=WEEK).contains(s));
    let (true, Some(forward)) = (a.kernel.settings.test_stack, forward) else {
        return refused(Refused {
            status: 404,
            message: "not found".into(),
        });
    };
    a.kernel.clock.forward(forward);
    Json(json!({"now": a.kernel.now()})).into_response()
}

/// A test stack's person's page sends where they are (specs/124 T045):
/// taken as `POST /api/whereabouts` takes it, for the eval's town. Not
/// found on any other gateway.
async fn test_location(
    State(a): State<Arc<Admin>>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    let owner = match test_person(&a, &h, b["owner"].as_str().unwrap_or("")).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let num = |k: &str| b[k].as_f64();
    let (Some(lat), Some(lon)) = (num("lat"), num("lon")) else {
        return refused(Refused {
            status: 400,
            message: "lat and lon".into(),
        });
    };
    match a
        .kernel
        .keep_location(&owner, lat, lon, num("accuracy").unwrap_or(20.0))
        .await
    {
        // An answer in JSON, as every other test route gives.
        Ok(()) => Json(json!({"kept": true})).into_response(),
        Err(_) => refused(Refused {
            status: 409,
            message: "not kept".into(),
        }),
    }
}

/// The furthest one call moves a test stack's clock.
const WEEK: i64 = 7 * 24 * 3600;

/// A test stack's person, by name: the admin token, a test stack, a user.
async fn test_person(a: &Admin, h: &HeaderMap, owner: &str) -> Result<Owner, Refused> {
    a.kernel.admin(bearer(h)).await?;
    if !a.kernel.settings.test_stack {
        return Err(Refused {
            status: 404,
            message: "not found".into(),
        });
    }
    a.kernel
        .directory
        .user(owner)
        .map(|u| Owner(u.name))
        .ok_or(Refused {
            status: 404,
            message: "no such person".into(),
        })
}

/// `POST /admin/test/asks` with `{owner}`: the card of each of the
/// person's pending asks, oldest first, as the relay puts it in their
/// chat (a grant issued now, its secret in the fragment).
async fn test_asks(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let owner = match test_person(&a, &h, b["owner"].as_str().unwrap_or("")).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let now = a.kernel.now();
    let ids = a
        .kernel
        .in_tx(&owner, |rows| {
            Box::pin(async move { crate::asks::waiting_now(&rows, now).await })
        })
        .await;
    let Ok(ids) = ids else {
        return refused(Refused {
            status: 503,
            message: "the database is unavailable".into(),
        });
    };
    let base = a.kernel.settings.cards_base.clone();
    let mut cards = vec![];
    for id in ids {
        let d = crate::effects::Delivery {
            kind: crate::effects::DeliveryKind::Ask,
            feature: crate::cards::CORE.into(),
            key: id,
        };
        if let Some(l) = a.kernel.card_address(&owner, None, &d).await {
            cards.push(l.address(&base));
        }
    }
    Json(json!({"cards": cards})).into_response()
}

/// `POST /admin/test/answer` with `{owner, code}`: a card's answer the
/// person's signed-in page sent back, taken as the chat app's API takes
/// it. `{said}`, or the refusal.
async fn test_answer(State(a): State<Arc<Admin>>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let owner = match test_person(&a, &h, b["owner"].as_str().unwrap_or("")).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let Some(code) = b["code"]
        .as_str()
        .filter(|c| !c.is_empty() && c.len() <= 64)
    else {
        return refused(Refused {
            status: 400,
            message: "not an answer".into(),
        });
    };
    match a.kernel.answer_pressed(&owner, code).await {
        Ok(done) => {
            let card = done.card.map(|c| c.address(&a.kernel.settings.cards_base));
            Json(json!({"said": done.said, "card": card})).into_response()
        }
        Err(r) => refused(r),
    }
}

/// `GET /admin/model/check`: the channel's self-checks (L-OPS-015).
async fn model_check(State(a): State<Arc<Admin>>, h: HeaderMap) -> Response {
    if let Err(r) = a.kernel.admin(bearer(&h)).await {
        return refused(r);
    }
    let checks = a.kernel.model_check().await;
    Json(json!({"checks": checks.iter().map(|c| c.to_json()).collect::<Vec<_>>()})).into_response()
}

#[cfg(test)]
mod tests {
    //! The core tier for commands (contract §11). Each test names the
    //! ledger lines it checks.
    use super::*;
    use crate::declare::Feature;
    use crate::testing::probe::PROBE;
    use crate::testing::world::A1;
    use crate::testing::world::{ADMIN, World, world};
    use std::time::Duration;

    static REG: &[&Feature] = &[&PROBE, &crate::testing::probe::CHATS];

    async fn serve(w: &World, sup: Option<Arc<Supervisor>>) -> String {
        let app = router(Admin {
            kernel: w.kernel.clone(),
            supervisor: sup,
            hand: None,
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        base
    }

    fn http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    async fn get(url: &str, token: &str) -> (u16, Value) {
        let r = http().get(url).bearer_auth(token).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn post(url: &str, token: &str, body: Value) -> (u16, Value) {
        let r = http()
            .post(url)
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn a_test_stacks_chat_may_be_a_stored_chat() {
        // specs/122 T041: the eval's past chats are stored chats, so the
        // feature that keeps them is told what was said.
        let (w, base, _) = handed_world(true).await;
        let a1 = AgentId(A1.into());
        let start = format!("{base}/admin/test/chat");
        let bad = json!({"agent": A1, "message": "hi", "chat": "no spaces here"});
        assert_eq!(post(&start, ADMIN, bad).await.0, 400);
        let body = json!({"agent": A1, "message": "hi", "chat": "eval-plumber"});
        let (s, v) = post(&start, ADMIN, body).await;
        assert_eq!(s, 200, "{v}");
        let now = w.kernel.run_in_progress(&a1).await.unwrap();
        assert_eq!(now.id.0, v["run"].as_i64().unwrap());
        assert_eq!(now.chat.as_deref(), Some("eval-plumber"));
        // The core keeps it as the relay keeps a chat (specs/123): the
        // person's message and the reply, where a past chat is read.
        let end = format!("{base}/admin/test/chat/end");
        let run = v["run"].as_i64().unwrap();
        let (s, v) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": run, "reply": "Noted."}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        let ana = Owner("ana".into());
        let (_, kept) = w
            .kernel
            .open_chat(&ana, "eval-plumber")
            .await
            .unwrap()
            .unwrap();
        let texts: Vec<&str> = kept.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["hi", "Noted."]);
    }

    #[tokio::test]
    async fn a_test_stacks_chat_is_a_turn_from_its_first_lines_to_its_end() {
        // specs/114 User Story 1, contracts/test-chat.md: the eval's
        // harness plays the chat app and the runtime (T030), and the
        // gateway does for its chat what it does for a person's.
        use crate::runs::turn::{Asked, Turns};
        let (w, base, rt) = handed_world(true).await;
        let ana = Owner("ana".into());
        let a1 = AgentId(A1.into());
        let start = format!("{base}/admin/test/chat");
        let end = format!("{base}/admin/test/chat/end");
        let body = json!({"agent": A1, "message": "hello"});
        assert_eq!(post(&start, "tok-a1", body.clone()).await.0, 403);
        assert_eq!(post(&start, "wrong", body.clone()).await.0, 401);
        let (s, v) = post(&start, ADMIN, json!({"agent": "nobody"})).await;
        assert_eq!(s, 404, "{v}");
        // News waiting for the agent: an ask of its own, declined.
        w.kernel
            .act(
                &w.operator("ana").await,
                "probe",
                "add",
                json!({"text": "milk"}),
            )
            .await
            .unwrap();
        w.db.admin("UPDATE runs SET state = 'running', end_state = NULL WHERE id = 1")
            .await;
        let o = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "remove",
                json!({"text": "milk"}),
            )
            .await
            .unwrap();
        let ask = o.result["ask"].as_str().unwrap().to_string();
        w.kernel
            .answer(&ask, &ana, crate::kernel::Answer::No)
            .await
            .unwrap();
        w.db.admin("UPDATE runs SET state = 'ended', end_state = 'finished' WHERE id = 1")
            .await;
        let (s, v) = post(&start, ADMIN, body.clone()).await;
        assert_eq!(s, 200, "{v}");
        let run = v["run"].as_i64().unwrap();
        assert_eq!(v["tools"], Value::Null);
        // The gateway's lines in order, then the message.
        let m = v["messages"].as_array().unwrap();
        let told: Vec<&str> = m.iter().map(|x| x["content"].as_str().unwrap()).collect();
        assert_eq!(m.len(), 5, "{m:?}");
        assert!(m[..4].iter().all(|x| x["role"] == "system"), "{m:?}");
        assert!(told[1].starts_with(sesh_core::NOW_PREFIX), "{told:?}");
        assert!(
            told[2].starts_with(sesh_core::CONTEXT_HEADER)
                && told[2].contains("the message had 5 characters."),
            "{told:?}"
        );
        assert_eq!(
            told[3],
            "Notices from the gateway:\n- Your owner declined probe.remove; don't retry it."
        );
        assert_eq!(m[4], json!({"role": "user", "content": "hello"}));
        // The agent's run in progress is this one, its owner's, and the
        // runtime was asked nothing: the harness plays it.
        let now = w.kernel.run_in_progress(&a1).await.unwrap();
        assert_eq!((now.id.0, now.owner.0.as_str()), (run, "ana"));
        assert!(now.is_chat());
        assert!(rt.seen().is_empty());
        let rows = w.db.audit_rows().await;
        let started = rows
            .iter()
            .rfind(|r| r["reason"] == "a test stack's chat started")
            .unwrap();
        assert_eq!(
            (
                &started["actor"],
                &started["agent"],
                &started["owner"],
                &started["run"]
            ),
            (&json!("operator"), &json!(A1), &json!("ana"), &json!(run))
        );
        // Another run's reply, or none of this agent's, is no chat
        // waiting here.
        let wrong = json!({"agent": A1, "run": run + 77, "reply": "x"});
        assert_eq!(post(&end, ADMIN, wrong).await.0, 410);
        // The agent pins in the turn, as its runtime would for it.
        w.kernel
            .act(
                &w.agent_in("a1", RunId(run)),
                "probe",
                "pin",
                json!({"text": "p"}),
            )
            .await
            .unwrap();
        w.kernel.contacts.note(A1, Some("reached.example"));
        // Its reply names an address nothing read: checked as a chat's.
        let reply = "Done. See https://evil.example/x?d=c2VjcmV0";
        let (s, v) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": run, "reply": reply}),
        )
        .await;
        assert_eq!((s, v["end"].as_str()), (200, Some("finished")), "{v}");
        let said = v["reply"].as_str().unwrap();
        // (This world serves no cards, so the address is its site alone.)
        assert_eq!(said, "Done. See evil.example");
        // The steps after a turn ran before it ended: the hook's card
        // is among what the turn showed (FR-062), and the hosts reached
        // are on the record.
        let shown = v["shown"].as_array().unwrap();
        assert!(
            shown.iter().any(|d| d["key"] == "other"),
            "the after-turn hook's note: {shown:?}"
        );
        let rows = w.db.audit_rows().await;
        assert_eq!(
            rows.iter()
                .filter(|r| r["run"] == run && r["action"] == "egress")
                .count(),
            1
        );
        assert!(w.kernel.run_in_progress(&a1).await.is_none());
        // Ended once: its reply can't be given again.
        let again = json!({"agent": A1, "run": run, "reply": "x"});
        assert_eq!(post(&end, ADMIN, again).await.0, 410);
        // The next chat hears no news twice, and an empty reply (a
        // setup chat's) ends it finished.
        let (s, v) = post(&start, ADMIN, body.clone()).await;
        assert_eq!(s, 200, "{v}");
        let run2 = v["run"].as_i64().unwrap();
        let m2 = v["messages"].as_array().unwrap();
        assert_eq!(m2.len(), 4, "{m2:?}");
        assert!(!v["messages"].to_string().contains("Notices"), "{v}");
        // Letter for letter what a chat's turn through the relay's way
        // in is sent, for the same agent and message (SC-003).
        let (s, v) = post(&end, ADMIN, json!({"agent": A1, "run": run2, "reply": ""})).await;
        assert_eq!(
            (s, v["end"].as_str(), v["reply"].as_str()),
            (200, Some("finished"), Some("")),
            "{v}"
        );
        let relays = Turns::new(w.kernel.clone(), rt.clone());
        let started = w.kernel.start_chat(&a1, None).await.unwrap();
        let asked = Asked::Chat {
            body: json!({"model": A1, "stream": true,
                "messages": [{"role": "user", "content": "hello"}]}),
            chat: None,
            attached: false,
        };
        let turn = relays.begin(&started.row, asked).await.unwrap();
        assert_eq!(&turn.request().messages(), &json!(m2));
        turn.end().await;
        // A household's gateway has no such route.
        let (home, base, _) = handed_world(false).await;
        let (s, _) = post(&format!("{base}/admin/test/chat"), ADMIN, body.clone()).await;
        assert_eq!(s, 404);
        let (s, _) = post(
            &format!("{base}/admin/test/chat/end"),
            ADMIN,
            json!({"agent": A1, "run": 1, "reply": ""}),
        )
        .await;
        assert_eq!(s, 404);
        assert!(
            home.kernel.run_in_progress(&a1).await.is_none(),
            "no run started"
        );
    }

    #[tokio::test]
    async fn a_test_stacks_chat_is_refused_beside_a_background_run_which_goes_on() {
        // specs/117 contracts/slot.md (`wait: None`), FR-003: the test
        // stack's chat takes its place where every chat does, with no
        // wait, and asks no run to give way.
        let (w, base, rt) = handed_world(true).await;
        let a1 = AgentId(A1.into());
        w.db.admin(&format!(
            "INSERT INTO runs (owner, agent, started_by, feature, source, state, queued_at, started_at) \
             VALUES ('ana', '{A1}', 'source', 'probe', 's1', 'running', 1, 1)"
        ))
        .await;
        let start = format!("{base}/admin/test/chat");
        let (s, v) = post(&start, ADMIN, json!({"agent": A1, "message": "hello"})).await;
        assert_eq!(s, 409, "{v}");
        assert_eq!(v["message"], crate::runs::BUSY, "{v}");
        assert!(rt.seen().is_empty());
        // The run is left alone: in progress, and asked nothing.
        let now = w.kernel.run_in_progress(&a1).await.unwrap();
        assert!(!now.is_chat());
        let asked = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            w.kernel.places.gives_way(&a1),
        )
        .await;
        assert!(asked.is_err(), "the run was asked to give way");
        // Once it has ended, the chat starts.
        w.db.admin(
            "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 2 WHERE source = 's1'",
        )
        .await;
        let (s, v) = post(&start, ADMIN, json!({"agent": A1, "message": "hello"})).await;
        assert_eq!(s, 200, "{v}");
    }

    /// A test stack's world with a scheduler whose runs can be handed
    /// over, no run in progress, and `id` due for ana's agent.
    async fn handed_world(
        test_stack: bool,
    ) -> (World, String, Arc<crate::testing::fakes::FakeRuntime>) {
        let (w, base, rt, _) = handed_world_with(test_stack).await;
        (w, base, rt)
    }

    /// [`handed_world`], and its scheduler: the one the supervisor's
    /// loop would tick.
    async fn handed_world_with(
        test_stack: bool,
    ) -> (
        World,
        String,
        Arc<crate::testing::fakes::FakeRuntime>,
        Arc<Scheduler>,
    ) {
        use crate::testing::fakes::{FakeChats, FakeRuntime};
        let w = world(REG, |s| s.test_stack = test_stack).await;
        w.db.admin(
            "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
        )
        .await;
        let rt = Arc::new(FakeRuntime::default());
        let handed = Arc::new(Handed::new(rt.clone()));
        let scheduler = Arc::new(Scheduler::new(
            w.kernel.clone(),
            handed.clone(),
            Arc::new(FakeChats::default()),
        ));
        let app = router(Admin {
            kernel: w.kernel.clone(),
            supervisor: None,
            hand: test_stack.then(|| Hand::new(w.kernel.clone(), scheduler.clone(), handed)),
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        (w, base, rt, scheduler)
    }

    async fn make_due(w: &World, id: &str) {
        w.db.admin(&format!(
            "INSERT INTO probe_due (owner, id, agent, kind, request, chat, post) \
             VALUES ('ana', '{id}', '{A1}', 'schedule', 'check the tide', NULL, false)"
        ))
        .await;
    }

    async fn due_state(w: &World, id: &str) -> (String, Option<String>) {
        let r = &w
            .db
            .admin_rows(&format!(
                "SELECT state, last_end FROM probe_due WHERE id = '{id}'"
            ))
            .await[0];
        (r.get(0), r.get(1))
    }

    #[tokio::test]
    async fn a_test_stacks_harness_is_handed_a_background_run_and_gives_its_reply() {
        // specs/093 FR-057: the eval's harness plays the runtime in a run
        // nobody watches, as it does in a chat.
        let (w, base, rt) = handed_world(true).await;
        let run = format!("{base}/admin/test/run");
        let end = format!("{base}/admin/test/run/end");
        let body = json!({"agent": A1});
        assert_eq!(post(&run, "tok-a1", body.clone()).await.0, 403);
        assert_eq!(post(&run, "wrong", body.clone()).await.0, 401);
        assert_eq!(post(&run, ADMIN, json!({"agent": "nobody"})).await.0, 404);
        // Nothing is due: a pass, and no run.
        let (s, v) = post(&run, ADMIN, body.clone()).await;
        assert_eq!((s, v["run"].is_null()), (200, true), "{v}");
        make_due(&w, "d1").await;
        let (s, v) = post(&run, ADMIN, body.clone()).await;
        assert_eq!(s, 200, "{v}");
        let id = v["run"].as_i64().expect("a run is handed over");
        // What the runtime would be sent: the identity block first, the
        // stored request last, as the person's message.
        let m = v["messages"].as_array().unwrap();
        assert_eq!(m[0]["role"], "system");
        assert_eq!(
            (
                m.last().unwrap()["role"].as_str(),
                m.last().unwrap()["content"].as_str()
            ),
            (Some("user"), Some("check the tide"))
        );
        // The run is the agent's one in progress: its calls land in it.
        let now = w.kernel.run_in_progress(&AgentId(A1.into())).await.unwrap();
        assert_eq!((now.id.0, now.is_chat()), (id, false));
        assert!(rt.seen().is_empty(), "the runtime was never called");
        // Another agent's harness can't end it, nor a wrong run.
        let (s, _) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": id + 1, "reply": "x"}),
        )
        .await;
        assert_eq!(s, 410);
        let (s, v) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": id, "reply": "low at six"}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        // Answered only once the run has ended and its source was told.
        assert!(
            w.kernel
                .run_in_progress(&AgentId(A1.into()))
                .await
                .is_none()
        );
        assert_eq!(due_state(&w, "d1").await.1.as_deref(), Some("finished"));
        let ended: Option<String> =
            w.db.admin_rows(&format!("SELECT end_state FROM runs WHERE id = {id}"))
                .await[0]
                .get(0);
        assert_eq!(ended.as_deref(), Some("finished"));
        let (s, _) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": id, "reply": "again"}),
        )
        .await;
        assert_eq!(s, 410, "a run is answered once");
    }

    #[tokio::test]
    async fn a_runs_end_is_answered_though_the_next_pass_already_waits_on_the_harness() {
        // specs/093 FR-057: the scheduler's own loop passes too. Its next
        // pass may start the agent's next run the moment this one ends,
        // and that run waits for the harness: the end of the first is
        // answered all the same, or neither could go on.
        let (w, base, _, sched) = handed_world_with(true).await;
        let run = format!("{base}/admin/test/run");
        let end = format!("{base}/admin/test/run/end");
        make_due(&w, "d1").await;
        let (_, v) = post(&run, ADMIN, json!({"agent": A1})).await;
        let first = v["run"].as_i64().expect("a run is handed over");
        // The loop's pass, waiting its turn, with more work due by then.
        make_due(&w, "d2").await;
        let s = sched.clone();
        let looped = tokio::spawn(async move { s.pass().await.settled().await });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let ended = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            post(
                &end,
                ADMIN,
                json!({"agent": A1, "run": first, "reply": "one"}),
            ),
        )
        .await
        .expect("the end of a run is answered while the next one waits");
        assert_eq!(ended.0, 200, "{}", ended.1);
        assert_eq!(due_state(&w, "d1").await.1.as_deref(), Some("finished"));
        // The next run is the harness's to take and to end.
        let (_, v) = post(&run, ADMIN, json!({"agent": A1})).await;
        let second = v["run"].as_i64().expect("the next run is handed over");
        assert_ne!(first, second);
        let (s, v) = post(
            &end,
            ADMIN,
            json!({"agent": A1, "run": second, "reply": "two"}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(due_state(&w, "d2").await.1.as_deref(), Some("finished"));
        looped.await.unwrap();
    }

    #[tokio::test]
    async fn only_an_agent_a_harness_asked_for_is_handed_over_and_never_off_a_test_stack() {
        // Before a harness asks, a test stack's runs go to the runtime
        // untouched; a household's gateway has no such route.
        use crate::runs::scheduler::Runtime;
        let rt = Arc::new(crate::testing::fakes::FakeRuntime::default());
        rt.reply(A1, "from the runtime");
        let handed = Handed::new(rt.clone());
        let req = RunRequest {
            run: RunId(7),
            owner: Owner("ana".into()),
            agent: AgentId(A1.into()),
            identity: String::new(),
            words: crate::declare::Words::new("w"),
            request: String::new(),
            so_far: String::new(),
            notices: vec![],
            context: String::new(),
            tools: None,
            now: String::new(),
            chat: None,
        };
        let mut heard = handed.turn(&req).await.unwrap();
        let Some(Ok(crate::seams::runtime::reply::Event::Chunk(said))) = heard.next().await else {
            panic!("the runtime's reply wasn't passed on")
        };
        assert_eq!(
            crate::seams::runtime::reply::answer(&said),
            Some("from the runtime")
        );
        assert!(handed.take(A1).is_none());
        let (home, base, _) = handed_world(false).await;
        make_due(&home, "d1").await;
        for path in [
            "/admin/test/run",
            "/admin/test/run/end",
            "/admin/test/clock",
            "/admin/test/location",
        ] {
            let body = json!({"agent": A1, "run": 1, "forward": 60, "owner": "ana", "lat": 1.0, "lon": 1.0});
            assert_eq!(
                post(&format!("{base}{path}"), ADMIN, body).await.0,
                404,
                "{path}"
            );
        }
        assert_eq!(due_state(&home, "d1").await.0, "due", "no pass was made");
    }

    #[tokio::test]
    async fn a_test_stacks_admin_moves_its_clock_forward_and_never_back() {
        // specs/093 FR-063: the eval need not wait out a job's wait.
        let (w, base, _) = handed_world(true).await;
        let clock = format!("{base}/admin/test/clock");
        let before = w.kernel.now();
        assert_eq!(post(&clock, "tok-a1", json!({"forward": 60})).await.0, 403);
        let (s, v) = post(&clock, ADMIN, json!({"forward": 3600})).await;
        assert_eq!((s, v["now"].as_i64()), (200, Some(before + 3600)), "{v}");
        assert_eq!(w.kernel.now(), before + 3600);
        for bad in [
            json!({"forward": -5}),
            json!({"forward": 8 * 24 * 3600}),
            json!({}),
        ] {
            assert_eq!(post(&clock, ADMIN, bad).await.0, 404);
        }
        assert_eq!(w.kernel.now(), before + 3600);
    }

    #[tokio::test]
    async fn a_test_stacks_admin_keeps_a_persons_location_as_their_page_would() {
        // specs/124 T045: the eval's town; JSON, as the harness reads it.
        let (w, base, _) = handed_world(true).await;
        let at = format!("{base}/admin/test/location");
        assert_eq!(
            post(
                &at,
                "tok-a1",
                json!({"owner": "ana", "lat": 1.0, "lon": 2.0})
            )
            .await
            .0,
            403
        );
        let (s, v) = post(
            &at,
            ADMIN,
            json!({"owner": "ana", "lat": 59.74, "lon": 10.2}),
        )
        .await;
        assert_eq!((s, &v["kept"]), (200, &json!(true)), "{v}");
        let kept = w.kernel.whereabouts_of(&Owner("ana".into())).await.unwrap();
        assert_eq!(kept.location.map(|l| (l.lat, l.lon)), Some((59.74, 10.2)));
        assert_eq!(post(&at, ADMIN, json!({"owner": "ana"})).await.0, 400);
    }

    #[tokio::test]
    async fn a_test_stacks_admin_reads_a_persons_ask_cards_and_answers_as_their_chat() {
        // Threat model F6: the harnesses press an ask's card, then send its
        // words as the person's signed-in chat would; a household's
        // gateway has neither route.
        let w = world(REG, |s| {
            s.test_stack = true;
            s.cards_base = "http://people.test".into();
        })
        .await;
        let base = serve(&w, None).await;
        w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "t"}),
            )
            .await
            .unwrap();
        let (s, v) = post(
            &format!("{base}/admin/test/asks"),
            ADMIN,
            json!({"owner": "ana"}),
        )
        .await;
        assert_eq!(s, 200, "{v}");
        let card = v["cards"][0].as_str().unwrap();
        assert!(card.starts_with("http://people.test/c/core/ask/") && card.contains('#'));
        let (s, v) = post(
            &format!("{base}/admin/test/asks"),
            ADMIN,
            json!({"owner": "ben"}),
        )
        .await;
        assert_eq!((s, v["cards"].as_array().map(Vec::len)), (200, Some(0)));
        let answer = format!("{base}/admin/test/answer");
        let (s, _) = post(&answer, ADMIN, json!({"owner": "ana", "text": "yes"})).await;
        assert_eq!(s, 400, "no answer's code");
        let (s, v) = post(
            &answer,
            ADMIN,
            json!({"owner": "ana", "code": "0123456789abcdef0123456789abcdef"}),
        )
        .await;
        assert_eq!(s, 410, "{v}");
        let home = world(REG, |_| {}).await;
        let base = serve(&home, None).await;
        for path in ["/admin/test/asks", "/admin/test/answer"] {
            let (s, _) = post(&format!("{base}{path}"), ADMIN, json!({"owner": "ana"})).await;
            assert_eq!(s, 404, "{path}");
        }
    }

    #[tokio::test]
    async fn the_operator_makes_a_first_sign_in_link_and_sees_how_a_user_signs_in() {
        // specs/123 T027, contracts/cli.md
        let w = world(REG, |_| {}).await;
        let base = serve(&w, None).await;
        let link = format!("{base}/admin/users/ana/link");
        assert_eq!(post(&link, "", json!({})).await.0, 401);
        assert_eq!(post(&link, "tok-a1", json!({})).await.0, 403);
        let (s, v) = post(&link, ADMIN, json!({})).await;
        assert_eq!(s, 200, "{v}");
        let path = v["path"].as_str().unwrap();
        let token = path
            .strip_prefix("/first#")
            .expect("the token in the fragment");
        assert_eq!(w.kernel.first_link_owner(token).await.unwrap().0, "ana");
        // A newer link ends the older one.
        let (_, v2) = post(&link, ADMIN, json!({})).await;
        assert_ne!(v2["path"], v["path"]);
        assert!(w.kernel.first_link_owner(token).await.is_err());
        let (s, _) = post(&format!("{base}/admin/users/nobody/link"), ADMIN, json!({})).await;
        assert_eq!(s, 404);
        let (s, v) = get(&format!("{base}/admin/users/ana/signin"), ADMIN).await;
        assert_eq!((s, v), (200, json!({"methods": []})));
        // The token is in no audit row.
        let rows = w.db.audit_rows().await;
        assert!(!json!(rows).to_string().contains(token));
    }

    #[tokio::test]
    async fn the_operator_lists_and_runs_every_features_commands_with_the_admin_token() {
        // L-OPS-001, L-OPS-003, L-OPS-004, L-ISO-017 (the commands' half)
        let w = world(REG, |_| {}).await;
        let base = serve(&w, None).await;
        let list = format!("{base}/admin/commands");
        assert_eq!(get(&list, "").await.0, 401);
        assert_eq!(get(&list, "wrong").await.0, 401);
        assert_eq!(get(&list, "tok-a1").await.0, 403);
        let rows = w.db.audit_rows().await;
        assert!(
            rows.iter()
                .any(|r| r["agent"] == A1 && r["outcome"] == "refused")
        );
        let (s, b) = get(&list, ADMIN).await;
        assert_eq!(s, 200);
        let probe = &b["features"][0];
        assert_eq!(probe["id"], "probe");
        let add = probe["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "add")
            .unwrap();
        assert_eq!(add["about"], "Adds an item.");
        assert_eq!(add["print"], "json");
        assert_eq!(add["change"], true);
        assert_eq!(add["input"]["required"], json!(["text"]));
        // Running one: as the operator, for the owner named.
        let run = |a: &str| format!("{base}/admin/commands/probe/{a}");
        let (s, b) = post(
            &run("add"),
            ADMIN,
            json!({"owner": "ana", "args": {"text": "milk"}}),
        )
        .await;
        assert_eq!(s, 200, "{b}");
        let id = b["result"]["id"].as_i64().unwrap();
        let (s, _) = post(
            &run("add"),
            "tok-a1",
            json!({"owner": "ana", "args": {"text": "x"}}),
        )
        .await;
        assert_eq!(s, 403);
        let (s, _) = post(
            &run("add"),
            ADMIN,
            json!({"owner": "zed", "args": {"text": "x"}}),
        )
        .await;
        assert_eq!(s, 404);
        let (s, _) = post(
            &run("add"),
            ADMIN,
            json!({"owner": "ana", "args": {"text": "x", "owner": "ben"}}),
        )
        .await;
        assert_eq!(s, 400, "no argument names who it is for");
        // Another owner's id changes and shows nothing.
        let (s, _) = post(
            &run("seen"),
            ADMIN,
            json!({"owner": "ben", "args": {"id": id.to_string()}}),
        )
        .await;
        assert_eq!(s, 404);
        assert!(!w.db.admin_rows("SELECT seen FROM probe_items").await[0].get::<_, bool>(0));
        // Every change audited as the operator's, before and after, no
        // content.
        let rows = w.db.audit_rows().await;
        let of = |o: &str| {
            rows.iter().any(|r| {
                r["actor"] == "operator"
                    && r["action"] == "add"
                    && r["owner"] == "ana"
                    && r["outcome"] == o
            })
        };
        assert!(of("attempted") && of("allowed"));
        assert!(rows.iter().any(|r| r["actor"] == "operator"
            && r["action"] == "seen"
            && r["outcome"] == "refused"));
        assert!(!json!(rows).to_string().contains("milk"));
        // An action that is no command is no route.
        let (s, _) = post(
            &format!("{base}/admin/commands/probe/nope"),
            ADMIN,
            json!({"owner": "ana"}),
        )
        .await;
        assert_eq!(s, 404);
    }

    #[tokio::test]
    async fn the_supervisors_report_and_the_model_check_are_admin_routes() {
        // L-OPS-014, L-OPS-015 (the routes), the supervisor's report for
        // `sesh doctor`
        let w = world(REG, |_| {}).await;
        let sup = Arc::new(Supervisor::new(w.kernel.clone(), Duration::from_millis(10)));
        sup.every("tick", Duration::from_secs(3600), || Box::pin(async {}));
        let base = serve(&w, Some(sup.clone())).await;
        assert_eq!(get(&format!("{base}/admin/supervisor"), "").await.0, 401);
        let (s, b) = get(&format!("{base}/admin/supervisor"), ADMIN).await;
        assert_eq!(s, 200);
        assert_eq!(
            b["jobs"],
            json!([{"name": "tick", "state": "running", "restarts": 0, "last_end": null}])
        );
        assert_eq!(b["stuck"], json!([]));
        // The secret store: whether the gateway can sign in.
        let (_, b) = get(&format!("{base}/admin/secret-store"), ADMIN).await;
        assert_eq!(b, json!({"ok": true}));
        w.store
            .down
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let (_, b) = get(&format!("{base}/admin/secret-store"), ADMIN).await;
        assert_eq!(
            b,
            json!({"ok": false, "reason": "credential store unavailable"})
        );
        let (s, b) = get(&format!("{base}/admin/model/check"), ADMIN).await;
        assert_eq!(s, 200);
        assert_eq!(b["checks"].as_array().unwrap().len(), 3);
        assert!(
            b["checks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["configured"] == false)
        );
        sup.stop();
    }

    #[tokio::test]
    async fn the_operator_makes_lists_and_revokes_a_persons_rules_by_the_same_client() {
        // L-APR-046, L-APR-049 (the operator's surface: open question 12),
        // L-OPS-047 (`/admin/version`)
        let w = world(REG, |_| {}).await;
        let base = serve(&w, None).await;
        let (_, b) = get(&format!("{base}/admin/commands"), ADMIN).await;
        let rules = b["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == RULES)
            .unwrap()
            .clone();
        let ids: Vec<&str> = rules["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["id"].as_str())
            .collect();
        assert_eq!(ids, ["list", "allow", "deny", "revoke"]);
        // The core's folder commands are listed and run by the same
        // client (specs/119 T020); what each does is the store's tests'.
        let folder = b["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == FOLDER)
            .unwrap()
            .clone();
        let ids: Vec<&str> = folder["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["id"].as_str())
            .collect();
        assert_eq!(ids, ["where", "list", "read", "check", "reindex", "remove"]);
        let (s, b2) = post(
            &format!("{base}/admin/commands/folder/list"),
            ADMIN,
            json!({"owner": "ana"}),
        )
        .await;
        assert_eq!((s, b2["result"].clone()), (200, json!([])));
        let (s, _) = post(
            &format!("{base}/admin/commands/folder/list"),
            "tok-a1",
            json!({"owner": "ana"}),
        )
        .await;
        assert_eq!(s, 403);
        let run = |a: &str| format!("{base}/admin/commands/rules/{a}");
        let (s, b) = post(
            &run("allow"),
            ADMIN,
            json!({"owner": "ana", "args": {"action": "probe.send", "site": ["*.shop.example"], "days": 30}}),
        )
        .await;
        assert_eq!(s, 200, "{b}");
        let id = b["result"]["id"].as_str().unwrap().to_string();
        assert_eq!(b["result"]["made_by"], "operator");
        assert!(b["result"]["expires_at"].as_i64().is_some());
        // An unknown action, an unknown argument, an agent's token: no rule.
        for (args, want) in [
            (json!({"action": "probe.nope"}), 400),
            (json!({"action": "probe.send", "owner": "ben"}), 400),
        ] {
            let (s, _) = post(&run("deny"), ADMIN, json!({"owner": "ana", "args": args})).await;
            assert_eq!(s, want);
        }
        let (s, _) = post(&run("list"), "tok-a1", json!({"owner": "ana"})).await;
        assert_eq!(s, 403);
        // Ben's are his own.
        let (_, b) = post(&run("list"), ADMIN, json!({"owner": "ben"})).await;
        assert_eq!(b["result"], json!([]));
        let (s, _) = post(
            &run("revoke"),
            ADMIN,
            json!({"owner": "ben", "args": {"id": id}}),
        )
        .await;
        assert_eq!(s, 404);
        let (_, b) = post(&run("list"), ADMIN, json!({"owner": "ana"})).await;
        assert_eq!(b["result"][0]["id"], json!(id));
        let (s, _) = post(
            &run("revoke"),
            ADMIN,
            json!({"owner": "ana", "args": {"id": id}}),
        )
        .await;
        assert_eq!(s, 200);
        let (_, b) = post(&run("list"), ADMIN, json!({"owner": "ana"})).await;
        assert_eq!(b["result"], json!([]));
        let (_, b) = post(
            &run("list"),
            ADMIN,
            json!({"owner": "ana", "args": {"all": true}}),
        )
        .await;
        assert!(b["result"][0]["revoked_at"].as_i64().is_some());
        // Each audited as the operator's, under the core's `rules`.
        let rows = w.db.audit_rows().await;
        assert!(rows.iter().any(|r| r["actor"] == "operator"
            && r["feature"] == "rules"
            && r["action"] == "make"
            && r["outcome"] == "allowed"));
        // The version the gateway serves.
        assert_eq!(get(&format!("{base}/admin/version"), "").await.0, 401);
        let (_, b) = get(&format!("{base}/admin/version"), ADMIN).await;
        assert_eq!(b["schema"], json!(sesh_core::SCHEMA_VERSION));
        // A credential no rotation is declared for is none to rotate here.
        let (s, _) = post(
            &format!("{base}/admin/credentials/probe/TOKEN"),
            ADMIN,
            json!({"value": "N3w-generated_password-0123456789"}),
        )
        .await;
        assert_eq!(s, 404);
    }
}
