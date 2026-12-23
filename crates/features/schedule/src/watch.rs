//! Watching a page (ADR 0029 d6; L-RUN-020, L-RUN-021, L-EGR-049): the
//! gateway reads the page itself on each check, as plain text, from the
//! public internet only, and starts a run only when the text differs from
//! what it last saw. Only a digest of the text is ever kept.
//!
//! The read goes out by the core's one way to the public internet
//! (`Hosts::Public`), under the same rule and the same resolution as the
//! egress port a session's browser goes out through (`outside::pinned`):
//! every address the name resolves to must be public, the connection goes
//! to exactly those (DNS rebinding moves it nowhere), and no redirect is
//! followed. A watch needs no agent's browser and names no other feature
//! (ADR 0043 d1): it reads no logins and runs no page script.

use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Hosts, Outside, Words};
use sesh_gateway_core::outside::Req;

/// The pages schedules watch: any host on the public internet.
pub const PAGES: Outside = Outside {
    component: "watched-pages",
    hosts: Hosts::Public,
    reply_max: 2 << 20,
    secs: 20,
    gap_ms: 0,
    tools: &[],
    services: &[],
};

/// A digest of a page's text, with runs of whitespace as one space, so a
/// reflowed page is the same page.
pub fn digest(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    sesh_core::util::sha256_hex(flat.as_bytes())
}

/// Whether `url` may be watched: a plain http(s) address with a host, no
/// login, whose every address is on the public internet. Each read checks
/// the addresses again.
pub async fn address_ok(url: &str) -> Result<(), Words> {
    let u = url::Url::parse(url).map_err(|_| NOT_AN_ADDRESS)?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err(NOT_AN_ADDRESS);
    }
    let ips = sesh_gateway_core::outside::addresses(&u).await;
    if ips.is_empty()
        || ips
            .iter()
            .any(|ip| !sesh_gateway_core::outside::public(*ip))
    {
        return Err(NOT_PUBLIC);
    }
    Ok(())
}

pub const NOT_AN_ADDRESS: Words =
    Words::new("watch must be a plain http or https address; nothing was proposed.");
pub const NOT_PUBLIC: Words = Words::new(
    "That address isn't on the public internet, so it can't be watched; nothing was proposed.",
);

/// What a check of a watched page found.
#[derive(Debug, PartialEq)]
pub enum Checked {
    /// The first check: the page is recorded, and nothing runs.
    First(String),
    /// The same text as last time.
    Same,
    /// Different text: a run is due. The new digest is kept only once that
    /// run has happened.
    Changed(String),
    /// The page couldn't be read.
    Failed,
}

/// Compares a page's text, read or not, with the digest last kept.
pub fn compare(read: Result<String, ()>, known: &str) -> Checked {
    match read {
        Err(()) => Checked::Failed,
        Ok(text) => {
            let d = digest(&text);
            if known.is_empty() {
                Checked::First(d)
            } else if known == d {
                Checked::Same
            } else {
                Checked::Changed(d)
            }
        }
    }
}

/// The page's text: its markup made plain. An outside call, so it is made
/// before anything is written. Nothing of it is kept but its digest.
pub async fn read(cx: &Cx<'_>, url: &str) -> Result<String, ()> {
    #[cfg(test)]
    if let Some(page) = tests::page(url) {
        return page;
    }
    let r = cx
        .outside
        .get(url, Req::default())
        .await
        .map_err(|_: Refusal| ())?;
    if !r.success() {
        return Err(());
    }
    let text = r.text().ok_or(())?;
    Ok(sesh_gateway_core::text::strip_tags(text))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// The pages tests serve, by address: a public address can't be on
    /// loopback, so a test sets what its page reads as here.
    static PAGES: Mutex<Option<HashMap<String, Result<String, ()>>>> = Mutex::new(None);

    pub fn page(url: &str) -> Option<Result<String, ()>> {
        PAGES.lock().unwrap().as_ref()?.get(url).cloned()
    }

    /// From now on, `url` reads as `text` (or can't be read).
    pub fn set(url: &str, text: Result<&str, ()>) {
        PAGES
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(url.to_string(), text.map(str::to_string));
    }

    #[test]
    fn a_reflowed_page_is_the_same_page_and_a_changed_one_isnt() {
        // L-RUN-020
        let a = digest("Status:  In transit\n\n  Oslo");
        assert_eq!(a, digest("Status: In transit Oslo"));
        assert_eq!(a.len(), 64);
        assert_ne!(a, digest("Status: Out for delivery Oslo"));
        assert_ne!(a, digest("status: in transit oslo"), "case is content");
        assert_eq!(compare(Ok("x".into()), ""), Checked::First(digest("x")));
        assert_eq!(compare(Ok("x".into()), &digest("x")), Checked::Same);
        assert_eq!(
            compare(Ok("y".into()), &digest("x")),
            Checked::Changed(digest("y"))
        );
        assert_eq!(compare(Err(()), &digest("x")), Checked::Failed);
    }

    #[tokio::test]
    async fn only_a_public_address_may_be_watched() {
        // L-EGR-049 (the feature's half: a home-network page is refused)
        for bad in [
            "ftp://93.184.216.34/x",
            "https://user:pw@93.184.216.34/x",
            "not an address",
        ] {
            assert_eq!(
                address_ok(bad).await.map_err(|w| w.text()),
                Err(NOT_AN_ADDRESS.text()),
                "{bad}"
            );
        }
        for home in [
            "http://127.0.0.1/x",
            "http://192.168.1.10/router",
            "http://10.0.0.1/",
            "http://[::1]/",
            "http://169.254.169.254/latest",
        ] {
            assert_eq!(
                address_ok(home).await.map_err(|w| w.text()),
                Err(NOT_PUBLIC.text()),
                "{home}"
            );
        }
        assert!(address_ok("https://93.184.216.34/track").await.is_ok());
    }
}
