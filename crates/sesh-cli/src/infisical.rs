//! Seam use for the secret store's set-up (specs/004 research.md R5): the
//! only module where the CLI reaches Infisical, over its loopback port,
//! and only to bootstrap it. It creates the instance admin, project `sesh`
//! and machine identity `sesh-gateway` (universal auth, project member),
//! and never reads or writes a credential.

use crate::host::http::Http;
use crate::secrets::{self, Secrets};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub const ADMIN_EMAIL: &str = "admin@sesh.local";

pub fn base_url() -> String {
    let port = std::env::var("SESH_INFISICAL_PORT").unwrap_or_else(|_| "8222".into());
    format!("http://127.0.0.1:{port}")
}

fn ok(r: crate::host::http::Reply, what: &str) -> Result<Value> {
    if r.status != 200 {
        bail!(
            "Infisical refused to {what} ({}): {}",
            r.status,
            r.body.to_string().chars().take(200).collect::<String>()
        );
    }
    Ok(r.body)
}

fn field(v: &Value, path: &str, what: &str) -> Result<String> {
    v.pointer(path)
        .and_then(Value::as_str)
        .map(str::to_string)
        .with_context(|| format!("Infisical's {what} reply had no {path}"))
}

/// The recovery paths when the admin token is gone (contracts/cli.md).
fn lost_token(dir_hint: &str, why: &str) -> anyhow::Error {
    secrets::refuse(format!(
        "{why}, but INFISICAL_ADMIN_TOKEN is missing from secrets.env. {dir_hint}, or start the store again with: sesh secret reset-store --yes (deletes every stored credential)."
    ))
}

fn already(r: &crate::host::http::Reply) -> bool {
    matches!(r.status, 400 | 409 | 422) && r.body.to_string().to_lowercase().contains("already")
}

/// Sets up Infisical, resuming where an earlier run stopped (specs/014
/// research.md R4): each value is saved by `save` before the next call,
/// and each step is skipped when its value is saved. Returns true if it
/// finished a setup (the gateway must then restart for its credentials).
pub fn ensure(
    http: &dyn Http,
    secrets: &mut Secrets,
    backup_hint: &str,
    save: &mut dyn FnMut(&Secrets) -> Result<()>,
) -> Result<bool> {
    if secrets
        .get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET)
        .is_some()
    {
        return Ok(false);
    }
    let url = base_url();
    fn get(secrets: &Secrets, k: &str) -> Result<String> {
        secrets
            .get(k)
            .map(str::to_string)
            .with_context(|| format!("{k} missing; run `sesh init`"))
    }
    // 1. The bootstrap, which Infisical answers only once.
    let admin = match secrets.get(secrets::INFISICAL_ADMIN_TOKEN) {
        // sesh's own admin login, when it has one, outlives the setup's
        // token (a new INFISICAL_AUTH_SECRET voids that).
        Some(_)
            if secrets
                .get(secrets::INFISICAL_ADMIN_CLIENT_SECRET)
                .is_some() =>
        {
            admin_token(http, secrets)?
        }
        Some(t) => t.to_string(),
        None if secrets.get(secrets::INFISICAL_ORG_ID).is_some() => {
            return Err(lost_token(backup_hint, "the secret store was set up"));
        }
        None => {
            let body = json!({"email": ADMIN_EMAIL, "password": get(secrets, "INFISICAL_ADMIN_PASSWORD")?,
                "organization": "sesh", "setupToken": get(secrets, "INFISICAL_SETUP_TOKEN")?});
            let r = http.post(&format!("{url}/api/v1/admin/bootstrap"), None, &body)?;
            if already(&r) {
                return Err(lost_token(
                    backup_hint,
                    "the secret store was bootstrapped earlier",
                ));
            }
            let b = ok(r, "bootstrap")?;
            let token = field(&b, "/identity/credentials/token", "bootstrap")?;
            let org = field(&b, "/organization/id", "bootstrap")?;
            secrets.set(secrets::INFISICAL_ADMIN_TOKEN, &token);
            secrets.set(secrets::INFISICAL_ORG_ID, &org);
            if let Some(id) = b.pointer("/identity/id").and_then(Value::as_str) {
                secrets.set(secrets::INFISICAL_ADMIN_IDENTITY_ID, id);
            }
            save(secrets)?;
            token
        }
    };
    let org = get(secrets, secrets::INFISICAL_ORG_ID)?;
    let auth = Some(admin.as_str());
    // 2. The project.
    let project = match secrets.get(secrets::INFISICAL_PROJECT_ID) {
        Some(p) => p.to_string(),
        None => {
            let b = ok(
                http.post(
                    &format!("{url}/api/v1/projects"),
                    auth,
                    &json!({"projectName": "sesh", "type": "secret-manager"}),
                )?,
                "create the project",
            )?;
            let id = field(&b, "/project/id", "project")?;
            secrets.set(secrets::INFISICAL_PROJECT_ID, &id);
            save(secrets)?;
            id
        }
    };
    // 3. The gateway's identity.
    let identity = match secrets.get(secrets::INFISICAL_GATEWAY_IDENTITY_ID) {
        Some(i) => i.to_string(),
        None => {
            let b = ok(
                http.post(
                    &format!("{url}/api/v1/identities"),
                    auth,
                    &json!({"name": "sesh-gateway", "organizationId": org, "role": "no-access"}),
                )?,
                "create the gateway identity",
            )?;
            let id = field(&b, "/identity/id", "identity")?;
            secrets.set(secrets::INFISICAL_GATEWAY_IDENTITY_ID, &id);
            save(secrets)?;
            id
        }
    };
    // 4. Its membership of the project: repeatable.
    let r = http.post(
        &format!("{url}/api/v1/projects/{project}/memberships/identities/{identity}"),
        auth,
        &json!({"role": "member"}),
    )?;
    if !already(&r) {
        ok(r, "give the gateway access to the project")?;
    }
    // 5. Universal auth: read first, enabled only if it isn't.
    let client_id = match secrets.get(secrets::INFISICAL_GATEWAY_CLIENT_ID) {
        Some(c) => c.to_string(),
        None => {
            let ua = format!("{url}/api/v1/auth/universal-auth/identities/{identity}");
            let found = http
                .get(&ua, auth)?
                .body
                .pointer("/identityUniversalAuth/clientId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let id = match found {
                Some(id) => id,
                None => field(
                    &ok(http.post(&ua, auth, &json!({}))?, "enable universal auth")?,
                    "/identityUniversalAuth/clientId",
                    "universal auth",
                )?,
            };
            secrets.set(secrets::INFISICAL_GATEWAY_CLIENT_ID, &id);
            save(secrets)?;
            id
        }
    };
    let _ = client_id;
    // 6. The gateway's client secret, last: setup is complete once it's saved.
    let (client_secret, secret_id) = new_client_secret(http, &admin, &identity)?;
    secrets.set(secrets::INFISICAL_GATEWAY_CLIENT_SECRET, &client_secret);
    if let Some(id) = secret_id {
        secrets.set(secrets::INFISICAL_GATEWAY_CLIENT_SECRET_ID, &id);
    }
    save(secrets)?;
    Ok(true)
}

/// A new client secret for the gateway's identity, and its id.
pub fn new_client_secret(
    http: &dyn Http,
    admin: &str,
    identity: &str,
) -> Result<(String, Option<String>)> {
    let b = ok(
        http.post(
            &format!(
                "{}/api/v1/auth/universal-auth/identities/{identity}/client-secrets",
                base_url()
            ),
            Some(admin),
            &json!({"description": "sesh gateway"}),
        )?,
        "create the gateway's client secret",
    )?;
    let secret = field(&b, "/clientSecret", "client secret")?;
    let id = b
        .pointer("/clientSecretData/id")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok((secret, id))
}

/// An admin token for the secret store: fetched with sesh's own admin
/// login when it has one, else the setup's token (specs/014).
pub fn admin_token(http: &dyn Http, secrets: &Secrets) -> Result<String> {
    if let (Some(id), Some(secret)) = (
        secrets.get(secrets::INFISICAL_ADMIN_CLIENT_ID),
        secrets.get(secrets::INFISICAL_ADMIN_CLIENT_SECRET),
    ) {
        let b = ok(
            http.post(
                &format!("{}/api/v1/auth/universal-auth/login", base_url()),
                None,
                &json!({"clientId": id, "clientSecret": secret}),
            )?,
            "sign in as the admin",
        )?;
        return field(&b, "/accessToken", "admin sign-in");
    }
    secrets
        .get(secrets::INFISICAL_ADMIN_TOKEN)
        .map(str::to_string)
        .context("INFISICAL_ADMIN_TOKEN is missing from secrets.env")
}

/// Gives sesh its own admin login while the setup's token still works:
/// universal auth on the admin identity, saved step by step like setup.
/// Returns true if it made one. Runs on every `sesh up`, so an install
/// from before it gets one too.
pub fn ensure_admin_login(
    http: &dyn Http,
    secrets: &mut Secrets,
    save: &mut dyn FnMut(&Secrets) -> Result<()>,
) -> Result<bool> {
    if secrets
        .get(secrets::INFISICAL_ADMIN_CLIENT_SECRET)
        .is_some()
    {
        return Ok(false);
    }
    let (Some(token), Some(org)) = (
        secrets
            .get(secrets::INFISICAL_ADMIN_TOKEN)
            .map(str::to_string),
        secrets.get(secrets::INFISICAL_ORG_ID).map(str::to_string),
    ) else {
        return Ok(false);
    };
    let url = base_url();
    let auth = Some(token.as_str());
    let identity = match secrets.get(secrets::INFISICAL_ADMIN_IDENTITY_ID) {
        Some(i) => i.to_string(),
        None => {
            // An install from before specs/014: the organisation's admin
            // identity that isn't the gateway's.
            let b = ok(
                http.get(
                    &format!("{url}/api/v2/organizations/{org}/identity-memberships"),
                    auth,
                )?,
                "list the organisation's identities",
            )?;
            let id = b["identityMemberships"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|m| {
                    m["role"] == "admin"
                        && m.pointer("/identity/name").and_then(Value::as_str)
                            != Some("sesh-gateway")
                })
                .and_then(|m| m.pointer("/identity/id").and_then(Value::as_str))
                .map(str::to_string)
                .context("the secret store has no admin identity")?;
            secrets.set(secrets::INFISICAL_ADMIN_IDENTITY_ID, &id);
            save(secrets)?;
            id
        }
    };
    if secrets.get(secrets::INFISICAL_ADMIN_CLIENT_ID).is_none() {
        let ua = format!("{url}/api/v1/auth/universal-auth/identities/{identity}");
        let found = http
            .get(&ua, auth)?
            .body
            .pointer("/identityUniversalAuth/clientId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let id = match found {
            Some(id) => id,
            None => field(
                &ok(
                    http.post(&ua, auth, &json!({}))?,
                    "enable the admin's login",
                )?,
                "/identityUniversalAuth/clientId",
                "the admin's login",
            )?,
        };
        secrets.set(secrets::INFISICAL_ADMIN_CLIENT_ID, &id);
        save(secrets)?;
    }
    let (secret, _) = new_client_secret(http, &token, &identity)?;
    secrets.set(secrets::INFISICAL_ADMIN_CLIENT_SECRET, &secret);
    save(secrets)?;
    Ok(true)
}

/// The gateway's identity id: saved since specs/014, or found by name in
/// the organisation (an install from before then).
pub fn gateway_identity(http: &dyn Http, secrets: &Secrets) -> Result<String> {
    if let Some(id) = secrets.get(secrets::INFISICAL_GATEWAY_IDENTITY_ID) {
        return Ok(id.to_string());
    }
    let admin = admin_token(http, secrets)?;
    let admin = admin.as_str();
    let org = secrets
        .get(secrets::INFISICAL_ORG_ID)
        .context("INFISICAL_ORG_ID is missing from secrets.env")?;
    let b = ok(
        http.get(
            &format!(
                "{}/api/v2/organizations/{org}/identity-memberships",
                base_url()
            ),
            Some(admin),
        )?,
        "list the organisation's identities",
    )?;
    b["identityMemberships"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m.pointer("/identity/name").and_then(Value::as_str) == Some("sesh-gateway"))
        .and_then(|m| m.pointer("/identity/id").and_then(Value::as_str))
        .map(str::to_string)
        .context("the secret store has no sesh-gateway identity")
}

/// Whether a universal-auth login with this client secret succeeds.
pub fn login_works(http: &dyn Http, client_id: &str, client_secret: &str) -> Result<bool> {
    let r = http.post(
        &format!("{}/api/v1/auth/universal-auth/login", base_url()),
        None,
        &json!({"clientId": client_id, "clientSecret": client_secret}),
    )?;
    Ok(r.status == 200)
}

/// Revokes every client secret of the identity but `keep` (specs/014
/// FR-012: after the gateway signs in with the new one). Returns how many.
pub fn revoke_others(http: &dyn Http, admin: &str, identity: &str, keep: &str) -> Result<usize> {
    let base = format!(
        "{}/api/v1/auth/universal-auth/identities/{identity}/client-secrets",
        base_url()
    );
    let list = ok(
        http.get(&base, Some(admin))?,
        "list the gateway's client secrets",
    )?;
    let mut n = 0;
    for s in list["clientSecretData"].as_array().into_iter().flatten() {
        let Some(id) = s["id"].as_str() else { continue };
        if id == keep || s["isClientSecretRevoked"] == true {
            continue;
        }
        ok(
            http.post(&format!("{base}/{id}/revoke"), Some(admin), &json!({}))?,
            "revoke the gateway's old client secret",
        )?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn fake() -> FakeHttp {
        FakeHttp::new(|_, url, _| reply(url).unwrap_or((404, json!({}))))
    }

    /// Infisical's answers to the bootstrap calls, for other modules' fakes.
    pub fn reply(url: &str) -> Option<(u16, Value)> {
        {
            let path = url.split_once("8222").map(|(_, p)| p)?;
            let body = match path {
                "/api/v1/admin/bootstrap" => {
                    json!({"identity": {"id": "admin1", "credentials": {"token": "admin-tok"}}, "organization": {"id": "org1"}})
                }
                "/api/v1/projects" => json!({"project": {"id": "proj1"}}),
                "/api/v1/identities" => json!({"identity": {"id": "ident1"}}),
                "/api/v1/auth/universal-auth/identities/ident1" => {
                    json!({"identityUniversalAuth": {"clientId": "cid"}})
                }
                "/api/v1/auth/universal-auth/identities/ident1/client-secrets" => {
                    json!({"clientSecret": "csec", "clientSecretData": {"id": "cs1"}})
                }
                "/api/v1/auth/universal-auth/identities/admin1" => {
                    json!({"identityUniversalAuth": {"clientId": "acid"}})
                }
                "/api/v1/auth/universal-auth/identities/admin1/client-secrets" => {
                    json!({"clientSecret": "asec", "clientSecretData": {"id": "as1"}})
                }
                "/api/v1/auth/universal-auth/login" => json!({"accessToken": "fresh-admin"}),
                "/api/v2/organizations/org1/identity-memberships" => {
                    json!({"identityMemberships": [
                        {"role": "member", "identity": {"id": "ident1", "name": "sesh-gateway"}},
                        {"role": "admin", "identity": {"id": "admin1", "name": "Instance Admin"}}
                    ]})
                }
                "/api/v1/projects/proj1/memberships/identities/ident1" => {
                    json!({"identityMembership": {}})
                }
                _ => return None,
            };
            Some((200, body))
        }
    }

    fn run(http: &FakeHttp, s: &mut Secrets, saves: &mut Vec<Secrets>) -> Result<bool> {
        ensure(http, s, "Restore it from a backup", &mut |x| {
            saves.push(x.clone());
            Ok(())
        })
    }

    #[test]
    fn bootstraps_once_and_records_only_what_the_gateway_needs() {
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        let http = fake();
        let mut saves = vec![];
        assert!(run(&http, &mut s, &mut saves).unwrap());
        assert_eq!(s.get(secrets::INFISICAL_PROJECT_ID), Some("proj1"));
        assert_eq!(
            s.get(secrets::INFISICAL_GATEWAY_IDENTITY_ID),
            Some("ident1")
        );
        assert_eq!(s.get(secrets::INFISICAL_GATEWAY_CLIENT_ID), Some("cid"));
        assert_eq!(
            s.get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET),
            Some("csec")
        );
        assert_eq!(
            s.get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET_ID),
            Some("cs1")
        );
        assert_eq!(s.get(secrets::INFISICAL_ADMIN_TOKEN), Some("admin-tok"));
        // FR-001: the admin token was saved before anything else was asked.
        assert_eq!(
            saves[0].get(secrets::INFISICAL_ADMIN_TOKEN),
            Some("admin-tok")
        );
        assert!(saves[0].get(secrets::INFISICAL_PROJECT_ID).is_none());
        let calls = http.calls.borrow().len();
        assert!(!run(&http, &mut s, &mut saves).unwrap(), "already done");
        assert_eq!(
            http.calls.borrow().len(),
            calls,
            "FR-003: no calls the second time"
        );
    }

    #[test]
    fn a_failure_at_any_step_resumes_without_creating_twice() {
        // specs/014 FR-001, FR-002, SC-001: fail at each creating call in
        // turn, keep only what was saved, and run again.
        let steps = [
            "/api/v1/admin/bootstrap",
            "/api/v1/projects",
            "/api/v1/identities",
            "/memberships/identities/ident1",
            "/universal-auth/identities/ident1",
            "/client-secrets",
        ];
        for (i, failing) in steps.iter().enumerate() {
            let mut s = Secrets::default();
            s.fill_missing().unwrap();
            let fail = std::cell::Cell::new(true);
            let failing = failing.to_string();
            let http = FakeHttp::new(move |m, url, _| {
                // Universal auth isn't enabled until its POST succeeds.
                if m == "GET" && url.ends_with("/universal-auth/identities/ident1") {
                    return (404, json!({}));
                }
                if fail.get() && m == "POST" && url.ends_with(failing.as_str()) {
                    fail.set(false);
                    return (503, json!({"message": "unavailable"}));
                }
                reply(url).unwrap_or((404, json!({})))
            });
            let mut saves = vec![];
            assert!(run(&http, &mut s, &mut saves).is_err(), "step {i} fails");
            // Only what was saved survives the failure.
            let mut s = saves.last().cloned().unwrap_or_else(|| {
                let mut x = Secrets::default();
                x.fill_missing().unwrap();
                x
            });
            assert!(run(&http, &mut s, &mut vec![]).unwrap(), "step {i} resumes");
            let calls = http.calls.borrow();
            let creates = |p: &str| {
                calls
                    .iter()
                    .filter(|c| c.starts_with("POST") && c.ends_with(p))
                    .count()
            };
            assert!(creates("/api/v1/admin/bootstrap") <= 2 && creates("/api/v1/projects") <= 2);
            // Each successful create happened once.
            for (p, want) in [
                ("/api/v1/admin/bootstrap", 0),
                ("/api/v1/projects", 1),
                ("/api/v1/identities", 2),
            ] {
                let n = creates(p);
                assert_eq!(
                    n,
                    if i == want { 2 } else { 1 },
                    "step {i}: {p} made {n} times"
                );
            }
            assert_eq!(
                s.get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET),
                Some("csec")
            );
        }
    }

    #[test]
    fn universal_auth_already_enabled_is_read_not_enabled_again() {
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        for (k, v) in [
            (secrets::INFISICAL_ADMIN_TOKEN, "admin-tok"),
            (secrets::INFISICAL_ORG_ID, "org1"),
            (secrets::INFISICAL_PROJECT_ID, "proj1"),
            (secrets::INFISICAL_GATEWAY_IDENTITY_ID, "ident1"),
        ] {
            s.set(k, v);
        }
        let http = FakeHttp::new(|m, url, _| {
            if url.ends_with("/memberships/identities/ident1") {
                return (
                    400,
                    json!({"message": "Identity is already a member of the project"}),
                );
            }
            assert!(
                !(m == "POST" && url.ends_with("/universal-auth/identities/ident1")),
                "enabled twice"
            );
            reply(url).unwrap_or((404, json!({})))
        });
        assert!(run(&http, &mut s, &mut vec![]).unwrap());
        assert_eq!(s.get(secrets::INFISICAL_GATEWAY_CLIENT_ID), Some("cid"));
    }

    #[test]
    fn sesh_gets_its_own_admin_login_and_uses_it_for_tokens() {
        // specs/014: admin access that a new INFISICAL_AUTH_SECRET leaves
        // working. A new install saves the admin identity from the
        // bootstrap; an older one finds it among the org's identities.
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        let http = fake();
        run(&http, &mut s, &mut vec![]).unwrap();
        assert_eq!(s.get(secrets::INFISICAL_ADMIN_IDENTITY_ID), Some("admin1"));
        assert!(ensure_admin_login(&http, &mut s, &mut |_| Ok(())).unwrap());
        assert_eq!(s.get(secrets::INFISICAL_ADMIN_CLIENT_ID), Some("acid"));
        assert_eq!(s.get(secrets::INFISICAL_ADMIN_CLIENT_SECRET), Some("asec"));
        assert_eq!(admin_token(&http, &s).unwrap(), "fresh-admin");
        assert!(
            !ensure_admin_login(&http, &mut s, &mut |_| Ok(())).unwrap(),
            "made once"
        );
        let mut old = Secrets::default();
        for (k, v) in [
            (secrets::INFISICAL_ADMIN_TOKEN, "admin-tok"),
            (secrets::INFISICAL_ORG_ID, "org1"),
        ] {
            old.set(k, v);
        }
        assert!(ensure_admin_login(&http, &mut old, &mut |_| Ok(())).unwrap());
        assert_eq!(
            old.get(secrets::INFISICAL_ADMIN_IDENTITY_ID),
            Some("admin1")
        );
        // Without the setup's token there's nothing to make it with.
        let mut none = Secrets::default();
        assert!(!ensure_admin_login(&http, &mut none, &mut |_| Ok(())).unwrap());
    }

    #[test]
    fn a_lost_admin_token_stops_with_the_recovery_paths() {
        // specs/014 FR-004.
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.set(secrets::INFISICAL_ORG_ID, "org1");
        let http = fake();
        let e = run(&http, &mut s, &mut vec![]).unwrap_err();
        let msg = e.downcast_ref::<secrets::Refusal>().unwrap().to_string();
        assert!(msg.contains("INFISICAL_ADMIN_TOKEN is missing"), "{msg}");
        assert!(msg.contains("sesh secret reset-store --yes"), "{msg}");
        assert!(http.calls.borrow().is_empty(), "nothing asked of Infisical");
        // Infisical says it was bootstrapped before.
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        let http =
            FakeHttp::new(|_, _, _| (400, json!({"message": "Instance has already been set up"})));
        let msg = run(&http, &mut s, &mut vec![]).unwrap_err().to_string();
        assert!(msg.contains("bootstrapped earlier"), "{msg}");
    }

    #[test]
    fn a_refusal_names_the_step() {
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        let http = FakeHttp::new(|_, _, _| (403, json!({"message": "nope"})));
        let e = run(&http, &mut s, &mut vec![]).unwrap_err().to_string();
        assert!(e.contains("bootstrap") && e.contains("403"), "{e}");
    }
}
