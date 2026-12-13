//! The seam to an OAuth 2.0 authorization server (ADR 0045 d5, d6;
//! constitution VIII): the only module that holds an authority's
//! addresses or speaks its protocol. `core/grants.rs` is its one user.
//!
//! - [`GOOGLE`] is Google's, for a person's own account: the consent
//!   page, the token endpoint and the revocation endpoint. A request for
//!   consent asks for offline access and for the consent screen, without
//!   which Google returns no refresh token to a web client.
//! - The consent is an authorization code with PKCE (S256); the client
//!   is the person's own, sent as form fields.
//! - Every consent also asks for [`IDENTITY`] (`openid email`), with the
//!   person's address as a hint: the code's exchange returns an ID token
//!   naming the account that consented, read straight from the token
//!   endpoint over TLS (OpenID Connect Core 3.1.3.7), for this client
//!   only, and only a verified address is taken (threat model F31).
//! - Nothing of a reply but what is named here is read, and every reply
//!   is read under a limit. A failure says which of three things it was,
//!   never a value or the authority's words.

use super::secrets::SecretValue;
use crate::core::declare::Authority;
use crate::core::outside::read_json;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;

/// Google's authorization server.
pub const GOOGLE: Authority = Authority {
    component: "google-oauth",
    authorize: "https://accounts.google.com/o/oauth2/v2/auth",
    token: "https://oauth2.googleapis.com/token",
    revoke: "https://oauth2.googleapis.com/revoke",
    params: &[("access_type", "offline"), ("prompt", "consent")],
};

/// What every consent asks for besides a feature's scopes: which
/// account consented.
pub const IDENTITY: &[&str] = &["openid", "email"];

/// The most of a reply read.
const REPLY_MAX: usize = 64 * 1024;

/// A person's client at an authority.
#[derive(Clone)]
pub struct Client {
    pub id: String,
    pub secret: SecretValue,
}

/// What a token request returned.
pub struct Tokens {
    pub access: SecretValue,
    /// How long the access token lasts, in seconds.
    pub lasts: i64,
    /// A refresh token, if one was issued (the first, or a rotated one).
    pub refresh: Option<SecretValue>,
    /// The scopes granted, if the authority said.
    pub scopes: Option<Vec<String>>,
    /// The verified address of the account that consented, from the ID
    /// token a code's exchange returned for this client.
    pub email: Option<String>,
}

/// Why a request to an authority came to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// It could not be reached, or its reply could not be read.
    Down,
    /// It says the grant (or the code) is no longer good.
    Gone,
    /// It refused the request for another reason (the client, usually).
    Refused,
}

/// An authority's three addresses: its own, or all under the operator's
/// base for its component.
fn at(a: &Authority, addresses: &BTreeMap<String, String>) -> (String, String, String) {
    match addresses.get(a.component) {
        Some(base) => {
            let b = base.trim_end_matches('/');
            (
                format!("{b}/authorize"),
                format!("{b}/token"),
                format!("{b}/revoke"),
            )
        }
        None => (a.authorize.into(), a.token.into(), a.revoke.into()),
    }
}

/// The code challenge of `verifier` (S256).
pub fn challenge(verifier: &str) -> String {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Where the person's browser goes to consent.
#[allow(clippy::too_many_arguments)]
pub fn consent_address(
    a: &Authority,
    addresses: &BTreeMap<String, String>,
    client_id: &str,
    redirect: &str,
    scopes: &[&str],
    state: &str,
    verifier: &str,
    hint: Option<&str>,
) -> Option<String> {
    let mut u = url::Url::parse(&at(a, addresses).0).ok()?;
    let all: Vec<&str> = scopes.iter().chain(IDENTITY).copied().collect();
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", &all.join(" "))
            .append_pair("state", state)
            .append_pair("code_challenge", &challenge(verifier))
            .append_pair("code_challenge_method", "S256");
        for (k, v) in a.params {
            q.append_pair(k, v);
        }
        if let Some(h) = hint {
            q.append_pair("login_hint", h);
        }
    }
    Some(u.into())
}

/// The verified address in an ID token issued to `client_id`: its claims
/// read as the token endpoint sent them, with no other check (the reply
/// came straight from the authority over TLS).
fn verified_email(id_token: &str, client_id: &str) -> Option<String> {
    use base64::Engine;
    let mut parts = id_token.split('.');
    let (_, claims, _) = (parts.next()?, parts.next()?, parts.next()?);
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(claims.trim_end_matches('='))
        .ok()?;
    let c: Value = serde_json::from_slice(&raw).ok()?;
    let ours = match &c["aud"] {
        Value::String(a) => a == client_id,
        Value::Array(xs) => xs.iter().any(|x| x == client_id),
        _ => false,
    };
    let verified = c["email_verified"] == Value::Bool(true) || c["email_verified"] == "true";
    (ours && verified)
        .then(|| c["email"].as_str().and_then(sesh_core::normalize_email))
        .flatten()
}

async fn post(address: &str, form: &[(&str, &str)]) -> Result<(u16, Value), Failed> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .user_agent("sesh")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| Failed::Down)?;
    let resp = client
        .post(address)
        .form(form)
        .send()
        .await
        .map_err(|_| Failed::Down)?;
    let status = resp.status().as_u16();
    // A revocation answers with an empty body.
    let body = read_json(resp, REPLY_MAX).await.unwrap_or(Value::Null);
    Ok((status, body))
}

async fn tokens(address: &str, form: &[(&str, &str)], client_id: &str) -> Result<Tokens, Failed> {
    let (status, body) = post(address, form).await?;
    if !(200..300).contains(&status) {
        return Err(match body["error"].as_str() {
            Some("invalid_grant") => Failed::Gone,
            _ if status >= 500 => Failed::Down,
            _ => Failed::Refused,
        });
    }
    let text = |k: &str| body[k].as_str().filter(|s| !s.is_empty());
    let access = text("access_token").ok_or(Failed::Down)?;
    Ok(Tokens {
        access: SecretValue::new(access.to_string()),
        lasts: body["expires_in"].as_i64().unwrap_or(0).clamp(0, 86_400),
        refresh: text("refresh_token").map(|t| SecretValue::new(t.to_string())),
        scopes: text("scope").map(|s| s.split_whitespace().map(String::from).collect()),
        email: text("id_token").and_then(|t| verified_email(t, client_id)),
    })
}

/// Exchanges the code a consent returned.
pub async fn exchange(
    a: &Authority,
    addresses: &BTreeMap<String, String>,
    client: &Client,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Result<Tokens, Failed> {
    tokens(
        &at(a, addresses).1,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect),
            ("client_id", &client.id),
            ("client_secret", client.secret.expose()),
        ],
        &client.id,
    )
    .await
}

/// A new access token for a refresh token.
pub async fn refresh(
    a: &Authority,
    addresses: &BTreeMap<String, String>,
    client: &Client,
    token: &SecretValue,
) -> Result<Tokens, Failed> {
    tokens(
        &at(a, addresses).1,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", token.expose()),
            ("client_id", &client.id),
            ("client_secret", client.secret.expose()),
        ],
        &client.id,
    )
    .await
}

/// Revokes a refresh token at the authority.
pub async fn revoke(
    a: &Authority,
    addresses: &BTreeMap<String, String>,
    token: &SecretValue,
) -> Result<(), Failed> {
    let (status, _) = post(&at(a, addresses).2, &[("token", token.expose())]).await?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(Failed::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_consent_address_carries_the_challenge_and_never_the_verifier() {
        // specs/039 FR-003 (PKCE, offline access, the consent screen)
        let none = BTreeMap::new();
        let u = consent_address(
            &GOOGLE,
            &none,
            "cid",
            "https://sesh.example/grant/back",
            &["a", "b"],
            "st",
            "verifier-1",
            Some("ana@example.org"),
        )
        .unwrap();
        let u = url::Url::parse(&u).unwrap();
        let q: BTreeMap<_, _> = u.query_pairs().into_owned().collect();
        // Which account consented is always asked (threat model F31).
        assert_eq!(q["scope"], "a b openid email");
        assert_eq!(q["login_hint"], "ana@example.org");
        assert_eq!(q["code_challenge"], challenge("verifier-1"));
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["access_type"], "offline");
        assert_eq!(q["prompt"], "consent");
        assert_eq!(q["response_type"], "code");
        assert!(!u.as_str().contains("verifier-1"));
        // RFC 7636's own example.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        // The operator's base moves all three.
        let moved = BTreeMap::from([(GOOGLE.component.to_string(), "http://stub:8000/o".into())]);
        assert_eq!(
            at(&GOOGLE, &moved),
            (
                "http://stub:8000/o/authorize".into(),
                "http://stub:8000/o/token".into(),
                "http://stub:8000/o/revoke".into()
            )
        );
    }

    #[test]
    fn only_a_verified_address_in_a_token_for_this_client_is_taken() {
        use base64::Engine;
        let token = |claims: serde_json::Value| {
            let b = |v: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);
            format!("{}.{}.sig", b(b"{}"), b(claims.to_string().as_bytes()))
        };
        let good = token(serde_json::json!({"aud": "cid", "email": "Ana@Example.org",
            "email_verified": true}));
        assert_eq!(verified_email(&good, "cid"), Some("ana@example.org".into()));
        for bad in [
            token(
                serde_json::json!({"aud": "other", "email": "ana@example.org", "email_verified": true}),
            ),
            token(
                serde_json::json!({"aud": "cid", "email": "ana@example.org", "email_verified": false}),
            ),
            token(serde_json::json!({"aud": "cid", "email": "ana@example.org"})),
            token(serde_json::json!({"aud": "cid", "email_verified": true})),
            "not-a-token".to_string(),
        ] {
            assert_eq!(verified_email(&bad, "cid"), None, "{bad}");
        }
    }
}
