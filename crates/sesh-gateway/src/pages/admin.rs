//! The operator's secret-store check and the adopted services' admin
//! passwords (specs/014 contracts/gateway-admin.md). Nothing here reads,
//! returns or audits a value.

use super::*;

/// `sesh doctor`'s `secret-store` check: a fresh login to the store.
pub(super) async fn secret_store_status(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match gw.secrets.check().await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(why) => Json(json!({"ok": false, "reason": why})).into_response(),
    }
}

/// A generated password's shape: what `sesh` makes, and nothing that
/// could break out of a request or a log line.
fn valid_password(p: &str) -> bool {
    (24..=128).contains(&p.len())
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

enum Service {
    Paperless,
    Miniflux,
}

/// Sets one adopted service's admin password through its own module,
/// audited before and after, like every change (ADR 0020).
async fn set_admin_password(
    gw: &Gateway,
    headers: &HeaderMap,
    b: &Value,
    svc: Service,
) -> Response {
    if !admin_ok(gw, headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let new = b["password"].as_str().unwrap_or("");
    if !valid_password(new) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok": false, "reason": "the password must be 24 to 128 of A-Z, a-z, 0-9, - and _"})),
        )
            .into_response();
    }
    let connector = match svc {
        Service::Paperless => "docs",
        Service::Miniflux => "feeds",
    };
    let method = Some("admin-password");
    if !audit(
        gw,
        "operator",
        Some(connector),
        method,
        "attempted",
        "admin password change".into(),
    )
    .await
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({"ok": false, "reason": "the audit log is unavailable; nothing was changed"}),
            ),
        )
            .into_response();
    }
    let up = &gw.settings.upstreams;
    let r = match svc {
        Service::Paperless => {
            gw.paperless
                .set_admin_password(up.paperless.trim_end_matches('/'), new)
                .await
        }
        Service::Miniflux => gw.miniflux.set_admin_password(&up.miniflux, new).await,
    };
    match r {
        Ok(()) => {
            audit(
                gw,
                "operator",
                Some(connector),
                method,
                "allowed",
                "admin password changed".into(),
            )
            .await;
            Json(json!({"ok": true})).into_response()
        }
        Err(why) => {
            audit(
                gw,
                "operator",
                Some(connector),
                method,
                "failed",
                format!("admin password not changed: {why}"),
            )
            .await;
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({"ok": false, "reason": why})),
            )
                .into_response()
        }
    }
}

pub(super) async fn paperless_admin_password(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    set_admin_password(&gw, &headers, &b, Service::Paperless).await
}

pub(super) async fn feeds_admin_password(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    set_admin_password(&gw, &headers, &b, Service::Miniflux).await
}

/// `GET /admin/model/check` (specs/026 FR-014): runs the model channel's
/// self-checks, with content of sesh's own, and says how each went.
pub(super) async fn model_check(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let checks: Vec<Value> = crate::model::check(&gw)
        .await
        .iter()
        .map(crate::model::Check::to_json)
        .collect();
    Json(json!({"checks": checks})).into_response()
}

/// `sesh doctor`'s `paperless` check (specs/005): the gateway can reach it.
pub(super) async fn paperless_status(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let base = gw.settings.upstreams.paperless.trim_end_matches('/');
    match gw.paperless.check(base).await {
        Ok(()) => Json(json!({"state": "ok"})).into_response(),
        Err(m) => Json(json!({"state": "unavailable", "message": m})).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::calls::tests::gateway;
    use sesh_core::GatewaySettings;

    async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, admin_router(gw)).await });
        url
    }

    #[tokio::test]
    async fn the_secret_store_check_reports_a_refused_login() {
        // specs/014 FR-005, SC-006.
        let http = reqwest::Client::new();
        let ok = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(ok).await;
        let r = http
            .get(format!("{url}/admin/secret-store"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401, "admin only");
        let v: Value = http
            .get(format!("{url}/admin/secret-store"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(v["ok"], true, "{v}");
        let mut g = gateway(Audit::memory(), GatewaySettings::default());
        g.secrets = crate::secrets::SecretStore::broken();
        let url = serve(Arc::new(g)).await;
        let v: Value = http
            .get(format!("{url}/admin/secret-store"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            (v["ok"].as_bool(), v["reason"].as_str()),
            (Some(false), Some("credential store unavailable"))
        );
    }

    #[tokio::test]
    async fn an_admin_password_change_is_audited_without_its_value() {
        // specs/014 analysis E2, A2.
        let mut s = GatewaySettings::default();
        s.upstreams.miniflux = crate::connectors::feeds::tests::fake_miniflux(
            crate::connectors::feeds::tests::seeded(),
        )
        .await;
        let mut g = gateway(Audit::memory(), s);
        g.miniflux = crate::connectors::feeds::Miniflux::new("sesh-gateway", "old");
        let gw = Arc::new(g);
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let new = "Zq9_-".repeat(9)[..43].to_string();
        let post = |pw: String| {
            http.post(format!("{url}/admin/feeds/admin-password"))
                .bearer_auth("admin-token")
                .json(&json!({"password": pw}))
                .send()
        };
        let r = post("short".into()).await.unwrap();
        assert_eq!(r.status(), 400);
        let r = post(new.clone()).await.unwrap();
        assert_eq!(r.status(), 200);
        let e = gw.audit.entries();
        let outcomes: Vec<_> = e.iter().map(|x| x.outcome).collect();
        assert_eq!(outcomes, ["attempted", "allowed"], "{e:?}");
        assert_eq!(e[1].method.as_deref(), Some("admin-password"));
        assert!(
            !format!("{e:?}").contains(&new),
            "the value reached the audit log"
        );
        let r = http
            .post(format!("{url}/admin/paperless/admin-password"))
            .json(&json!({"password": new}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
    }

    #[test]
    fn a_generated_password_has_the_accepted_shape() {
        // specs/014 analysis A2: sesh's generated values (43 base64url
        // characters) pass; anything that could break a request doesn't.
        assert!(valid_password(&"aB3_-".repeat(9)[..43]));
        for bad in [
            "short",
            "has space here and enough length!",
            &"x".repeat(129),
            "quote\"inside-a-long-enough-value",
        ] {
            assert!(!valid_password(bad), "{bad}");
        }
    }
}
