//! The chat app (specs/123 contracts/cli.md): `chat-app` answers on its
//! port with the page's content-security policy, `chat-signin` finds the
//! gateway's `/api` refusing a request with no sign-in, and `app-origins`
//! warns when no https address is set, without which phones and passkeys
//! can't work.

use super::*;

/// `chat-app`: the page on this host's loopback, with its policy, which
/// lets it frame the cards' origin.
pub(super) fn app_check(config: &Config, http: &dyn Http) -> Check {
    const ID: &str = "chat-app";
    let url = format!("{}/", config.loopback_app_url());
    let fix = "run `sesh up`; see `docker compose -p sesh logs chat-app`";
    let r = match http.get(&url, None) {
        Ok(r) => r,
        Err(e) => return Check::fail(ID, format!("can't reach the chat app at {url}: {e}"), fix),
    };
    if r.status != 200 {
        return Check::fail(
            ID,
            format!("the chat app answered {} at {url}", r.status),
            fix,
        );
    }
    let Some(csp) = r.header("content-security-policy") else {
        return Check::fail(
            ID,
            format!("the chat app's page at {url} has no content-security policy"),
            fix,
        );
    };
    let has = |rule: &str| csp.split(';').any(|d| d.trim() == rule);
    let frames = format!("frame-src {}", config.card_origins());
    let mut missing: Vec<String> = ["default-src 'self'", "frame-ancestors 'none'"]
        .iter()
        .filter(|r| !has(r))
        .map(|r| r.to_string())
        .collect();
    if !has(&frames) {
        missing.push(frames);
    }
    if missing.is_empty() {
        Check::pass(
            ID,
            format!("the chat app answers at {url} with its content-security policy"),
        )
    } else {
        Check::fail(
            ID,
            format!(
                "the chat app's policy lacks {} (the cards are served from {})",
                missing.join(", "),
                config.card_origins()
            ),
            "run `sesh up`, which starts the chat app with the cards' address",
        )
    }
}

/// `chat-signin`: the gateway's `/api`, through the chat app, refuses a
/// request that carries no sign-in.
pub(super) fn signin_check(config: &Config, http: &dyn Http) -> Check {
    const ID: &str = "chat-signin";
    let url = format!("{}/api/me", config.loopback_app_url());
    match http.get(&url, None) {
        Ok(r) if r.status == 403 => {
            Check::pass(ID, "the chat's API refuses a request with no sign-in")
        }
        Ok(r) if r.status == 502 => Check::fail(
            ID,
            "the chat app can't reach the gateway's chat listener",
            "run `sesh up`; see `docker compose -p sesh logs gateway`",
        ),
        Ok(r) => Check::fail(
            ID,
            format!(
                "the chat's API answered {} to a request with no sign-in",
                r.status
            ),
            "check `docker compose -p sesh logs gateway`; the gateway must refuse it",
        ),
        Err(e) => Check::fail(
            ID,
            format!("can't reach the chat app at {url}: {e}"),
            "run `sesh up`",
        ),
    }
}

/// `app-origins`: an https address for the chat app, which phones and
/// passkeys need. A warning only: a household may chat on this host alone.
pub(super) fn origins_check(config: &Config) -> Check {
    const ID: &str = "app-origins";
    match config
        .gateway
        .app_origins
        .iter()
        .find(|o| o.starts_with("https://"))
    {
        Some(o) => Check::pass(ID, format!("people open the chat at {o}")),
        None => Check::warn(
            ID,
            "no https address in [gateway] app_origins, so phones and passkeys can't work",
            format!(
                "serve the chat app on your tailnet (`tailscale serve --bg --https=443 http://127.0.0.1:{}`), add its https address to app_origins in sesh.toml, then run `sesh up`",
                config.ports.app
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{DownHttp, FakeHttp};

    const POLICY: &str = "default-src 'self'; script-src 'self'; frame-src http://127.0.0.1:7002; frame-ancestors 'none'; base-uri 'none'";

    fn config() -> Config {
        Config::new(crate::init::STUB_URL, "m")
    }

    fn page(status: u16, policy: Option<&str>) -> FakeHttp {
        let h = FakeHttp::new(move |method, url, _| {
            assert_eq!((method, url), ("GET", "http://127.0.0.1:31337/"));
            (status, json!("<!doctype html>"))
        });
        match policy {
            Some(p) => h.with_header("content-security-policy", p),
            None => h,
        }
    }

    #[test]
    fn the_chat_app_answers_with_its_policy() {
        // specs/123 contracts/cli.md, T040.
        let c = config();
        let ok = app_check(&c, &page(200, Some(POLICY)));
        assert_eq!(ok.status, Status::Pass, "{}", ok.detail);
        assert!(
            ok.detail.contains("http://127.0.0.1:31337/"),
            "{}",
            ok.detail
        );
        let bare = app_check(&c, &page(200, None));
        assert_eq!(bare.status, Status::Fail);
        assert!(
            bare.detail.contains("no content-security policy"),
            "{}",
            bare.detail
        );
        // The cards served from another address than the policy frames.
        let mut moved = config();
        moved.gateway.approvals_base_url = "https://box.tail1.ts.net:7002".into();
        let f = app_check(&moved, &page(200, Some(POLICY)));
        assert_eq!(f.status, Status::Fail);
        assert!(
            f.detail.contains("frame-src https://box.tail1.ts.net:7002"),
            "{}",
            f.detail
        );
        assert_eq!(app_check(&c, &page(404, Some(POLICY))).status, Status::Fail);
        let down = app_check(&c, &DownHttp);
        assert_eq!(down.status, Status::Fail);
        assert!(down.fix.unwrap().contains("sesh up"));
    }

    #[test]
    fn the_chats_api_refuses_a_request_with_no_sign_in() {
        // specs/123 contracts/cli.md, T040.
        let c = config();
        let answering = |status: u16| {
            FakeHttp::new(move |method, url, _| {
                assert_eq!((method, url), ("GET", "http://127.0.0.1:31337/api/me"));
                (status, json!({}))
            })
        };
        assert_eq!(signin_check(&c, &answering(403)).status, Status::Pass);
        let open = signin_check(&c, &answering(200));
        assert_eq!(open.status, Status::Fail);
        assert!(open.detail.contains("answered 200"), "{}", open.detail);
        let gone = signin_check(&c, &answering(502));
        assert!(
            gone.detail.contains("can't reach the gateway"),
            "{}",
            gone.detail
        );
        assert_eq!(signin_check(&c, &DownHttp).status, Status::Fail);
    }

    #[test]
    fn no_https_origin_is_a_warning() {
        // specs/123 contracts/cli.md: phones and passkeys need https.
        let mut c = config();
        let w = origins_check(&c);
        assert_eq!(w.status, Status::Warn);
        assert!(w.detail.contains("phones and passkeys"), "{}", w.detail);
        assert!(w.fix.unwrap().contains("http://127.0.0.1:31337"));
        c.gateway.app_origins = vec!["http://localhost:31337".into()];
        assert_eq!(origins_check(&c).status, Status::Warn);
        c.gateway
            .app_origins
            .push("https://box.tail1.ts.net".into());
        let p = origins_check(&c);
        assert_eq!(p.status, Status::Pass);
        assert!(p.detail.contains("https://box.tail1.ts.net"));
    }
}
