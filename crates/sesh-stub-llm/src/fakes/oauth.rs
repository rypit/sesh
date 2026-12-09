//! The fake authority a person's grant is made at (specs/039 FR-018), as
//! the core's OAuth seam (`core/seams/oauth.rs` in the gateway) asks it:
//! `GET /authorize` sends the browser straight back with a code, as a
//! person who said yes would be; `POST /token` exchanges that code, or a
//! refresh token, for an access token; `POST /revoke` forgets nothing,
//! having kept nothing.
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
            if !back.ends_with("/grant/back") || state.is_empty() {
                return Some(Reply::new(400, "text/plain", "no redirect_uri or state"));
            }
            let to = format!(
                "{back}?{}",
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("state", &state)
                    .append_pair("code", CODE)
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
                    form(r, "code") == CODE && form(r, "code_verifier").len() >= 43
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
