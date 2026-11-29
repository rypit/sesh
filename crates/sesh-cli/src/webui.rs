//! Seam: the CLI's only route to Open WebUI's API (specs/014 research.md
//! R5), over its loopback port. It signs in as the admin and changes the
//! admin's password; nothing else.

use crate::host::http::Http;
use anyhow::{Context, Result, bail};
use serde_json::json;

pub fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// A session token for `email`, or an error naming the refusal (never a value).
pub fn sign_in(http: &dyn Http, base: &str, email: &str, password: &str) -> Result<String> {
    let r = http.post(
        &format!("{base}/api/v1/auths/signin"),
        None,
        &json!({"email": email, "password": password}),
    )?;
    if r.status != 200 {
        bail!("Open WebUI refused the admin's sign-in ({})", r.status);
    }
    r.body["token"]
        .as_str()
        .map(str::to_string)
        .context("Open WebUI's sign-in reply had no token")
}

/// Changes the admin's password, signed in with the old one.
pub fn change_admin_password(
    http: &dyn Http,
    base: &str,
    email: &str,
    old: &str,
    new: &str,
) -> Result<()> {
    let token = sign_in(http, base, email, old)?;
    let r = http.post(
        &format!("{base}/api/v1/auths/update/password"),
        Some(&token),
        &json!({"password": old, "new_password": new}),
    )?;
    if r.status != 200 {
        bail!("Open WebUI refused the password change ({})", r.status);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    #[test]
    fn signs_in_with_the_old_password_then_changes_it() {
        let http = FakeHttp::new(|_, url, body| {
            let b = body.unwrap();
            if url.ends_with("/signin") {
                return if b["password"] == "old" {
                    (200, json!({"token": "t"}))
                } else {
                    (400, json!({"detail": "wrong"}))
                };
            }
            assert!(url.ends_with("/update/password"));
            assert_eq!(
                (b["password"].as_str(), b["new_password"].as_str()),
                (Some("old"), Some("new"))
            );
            (200, json!(true))
        });
        change_admin_password(&http, "http://x", "a@b", "old", "new").unwrap();
        let e = change_admin_password(&http, "http://x", "a@b", "wrong", "new").unwrap_err();
        assert!(
            e.to_string().contains("refused the admin's sign-in (400)"),
            "{e}"
        );
        assert!(!e.to_string().contains("wrong"), "no value in the error");
    }
}
