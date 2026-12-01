//! The operator's credential and site-login forms, and the list of
//! declared credentials (specs/004, specs/010).

use super::*;

/// Credentials the operator may fill: each connector's, plus the Google
/// OAuth client's (specs/005 research.md R3). The Google ones are listed
/// only once an agent uses a Google connector, unless `all`.
pub(super) fn declared_credentials(gw: &Gateway, all: bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = gw
        .connectors
        .iter()
        .flat_map(|c| c.credentials.iter().map(|n| (c.name.clone(), n.clone())))
        .collect();
    let uses_google = gw.agents.all().iter().any(|a| {
        a.connectors
            .iter()
            .any(|c| ["mail", "calendar", "contacts"].contains(&c.as_str()))
    });
    if all || uses_google {
        for n in ["CLIENT_ID", "CLIENT_SECRET"] {
            out.push(("google".into(), n.into()));
        }
    }
    out
}

/// `sesh browser login <owner> <site>` (specs/010 R7): a one-time form for
/// an owner's login to one site.
pub(super) async fn admin_site_login_form(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("");
    let site = b["site"].as_str().unwrap_or("");
    if !crate::browser::sites::valid_site(site) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "give the site as a plain domain name, like example.org"})),
        )
            .into_response();
    }
    if gw.users.get(owner).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "no such user"})),
        )
            .into_response();
    }
    let Some(url) = site_login_form(&gw, owner, site).await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    audit(
        &gw,
        "operator",
        Some("browser"),
        None,
        "allowed",
        format!("browser.login_form {owner} {site}"),
    )
    .await;
    Json(json!({"url": url, "expires_in_secs": gw.settings.form_ttl_secs})).into_response()
}

/// Makes a one-time form for `owner`'s login to `site`; its address,
/// with the form's secret in the fragment. The caller has checked who
/// asks and audits it.
pub(super) async fn site_login_form(gw: &Gateway, owner: &str, site: &str) -> Option<String> {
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
        expires_at: at + gw.settings.form_ttl_secs,
        used_at: None,
    };
    gw.approvals.insert_form(&f).await.ok()?;
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    Some(format!("{base}/form/{}#{secret}", f.id))
}

pub(super) async fn admin_form(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let connector = b["connector"].as_str().unwrap_or("");
    let name = b["name"].as_str().unwrap_or("");
    let declared = declared_credentials(&gw, true)
        .iter()
        .any(|(c, n)| c == connector && n == name);
    if !declared {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "that connector declares no such credential"})),
        )
            .into_response();
    }
    let secret = approvals::new_secret();
    let at = approvals::now();
    let f = Form {
        id: approvals::new_id(),
        connector: connector.into(),
        name: name.into(),
        secret_sha256: approvals::sha256_hex(&secret),
        created_at: at,
        expires_at: at + gw.settings.form_ttl_secs,
        used_at: None,
    };
    if gw.approvals.insert_form(&f).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    audit(
        &gw,
        "operator",
        Some(connector),
        None,
        "allowed",
        format!("credential.request {connector}/{name}"),
    )
    .await;
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    Json(json!({"url": format!("{base}/form/{}#{secret}", f.id), "expires_in_secs": gw.settings.form_ttl_secs})).into_response()
}

pub(super) async fn admin_credentials(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut out = vec![];
    for (c, n) in declared_credentials(&gw, false) {
        let state = match gw.secrets.get(&sesh_core::credential_key(&c, &n)).await {
            Ok(Some(_)) => "set",
            Ok(None) => "missing",
            Err(_) => "unavailable",
        };
        out.push(json!({"connector": c, "name": n, "state": state}));
    }
    Json(Value::Array(out)).into_response()
}
