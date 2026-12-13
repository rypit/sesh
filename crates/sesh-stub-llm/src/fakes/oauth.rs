//! The fake authority a person's grant is made at (specs/039 FR-018), as
//! the core's OAuth seam (`core/seams/oauth.rs` in the gateway) asks it:
//! `GET /authorize` sends the browser straight back with a code, as a
//! person who said yes would be, signed in as the account the gateway
//! hinted ([`code_for`]); `POST /token` exchanges that code, or a refresh
//! token, for an access token, with an ID token naming that account for
//! a code (threat model F31); `POST /revoke` forgets nothing, having kept
//! nothing.
//!
//! Every value it issues is a fixed test value, never a secret: any
//! client is accepted, and the tokens are worth something only to the
//! stub's own fakes.

use super::{Reply, Req};
use serde_json::json;

/// The code a consent ends with.
pub const CODE: &str = "stub-code";
/// What the fakes take as a bearer.
pub const ACCESS: &str = "stub-access";
const REFRESH: &str = "stub-refresh";

/// The code a consent by the account `email` ends with: the stub's
/// code and the address, in hexadecimal. A harness that skips the
/// authority's page builds it from the consent address's `login_hint`.
pub fn code_for(email: &str) -> String {
    let hex: String = email.bytes().map(|b| format!("{b:02x}")).collect();
    format!("{CODE}.{hex}")
}

/// The account a code was issued for, if it names one.
fn email_of(code: &str) -> Option<String> {
    let hex = code.strip_prefix(CODE)?.strip_prefix('.')?;
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

/// An ID token for `email`, for the client `aud`: unsigned, as the core
/// reads one straight from the token endpoint.
fn id_token(email: &str, aud: &str) -> String {
    use base64::Engine;
    let b = |v: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);
    let claims = json!({"aud": aud, "email": email, "email_verified": true});
    format!(
        "{}.{}.",
        b(br#"{"alg":"none"}"#),
        b(claims.to_string().as_bytes())
    )
}

fn form(r: &Req, key: &str) -> String {
    url::form_urlencoded::parse(r.body)
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

pub fn handle(r: &Req) -> Option<Reply> {
    match (r.method, r.path()) {
        ("GET", "/authorize") => {
            // Back to where the gateway said, with its state: only an
            // address of this kind, so the fake redirects nowhere else.
            let back = r.query("redirect_uri").unwrap_or_default();
            let state = r.query("state").unwrap_or_default();
            let code = match r.query("login_hint") {
                Some(h) if !h.is_empty() => code_for(&h),
                _ => CODE.to_string(),
            };
            if !back.ends_with("/grant/back") || state.is_empty() {
                return Some(Reply::new(400, "text/plain", "no redirect_uri or state"));
            }
            let to = format!(
                "{back}?{}",
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("state", &state)
                    .append_pair("code", &code)
                    .finish()
            );
            let mut reply = Reply::new(302, "text/plain", "");
            reply.headers.push(("Location", to));
            Some(reply)
        }
        ("POST", "/token") => {
            let ok = match form(r, "grant_type").as_str() {
                // PKCE: a code is exchanged only with its verifier.
                "authorization_code" => {
                    let c = form(r, "code");
                    (c == CODE || email_of(&c).is_some()) && form(r, "code_verifier").len() >= 43
                }
                "refresh_token" => form(r, "refresh_token") == REFRESH,
                _ => false,
            };
            if !ok || form(r, "client_id").is_empty() || form(r, "client_secret").is_empty() {
                return Some(Reply::json(400, &json!({"error": "invalid_grant"})));
            }
            let mut body = json!({"access_token": ACCESS, "expires_in": 3600,
                "token_type": "Bearer"});
            if form(r, "grant_type") == "authorization_code" {
                body["refresh_token"] = json!(REFRESH);
                if let Some(email) = email_of(&form(r, "code")) {
                    body["id_token"] = json!(id_token(&email, &form(r, "client_id")));
                }
            }
            Some(Reply::json(200, &body))
        }
        ("POST", "/revoke") => Some(Reply::json(200, &json!({}))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::get;
    use super::*;

    fn post<'a>(url: &'a str, body: &'a str) -> Req<'a> {
        Req {
            method: "POST",
            body: body.as_bytes(),
            content_type: "application/x-www-form-urlencoded",
            ..get(url)
        }
    }

    #[test]
    fn a_consent_comes_back_with_a_code_that_is_exchanged_once_verified() {
        let r = handle(&get(
            "/authorize?client_id=c&redirect_uri=https%3A%2F%2Fsesh.example%2Fgrant%2Fback&state=s1&scope=a+b",
        ))
        .unwrap();
        assert_eq!(r.status, 302);
        assert_eq!(
            r.headers[0].1,
            "https://sesh.example/grant/back?state=s1&code=stub-code"
        );
        // Hinted, the code names the account, and its exchange says which.
        let r = handle(&get(
            "/authorize?client_id=c&redirect_uri=https%3A%2F%2Fsesh.example%2Fgrant%2Fback&state=s1&login_hint=ana%40example.org",
        ))
        .unwrap();
        let code = code_for("ana@example.org");
        assert!(r.headers[0].1.ends_with(&format!("code={code}")));
        assert_eq!(email_of(&code).as_deref(), Some("ana@example.org"));
        let verifier = "v".repeat(43);
        let t = handle(&post(
            "/token",
            &format!("grant_type=authorization_code&code={code}&code_verifier={verifier}&client_id=c&client_secret=s"),
        ))
        .unwrap()
        .text();
        assert!(t.contains("id_token"), "{t}");
        // Only the gateway's own address is sent back to.
        let other = handle(&get(
            "/authorize?redirect_uri=https%3A%2F%2Fevil.example%2F&state=s",
        ));
        assert_eq!(other.unwrap().status, 400);

        let verifier = "v".repeat(43);
        let good = format!(
            "grant_type=authorization_code&code=stub-code&code_verifier={verifier}&client_id=c&client_secret=s"
        );
        let t = handle(&post("/token", &good)).unwrap().text();
        assert!(t.contains("stub-access") && t.contains("stub-refresh"));
        for bad in [
            "grant_type=authorization_code&code=stub-code&client_id=c&client_secret=s",
            "grant_type=authorization_code&code=other&code_verifier=vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv&client_id=c&client_secret=s",
            "grant_type=refresh_token&refresh_token=nope&client_id=c&client_secret=s",
            "grant_type=refresh_token&refresh_token=stub-refresh",
        ] {
            assert_eq!(handle(&post("/token", bad)).unwrap().status, 400, "{bad}");
        }
        let again = handle(&post(
            "/token",
            "grant_type=refresh_token&refresh_token=stub-refresh&client_id=c&client_secret=s",
        ))
        .unwrap()
        .text();
        assert!(again.contains("stub-access") && !again.contains("refresh_token"));
        assert_eq!(handle(&post("/revoke", "token=x")).unwrap().status, 200);
        assert!(handle(&get("/v1/models")).is_none());
    }
}
