//! Seam: the core's only way to the secret store (Infisical; specs/004
//! research.md R5; ADR 0043 d9; constitution III). Values pass through
//! here to a feature's own outside service and nowhere else: never
//! logged, returned or audited. A value is a [`SecretValue`], which has
//! no `Display` and whose debug form shows nothing of it.

use crate::core::outside::read_json;
use futures_util::future::BoxFuture;
use serde_json::json;
use std::time::{Duration, Instant};

/// The most of a store's reply read (specs/020 R1).
const REPLY_MAX: usize = 2 << 20;

/// A secret's value. Only [`SecretValue::expose`] reads it, to send it
/// on to the one service it is for.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn new(v: String) -> SecretValue {
        SecretValue(v)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretValue(…)")
    }
}

/// The store could not be reached, or refused the gateway. Its words are
/// fixed: no key, no value, no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreDown;

/// The secret store, as the core uses it.
pub trait SecretStore: Send + Sync {
    /// A value; `None` when it isn't set (or no store is configured).
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>>;
    /// Creates or replaces a value.
    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a SecretValue,
    ) -> BoxFuture<'a, Result<(), StoreDown>>;
    /// Deletes a value; one that isn't set is not an error.
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreDown>>;
    /// Whether the gateway can sign in (`sesh doctor`'s check): a reason
    /// when it can't, never a value.
    fn check(&self) -> BoxFuture<'_, Result<(), String>>;
}

/// No store configured: every credential reads as missing, and nothing
/// can be stored.
pub struct NoStore;

impl SecretStore for NoStore {
    fn get<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>> {
        Box::pin(async { Ok(None) })
    }
    fn put<'a>(&'a self, _: &'a str, _: &'a SecretValue) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async { Err(StoreDown) })
    }
    fn delete<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async { Ok(()) })
    }
    fn check(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async { Err("no secret store is configured".into()) })
    }
}

/// A test stack with no store configured (the eval's own project, which
/// runs no Infisical): values are kept in this process's memory and are
/// gone when it ends. Only the fakes' values are ever put here; a
/// household's gateway is never given one (`main.rs`).
#[derive(Default)]
pub struct InMemory(std::sync::Mutex<std::collections::HashMap<String, SecretValue>>);

impl SecretStore for InMemory {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>> {
        Box::pin(async move { Ok(self.0.lock().map_err(|_| StoreDown)?.get(key).cloned()) })
    }
    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a SecretValue,
    ) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            self.0
                .lock()
                .map_err(|_| StoreDown)?
                .insert(key.to_string(), value.clone());
            Ok(())
        })
    }
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            self.0.lock().map_err(|_| StoreDown)?.remove(key);
            Ok(())
        })
    }
    fn check(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// Infisical, through the gateway's own machine identity (universal
/// auth), its v4 secrets API.
pub struct Infisical {
    url: String,
    client_id: String,
    client_secret: SecretValue,
    project_id: String,
    environment: String,
    http: reqwest::Client,
    token: tokio::sync::Mutex<Option<(SecretValue, Instant)>>,
}

impl Infisical {
    pub fn new(url: &str, client_id: &str, client_secret: SecretValue, project_id: &str) -> Self {
        Infisical {
            url: url.trim_end_matches('/').to_string(),
            client_id: client_id.into(),
            client_secret,
            project_id: project_id.into(),
            environment: "prod".into(),
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            token: tokio::sync::Mutex::new(None),
        }
    }

    /// One more try after a transport error: a pooled connection to a
    /// store that was just recreated (a rotation) fails once.
    async fn send(&self, rb: reqwest::RequestBuilder) -> Result<reqwest::Response, StoreDown> {
        let again = rb.try_clone();
        match rb.send().await {
            Ok(r) => Ok(r),
            Err(e) if !e.is_timeout() => match again {
                Some(rb) => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    rb.send().await.map_err(|_| StoreDown)
                }
                None => Err(StoreDown),
            },
            Err(_) => Err(StoreDown),
        }
    }

    /// A universal-auth access token, cached until shortly before expiry.
    async fn access_token(&self, fresh: bool) -> Result<SecretValue, StoreDown> {
        let mut t = self.token.lock().await;
        if !fresh
            && let Some((tok, until)) = t.as_ref()
            && Instant::now() < *until
        {
            return Ok(tok.clone());
        }
        let r = self
            .send(
                self.http
                    .post(format!("{}/api/v1/auth/universal-auth/login", self.url))
                    .json(&json!({"clientId": self.client_id,
                        "clientSecret": self.client_secret.expose()})),
            )
            .await?;
        if !r.status().is_success() {
            return Err(StoreDown);
        }
        let body = read_json(r, REPLY_MAX).await.map_err(|_| StoreDown)?;
        let tok = body["accessToken"].as_str().ok_or(StoreDown)?.to_string();
        let secs = body["expiresIn"]
            .as_u64()
            .unwrap_or(600)
            .saturating_sub(60)
            .max(30);
        let tok = SecretValue(tok);
        *t = Some((tok.clone(), Instant::now() + Duration::from_secs(secs)));
        Ok(tok)
    }

    fn at(&self, key: &str) -> String {
        format!("{}/api/v4/secrets/{key}", self.url)
    }
}

impl SecretStore for Infisical {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>> {
        Box::pin(async move {
            for fresh in [false, true] {
                let tok = self.access_token(fresh).await?;
                let r = self
                    .send(
                        self.http
                            .get(self.at(key))
                            .bearer_auth(tok.expose())
                            .query(&[
                                ("projectId", self.project_id.as_str()),
                                ("environment", self.environment.as_str()),
                                ("secretPath", "/"),
                                ("viewSecretValue", "true"),
                                ("expandSecretReferences", "false"),
                            ]),
                    )
                    .await?;
                match r.status().as_u16() {
                    200 => {
                        let body = read_json(r, REPLY_MAX).await.map_err(|_| StoreDown)?;
                        return Ok(body["secret"]["secretValue"]
                            .as_str()
                            .map(|v| SecretValue(v.to_string())));
                    }
                    404 => return Ok(None),
                    401 if !fresh => continue,
                    _ => return Err(StoreDown),
                }
            }
            Err(StoreDown)
        })
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a SecretValue,
    ) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            let tok = self.access_token(false).await?;
            let body = json!({"projectId": self.project_id, "environment": self.environment,
                "secretPath": "/", "secretValue": value.expose(), "type": "shared"});
            let r = self
                .send(
                    self.http
                        .patch(self.at(key))
                        .bearer_auth(tok.expose())
                        .json(&body),
                )
                .await?;
            if r.status().is_success() {
                return Ok(());
            }
            let r = self
                .send(
                    self.http
                        .post(self.at(key))
                        .bearer_auth(tok.expose())
                        .json(&body),
                )
                .await?;
            if r.status().is_success() {
                Ok(())
            } else {
                Err(StoreDown)
            }
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            let tok = self.access_token(false).await?;
            let r = self
                .send(
                    self.http
                        .delete(self.at(key))
                        .bearer_auth(tok.expose())
                        .json(
                            &json!({"projectId": self.project_id, "environment": self.environment,
                        "secretPath": "/", "type": "shared"}),
                        ),
                )
                .await?;
            if r.status().is_success() || r.status().as_u16() == 404 {
                Ok(())
            } else {
                Err(StoreDown)
            }
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            self.access_token(true)
                .await
                .map_err(|_| "the secret store refused the gateway's login".to_string())?;
            self.get("SESH_STORE_CHECK")
                .await
                .map(|_| ())
                .map_err(|_| "credential store unavailable".to_string())
        })
    }
}

/// The install's credentials `sesh up` gives in the gateway's
/// environment, in front of the store (specs/037; constitution III): a
/// service's admin password that `sesh init` generated and the service
/// itself is set up with, which the feature that reaches the service
/// declares as `Whose::Install`. `SESH_CREDENTIAL_NEWS__ADMIN_PASSWORD`
/// is read as the store's `NEWS__ADMIN_PASSWORD`. Only an install's key
/// (`FEATURE__NAME`, nothing after) is taken; a person's is never given
/// here. Only the core reads them, through `cx.secrets`, as from the
/// store.
pub struct Given {
    given: std::collections::HashMap<String, SecretValue>,
    store: std::sync::Arc<dyn SecretStore>,
}

/// The environment's prefix for a given credential.
pub const GIVEN_PREFIX: &str = "SESH_CREDENTIAL_";

/// Whether `key` is an install's credential's: `FEATURE__NAME`.
fn install_key(key: &str) -> bool {
    key.matches("__").count() == 1
        && key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && key.starts_with(|c: char| c.is_ascii_uppercase())
        && !key.ends_with('_')
}

impl Given {
    /// `store`, with each of `vars` named `SESH_CREDENTIAL_<KEY>` (an
    /// install's key, and a value that isn't empty) in front of it.
    pub fn new(
        store: std::sync::Arc<dyn SecretStore>,
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Given {
        let given = vars
            .into_iter()
            .filter_map(|(k, v)| {
                let key = k.strip_prefix(GIVEN_PREFIX)?;
                (install_key(key) && !v.is_empty()).then(|| (key.to_string(), SecretValue::new(v)))
            })
            .collect();
        Given { given, store }
    }

    /// `store`, with the gateway's environment's given credentials.
    pub fn from_env(store: std::sync::Arc<dyn SecretStore>) -> Given {
        Given::new(store, std::env::vars())
    }
}

impl SecretStore for Given {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>> {
        match self.given.get(key) {
            Some(v) => {
                let v = v.clone();
                Box::pin(async move { Ok(Some(v)) })
            }
            None => self.store.get(key),
        }
    }
    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a SecretValue,
    ) -> BoxFuture<'a, Result<(), StoreDown>> {
        self.store.put(key, value)
    }
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreDown>> {
        self.store.delete(key)
    }
    fn check(&self) -> BoxFuture<'_, Result<(), String>> {
        self.store.check()
    }
}

#[cfg(test)]
mod given_tests {
    use super::*;

    #[tokio::test]
    async fn an_installs_credential_given_by_sesh_up_is_read_before_the_store() {
        // L-SEC-031 (the install's half: `sesh up` gives a service's admin
        // password by its credential's key; a person's key is never taken)
        let g = Given::new(
            std::sync::Arc::new(NoStore),
            [
                ("SESH_CREDENTIAL_NEWS__ADMIN_PASSWORD", "pw-1"),
                ("SESH_CREDENTIAL_NEWS__TOKEN__PABC", "a person's"),
                ("SESH_CREDENTIAL_DOCS__EMPTY", ""),
                ("SESH_CREDENTIAL_news__lower", "x"),
                ("NEWS__OTHER", "not given"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string())),
        );
        let get = |k: &'static str| {
            let g = &g;
            async move { g.get(k).await.unwrap().map(|v| v.expose().to_string()) }
        };
        assert_eq!(get("NEWS__ADMIN_PASSWORD").await.as_deref(), Some("pw-1"));
        for none in [
            "NEWS__TOKEN__PABC",
            "DOCS__EMPTY",
            "news__lower",
            "NEWS__OTHER",
        ] {
            assert_eq!(get(none).await, None, "{none}");
        }
        assert!(format!("{:?}", g.get("NEWS__ADMIN_PASSWORD").await).contains("(…)"));
    }
}

#[cfg(test)]
mod tests {
    //! L-SEC-002: the seam reads, creates and replaces; a refused login
    //! or an unreachable store is an error; no store reads as nothing.
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// A one-endpoint fake of Infisical's login and v4 secrets API.
    async fn fake_infisical() -> String {
        use axum::{
            Json, Router,
            extract::Path,
            http::StatusCode,
            routing::{get, post},
        };
        let store = std::sync::Arc::new(Mutex::new(BTreeMap::<String, String>::new()));
        let (s1, s2, s3, s4) = (store.clone(), store.clone(), store.clone(), store.clone());
        let app = Router::new()
            .route(
                "/api/v1/auth/universal-auth/login",
                post(|Json(b): Json<Value>| async move {
                    if b["clientSecret"] == "good" {
                        (
                            StatusCode::OK,
                            Json(json!({"accessToken": "at", "expiresIn": 600})),
                        )
                    } else {
                        (StatusCode::UNAUTHORIZED, Json(json!({})))
                    }
                }),
            )
            .route(
                "/api/v4/secrets/{key}",
                get(move |Path(k): Path<String>| async move {
                    match s1.lock().unwrap().get(&k) {
                        Some(v) => (StatusCode::OK, Json(json!({"secret": {"secretValue": v}}))),
                        None => (StatusCode::NOT_FOUND, Json(json!({}))),
                    }
                })
                .patch(
                    move |Path(k): Path<String>, Json(b): Json<Value>| async move {
                        let mut m = s2.lock().unwrap();
                        match m.get_mut(&k) {
                            Some(v) => {
                                *v = b["secretValue"].as_str().unwrap().into();
                                StatusCode::OK
                            }
                            None => StatusCode::NOT_FOUND,
                        }
                    },
                )
                .post(
                    move |Path(k): Path<String>, Json(b): Json<Value>| async move {
                        s3.lock()
                            .unwrap()
                            .insert(k, b["secretValue"].as_str().unwrap().into());
                        StatusCode::OK
                    },
                )
                .delete(move |Path(k): Path<String>| async move {
                    s4.lock().unwrap().remove(&k);
                    StatusCode::OK
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    fn v(s: &str) -> SecretValue {
        SecretValue::new(s.into())
    }

    #[tokio::test]
    async fn infisical_creates_replaces_reads_and_deletes() {
        let url = fake_infisical().await;
        let s = Infisical::new(&url, "id", v("good"), "p1");
        assert_eq!(s.get("PROBE__TOKEN").await.unwrap(), None);
        s.put("PROBE__TOKEN", &v("first")).await.unwrap();
        s.put("PROBE__TOKEN", &v("second")).await.unwrap();
        assert_eq!(s.get("PROBE__TOKEN").await.unwrap(), Some(v("second")));
        s.check().await.unwrap();
        s.delete("PROBE__TOKEN").await.unwrap();
        assert_eq!(s.get("PROBE__TOKEN").await.unwrap(), None);
        // A refused login and an unreachable store are errors.
        let bad = Infisical::new(&url, "id", v("bad"), "p1");
        assert_eq!(bad.get("PROBE__TOKEN").await, Err(StoreDown));
        assert!(bad.check().await.is_err());
        let down = Infisical::new("http://127.0.0.1:9", "id", v("good"), "p1");
        assert_eq!(down.get("X").await, Err(StoreDown));
        // No store: nothing is set, nothing can be stored.
        assert_eq!(NoStore.get("X").await, Ok(None));
        assert_eq!(NoStore.put("X", &v("y")).await, Err(StoreDown));
        // A test stack's own memory: set, read, replaced, deleted.
        let m = InMemory::default();
        assert_eq!(m.get("X").await, Ok(None));
        m.put("X", &v("y")).await.unwrap();
        m.put("X", &v("z")).await.unwrap();
        assert_eq!(m.get("X").await, Ok(Some(v("z"))));
        m.delete("X").await.unwrap();
        assert_eq!(m.get("X").await, Ok(None));
        // A value's debug form shows nothing of it.
        assert_eq!(format!("{:?}", v("hunter2")), "SecretValue(…)");
    }
}
