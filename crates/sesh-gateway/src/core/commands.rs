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
//!
//! Every route needs the admin token; an agent's token in its place is
//! refused and audited against that agent.

use super::audit::{Entry, Outcome as Logged, Who};
use super::declare::{Does, Print};
use super::deferred::{JobState, Supervisor};
use super::kernel::{Kernel, Refused};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

/// What the admin routes serve from.
pub struct Admin {
    pub kernel: Arc<Kernel>,
    pub supervisor: Option<Arc<Supervisor>>,
}

pub fn router(admin: Admin) -> Router {
    Router::new()
        .route("/admin/commands", get(list))
        .route("/admin/commands/{feature}/{action}", post(run))
        .route("/admin/cards/{feature}/{card}", post(card))
        .route("/admin/supervisor", get(report))
        .route("/admin/model/check", get(model_check))
        .route("/admin/secret-store", get(secret_store))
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
            let mut e = Entry::new(Who::Agent(a.name), Logged::Refused);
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
        let features: Vec<Value> = self
            .registry
            .iter()
            .filter_map(|f| {
                let cards: Vec<Value> = f
                    .cards
                    .iter()
                    .map(|c| json!({"id": c.id, "label": c.label.text()}))
                    .collect();
                let actions: Vec<Value> = f
                    .actions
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
        json!({"features": features})
    }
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
        Ok(l) => Json(json!({
            "path": l.path,
            "secret": l.secret,
            "address": format!(
                "{}{}#{}",
                a.kernel.settings.cards_base.trim_end_matches('/'),
                l.path,
                l.secret
            ),
            "expires_at": l.expires_at,
        }))
        .into_response(),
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
    match a.kernel.act(&who, &feature, &action, args).await {
        Ok(o) => {
            // An action that asks the person for a login gives the
            // operator the credential card's page to hand them: its secret
            // in the fragment only, one use, lasting the card's time.
            let mut cards = vec![];
            for e in &o.effects {
                if let super::cx::Effect::NeedCredential(h) = e
                    && let Some(link) = a
                        .kernel
                        .login_link(&super::cx::Owner(owner.to_string()), &feature, h, None)
                        .await
                {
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
    use crate::core::declare::Feature;
    use crate::core::testing::probe::PROBE;
    use crate::core::testing::world::{ADMIN, World, world};
    use std::time::Duration;

    static REG: &[&Feature] = &[&PROBE];

    async fn serve(w: &World, sup: Option<Arc<Supervisor>>) -> String {
        let app = router(Admin {
            kernel: w.kernel.clone(),
            supervisor: sup,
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
                .any(|r| r["agent"] == "a1" && r["outcome"] == "refused")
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
}
