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

use crate::core::cards::model::words::Host;
use crate::core::declare::Words;
use crate::core::outside::public;

pub const NOT_AN_ADDRESS: Words = Words::new("That isn't a web address the browser can open.");
pub const ONLY_HTTP: Words = Words::new("Only http and https addresses can be opened.");
pub const NO_LOGIN_IN_ADDRESS: Words =
    Words::new("An address can't carry a user name or password.");
pub const HOME_NETWORK: Words =
    Words::new("That address is on the home network; the browser can't open it.");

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

/// Whether a page at `url` belongs to `site`: an https (or, where a test
/// stack allows it, http) address whose host is `site` or a subdomain.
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
    scheme_ok && (host == site || host.ends_with(&format!(".{site}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(s: &str) -> Host {
        Host::new(s).unwrap()
    }

    #[test]
    fn the_site_and_its_subdomains_match() {
        // L-SEC-011
        for u in [
            "https://example.org/login",
            "https://www.example.org/",
            "https://login.eu.example.org/a?b=c",
            "https://EXAMPLE.org./x",
        ] {
            assert!(on_site(u, &site("example.org"), false), "{u}");
        }
    }

    #[test]
    fn lookalikes_and_other_schemes_do_not() {
        // L-SEC-011
        for u in [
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
