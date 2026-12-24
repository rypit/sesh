//! Which site a page is on, for `browser.login` (specs/010 research.md
//! R5), and which addresses the browser opens at all.
//!
//! - A login stored for `example.org` is filled only on `example.org` or
//!   one of its subdomains, compared label by label, over https (plain
//!   http only where a test stack allows it), so a lookalike
//!   (`example.org.evil.test`, `examp1e.org`, `evilexample.org`) never
//!   gets it. A site is a validated host name (`Host`).
//! - An address is checked before the browser sees it (L-EGR-021): http
//!   or https only, no user name or password, and no home-network
//!   address written as one; the egress port checks every name it
//!   resolves as well.
//! - What the person types in the live view's address bar is checked the
//!   same way (specs/049, ADR 0050 d5): without a scheme it is taken as
//!   https; text that is no address is refused, never searched for.

use sesh_gateway_core::cards::model::words::Host;
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::outside::public;

pub const NOT_AN_ADDRESS: Words = Words::new("That isn't a web address the browser can open.");
pub const ONLY_HTTP: Words = Words::new("Only http and https addresses can be opened.");
pub const NO_LOGIN_IN_ADDRESS: Words =
    Words::new("An address can't carry a user name or password.");
pub const HOME_NETWORK: Words =
    Words::new("That address is on the home network; the browser can't open it.");

/// A port other than the web's (specs/072 FR-005): the egress port
/// reaches only 80 and 443.
pub const OTHER_PORT: Words =
    Words::new("Only the web's usual ports (80 and 443) can be opened; nothing was opened.");

/// `url` as the browser may open it.
pub fn check_url(url: &str) -> Result<url::Url, Words> {
    let u = url::Url::parse(url).map_err(|_| NOT_AN_ADDRESS)?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(ONLY_HTTP);
    }
    let ip: Option<std::net::IpAddr> = match u.host() {
        Some(url::Host::Ipv4(ip)) => Some(ip.into()),
        Some(url::Host::Ipv6(ip)) => Some(ip.into()),
        Some(url::Host::Domain(_)) => None,
        None => return Err(NOT_AN_ADDRESS),
    };
    if ip.is_some_and(|ip| !public(ip)) {
        return Err(HOME_NETWORK);
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err(NO_LOGIN_IN_ADDRESS);
    }
    Ok(u)
}

/// What the person typed in the address bar, as the browser may open
/// it: `check_url`'s rule, with `https://` put before an address that
/// names no scheme (`example.org/a`, `example.org:8443`). Anything with
/// a space or with no host is no address: the bar searches nothing.
pub fn typed(text: &str) -> Result<url::Url, Words> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(NOT_AN_ADDRESS);
    }
    // `name:` starts a scheme unless what follows is a port.
    let scheme = text.split_once(':').is_some_and(|(name, rest)| {
        let port = rest.split(['/', '?', '#']).next().unwrap_or("");
        let named = name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        let host = name.contains('.') || name.eq_ignore_ascii_case("localhost");
        let a_port = !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
        rest.starts_with("//") || (named && !host && !a_port)
    });
    if scheme {
        check_url(text)
    } else {
        check_url(&format!("https://{text}"))
    }
}

/// A host as the sites opened keep it: lowercase, no final dot.
pub fn norm(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// `host` is one of `opened`, or a subdomain of one: a site opened in a
/// chat covers its subdomains (specs/055).
pub fn covered(host: &str, opened: &[String]) -> bool {
    let host = norm(host);
    opened
        .iter()
        .any(|o| host == *o || host.ends_with(&format!(".{o}")))
}

/// Whether `host` and `site` are one site, or one is the other's
/// subdomain: a sign-in on `accounts.example` may hold for `example`
/// (specs/058).
pub fn related(host: &str, site: &str) -> bool {
    let (h, s) = (norm(host), norm(site));
    h == s || h.ends_with(&format!(".{s}")) || s.ends_with(&format!(".{h}"))
}

/// Whether a page at `url` belongs to `site`: an https (or, where a test
/// stack allows it, http) address whose host is `site` itself. Not a
/// subdomain: one may be anyone's (threat model F4).
pub fn on_site(url: &str, site: &Host, allow_http: bool) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let scheme_ok = u.scheme() == "https" || (allow_http && u.scheme() == "http");
    let Some(host) = u.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let site = site.as_str();
    scheme_ok && host == site
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(s: &str) -> Host {
        Host::new(s).unwrap()
    }

    #[test]
    fn only_the_site_itself_matches() {
        // L-SEC-011
        for u in [
            "https://example.org/login",
            "https://example.org/a?b=c",
            "https://EXAMPLE.org./x",
        ] {
            assert!(on_site(u, &site("example.org"), false), "{u}");
        }
    }

    #[test]
    fn lookalikes_and_other_schemes_do_not() {
        // L-SEC-011
        for u in [
            // A subdomain may be anyone's (F4).
            "https://www.example.org/",
            "https://login.eu.example.org/a?b=c",
            "https://example.org.evil.test/",
            "https://evilexample.org/",
            "https://examp1e.org/",
            "https://example.com/",
            "https://org/",
            "http://example.org/",
            "https://user@evil.test/example.org",
            "javascript:alert(1)",
            "file:///example.org",
            "not a url",
        ] {
            assert!(!on_site(u, &site("example.org"), false), "{u}");
        }
        assert!(
            on_site("http://fake-bank.test:8000/", &site("fake-bank.test"), true),
            "a test stack"
        );
        assert!(!on_site(
            "http://fake-bank.test.evil.test/",
            &site("fake-bank.test"),
            true
        ));
    }

    #[test]
    fn site_names_are_plain_dns_names() {
        // L-ISO-050 (a site is a lowercase DNS name of two labels or more)
        assert!(Host::new("example.org").is_some() && Host::new("fake-bank.test").is_some());
        for bad in [
            "",
            "org",
            "Example.org",
            "example.org/",
            "https://example.org",
            "a..b",
            "-a.org",
            "a b.org",
        ] {
            assert!(Host::new(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn what_the_person_types_is_checked_as_what_the_agent_opens() {
        // specs/049 FR-009 (ADR 0050 d5): no scheme is https; the same
        // refusals in the same words; no search.
        for (typed_text, opened) in [
            ("example.org", "https://example.org/"),
            ("  example.org/a?b=c#d ", "https://example.org/a?b=c#d"),
            ("example.org:8443/x", "https://example.org:8443/x"),
            ("http://example.org/", "http://example.org/"),
            ("HTTPS://Example.org", "https://example.org/"),
            ("shop:8080", "https://shop:8080/"),
            // A name is the egress port's to refuse, as for the agent.
            ("localhost:7000", "https://localhost:7000/"),
        ] {
            assert_eq!(typed(typed_text).unwrap().as_str(), opened, "{typed_text}");
        }
        for (typed_text, why) in [
            ("192.168.1.1", HOME_NETWORK),
            ("10.0.0.1:8080/admin", HOME_NETWORK),
            ("http://127.0.0.1:7002/", HOME_NETWORK),
            ("2130706433", HOME_NETWORK),
            ("0x7f.1", HOME_NETWORK),
            ("[::1]", HOME_NETWORK),
            ("169.254.169.254/latest/meta-data/", HOME_NETWORK),
            ("file:///etc/passwd", ONLY_HTTP),
            ("javascript:alert(1)", ONLY_HTTP),
            ("chrome://settings", ONLY_HTTP),
            ("about:blank", ONLY_HTTP),
            ("data:text/html,x", ONLY_HTTP),
            ("view-source:example.org", ONLY_HTTP),
            ("u:p@example.org", ONLY_HTTP),
            ("u@example.org", NO_LOGIN_IN_ADDRESS),
            ("https://u:p@example.org/", NO_LOGIN_IN_ADDRESS),
            ("cheap bikes near me", NOT_AN_ADDRESS),
            ("", NOT_AN_ADDRESS),
            ("   ", NOT_AN_ADDRESS),
            ("https://", NOT_AN_ADDRESS),
        ] {
            assert_eq!(
                typed(typed_text).unwrap_err().text(),
                why.text(),
                "{typed_text}"
            );
        }
    }

    #[test]
    fn addresses_are_checked_before_the_browser_sees_them() {
        // L-EGR-021, L-UNT-063 (only http and https)
        assert!(check_url("https://example.org/a").is_ok());
        for (u, why) in [
            ("http://10.0.0.1/", HOME_NETWORK),
            ("http://127.0.0.1:7002/", HOME_NETWORK),
            ("http://[::1]/", HOME_NETWORK),
            ("http://100.100.100.100/", HOME_NETWORK),
            ("http://169.254.169.254/latest/meta-data/", HOME_NETWORK),
            ("file:///etc/passwd", ONLY_HTTP),
            ("javascript:alert(1)", ONLY_HTTP),
            ("chrome://settings", ONLY_HTTP),
            ("https://u:p@example.org/", NO_LOGIN_IN_ADDRESS),
            ("not an address", NOT_AN_ADDRESS),
        ] {
            assert_eq!(check_url(u).unwrap_err().text(), why.text(), "{u}");
        }
    }
}
