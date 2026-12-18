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
//! - Nothing of a reply but what is named here is read, and every reply
//!   is read under a limit. A failure says which of a few things it was,
//!   never a value or the authority's words.
//! - [`GOOGLE_SETUP`] is how a person makes their client in Google's
//!   Cloud console, as the connect card says it (specs/096, ADR 0092):
//!   the words, and the three pages the card opens on the person's
//!   press. This is the only module holding the console's addresses,
//!   and the gateway requests none of them.

use super::secrets::SecretValue;
use crate::core::declare::{Authority, Fault, Redirects, Setup, Words};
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
    setup: Some(&GOOGLE_SETUP),
};

/// Making a client at Google, from its documentation as read on
/// 2026-12-18 (specs/096 research.md): the quick setup for one's own
/// account ("Personal mode onboarding"), which makes a web client and
/// turns the Workspace services on in one step. The words name Google's
/// buttons and boxes as its pages do; when Google renames one, this is
/// the one place to change.
pub const GOOGLE_SETUP: Setup = Setup {
    name: Words::new("Google"),
    make: "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=web&isAgent=true",
    steps: &[
        "Press Open Google's setup page, and sign in there with the Google account sesh is to use. The client works for that account only.",
        "Under Select Project, pick a project or create a new one.",
        "Give the client any name, such as sesh. Under Authorized redirect URIs press + Add URI and paste the address below.",
        "Leave Use this client for an AI-powered agent selected. Google asks you to agree to its API Services User Data Policy; then press Continue.",
        "Copy the Client ID and the Client Secret into the boxes here and press Save. Google shows the secret only this once.",
    ],
    redirect_box: Words::new("Authorized redirect URI"),
    by_hand: &[
        "It is a Web application client, with the address above among its Authorized redirect URIs.",
        "Use this client for an AI-powered agent is selected on it.",
        "Its project has this feature's services turned on: the Turn on services button below opens Google's page for that.",
        "If the project's audience is External, your Google account is among its test users. While it is in testing, Google ends the connection every 7 days and you connect again.",
    ],
    clients: "https://console.cloud.google.com/auth/clients",
    turn_on: "https://console.cloud.google.com/flows/enableapi?apiid=",
    faults: &[
        Fault {
            name: "redirect_uri_mismatch",
            fix: "The client doesn't list this install's address. Press Open your clients below, pick the client and add the address below to its Authorized redirect URIs, exactly as it is. Google can take from 5 minutes to a few hours to apply it.",
        },
        Fault {
            name: "invalid_client",
            fix: "Google doesn't know the client id sesh holds. Press Forget the client, then type the id and the secret again.",
        },
        Fault {
            name: "deleted_client",
            fix: "The client was deleted at Google. It can be restored there within 30 days; otherwise press Forget the client and make a new one.",
        },
        Fault {
            name: "Access blocked",
            fix: "Sign in with the Google account the client was made with: a client from Google's setup page works for that account only. For a client made another way, your account must be among its project's test users.",
        },
        Fault {
            name: "admin_policy_enforced",
            fix: "The administrator of your Google account doesn't let this client have what sesh asks for. Only they can change that.",
        },
    ],
    refused: &[
        "This feature's services aren't turned on in the client's project. Press Turn on services below, pick the client's project there and enable them.",
        "The client isn't marked for an agent. Press Open your clients below, pick the client and select Use this client for an AI-powered agent.",
        "After either, ask your agent again. If Google still refuses, press Disconnect and connect again, allowing everything it lists.",
    ],
    denials: &[
        (
            "access_denied",
            "Nothing was connected: you didn't allow it at Google. Press Connect on the card again when you want to, and allow everything it lists.",
        ),
        (
            "admin_policy_enforced",
            "Nothing was connected: the administrator of your Google account doesn't let this client have what sesh asks for. Only they can change that.",
        ),
    ],
    redirects: Redirects::HttpsOrThisMachine,
};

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
}

/// Why a request to an authority came to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// It could not be reached, or its reply could not be read.
    Down,
    /// It says the grant (or the code) is no longer good.
    Gone,
    /// It refused the request for another reason.
    Refused,
    /// It doesn't know the client, or the client's secret is wrong.
    Client,
    /// The redirect address isn't one the client lists.
    Redirect,
}

/// Whether `a` would take `redirect` as a client's redirect address
/// (specs/096 FR-007). An authority the operator moved (`[outside]`, a
/// test stack's fake) takes any, as one that declares no rule does.
pub fn takes_redirect(a: &Authority, addresses: &BTreeMap<String, String>, redirect: &str) -> bool {
    let rule = a.setup.map(|s| s.redirects).unwrap_or(Redirects::Any);
    if rule == Redirects::Any || addresses.contains_key(a.component) {
        return true;
    }
    let Ok(u) = url::Url::parse(redirect) else {
        return false;
    };
    let (http, https) = (u.scheme() == "http", u.scheme() == "https");
    if !(http || https) || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name.eq_ignore_ascii_case("localhost")
                || (https
                    && psl::suffix(name.as_bytes())
                        .is_some_and(|s| s.is_known() && s.as_bytes().len() < name.len()))
        }
        None => false,
    }
}

/// The page that turns `services` on in a client's project at `a`, for
/// the connect card to open: the setup's address with the ids after it.
/// `None` with no setup, nothing to turn on, or an id that isn't a
/// plain one (letters, digits, dots and hyphens).
pub fn turn_on_address(a: &Authority, services: &[&str]) -> Option<String> {
    let setup = a.setup?;
    let plain = |s: &&str| {
        !s.is_empty()
            && s.len() <= 100
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    };
    (!services.is_empty() && services.iter().all(plain))
        .then(|| format!("{}{}", setup.turn_on, services.join(",")))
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
pub fn consent_address(
    a: &Authority,
    addresses: &BTreeMap<String, String>,
    client_id: &str,
    redirect: &str,
    scopes: &[&str],
    state: &str,
    verifier: &str,
) -> Option<String> {
    let mut u = url::Url::parse(&at(a, addresses).0).ok()?;
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", &scopes.join(" "))
            .append_pair("state", state)
            .append_pair("code_challenge", &challenge(verifier))
            .append_pair("code_challenge_method", "S256");
        for (k, v) in a.params {
            q.append_pair(k, v);
        }
    }
    Some(u.into())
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

async fn tokens(address: &str, form: &[(&str, &str)]) -> Result<Tokens, Failed> {
    let (status, body) = post(address, form).await?;
    if !(200..300).contains(&status) {
        // The authority's own name for what was wrong picks one of a
        // few answers; it is never kept or shown.
        return Err(match body["error"].as_str() {
            Some("invalid_grant") => Failed::Gone,
            Some("invalid_client" | "unauthorized_client" | "deleted_client") => Failed::Client,
            Some("redirect_uri_mismatch") => Failed::Redirect,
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
        )
        .unwrap();
        let u = url::Url::parse(&u).unwrap();
        let q: BTreeMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["scope"], "a b");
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
    fn google_takes_an_https_name_or_this_machine_as_a_redirect_address() {
        // specs/096 FR-007 (research.md R2)
        let none = BTreeMap::new();
        for ok in [
            "http://127.0.0.1:7002/grant/back",
            "http://localhost:7002/grant/back",
            "http://[::1]:7002/grant/back",
            "https://localhost/grant/back",
            "https://sesh.example.com/grant/back",
            "https://box.tail1234.ts.net/grant/back",
            "https://sesh.example.co.uk:7002/grant/back",
        ] {
            assert!(takes_redirect(&GOOGLE, &none, ok), "{ok}");
        }
        for bad in [
            "http://sesh.example.com/grant/back",
            "http://100.64.1.2:7002/grant/back",
            "https://100.64.1.2:7002/grant/back",
            "https://192.168.1.10/grant/back",
            "https://sesh.lan/grant/back",
            "https://sesh.local/grant/back",
            "https://sesh/grant/back",
            "https://com/grant/back",
            "https://me@sesh.example.com/grant/back",
            "ftp://sesh.example.com/grant/back",
            "/grant/back",
            "",
        ] {
            assert!(!takes_redirect(&GOOGLE, &none, bad), "{bad}");
        }
        // An authority the operator moved (a test stack's fake) takes any.
        let moved = BTreeMap::from([(GOOGLE.component.to_string(), "http://stub:8000/o".into())]);
        assert!(takes_redirect(
            &GOOGLE,
            &moved,
            "http://100.64.1.2:7002/grant/back"
        ));
        // So does one that declares no setup.
        let plain = Authority {
            component: "plain",
            authorize: "https://a.example/authorize",
            token: "https://a.example/token",
            revoke: "https://a.example/revoke",
            params: &[],
            setup: None,
        };
        assert!(takes_redirect(&plain, &none, "http://10.0.0.1/grant/back"));
        assert!(turn_on_address(&plain, &["a.example"]).is_none());
    }

    #[test]
    fn the_setup_names_only_the_consoles_own_pages() {
        // specs/096 FR-001, FR-006, SC-003: every address the connect
        // card can open for Google is https on the console's host, and
        // the turn-on page takes only plain ids after it.
        let s = GOOGLE.setup.expect("Google declares a setup");
        for a in [s.make, s.clients, s.turn_on] {
            let u = url::Url::parse(a).expect(a);
            assert_eq!(u.scheme(), "https", "{a}");
            assert_eq!(u.host_str(), Some("console.cloud.google.com"), "{a}");
            assert!(u.username().is_empty() && u.fragment().is_none(), "{a}");
        }
        assert_eq!(
            turn_on_address(&GOOGLE, &["calendarmcp.example", "calendar-json.example"]).as_deref(),
            Some(
                "https://console.cloud.google.com/flows/enableapi?apiid=calendarmcp.example,calendar-json.example"
            )
        );
        for bad in [
            &[][..],
            &[""][..],
            &["a.example&project=other"][..],
            &["a.example", "b example"][..],
            &["a.example/x"][..],
        ] {
            assert!(turn_on_address(&GOOGLE, bad).is_none(), "{bad:?}");
        }
        // The steps end where the card's form begins, and each declared
        // error has a fix.
        assert!(s.steps.len() >= 3 && s.steps.iter().all(|t| !t.is_empty()));
        assert!(
            s.faults
                .iter()
                .all(|f| !f.name.is_empty() && !f.fix.is_empty())
        );
        assert!(s.denials.iter().any(|(e, _)| *e == "access_denied"));
    }
}
