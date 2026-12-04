//! Watching a page (specs/022 research R7): the gateway reads the page
//! itself on each check, through the schedule's agent's browser (a fresh
//! context, online only through the egress proxy, which refuses the home
//! network), and starts a run only when the page's text differs from the
//! last check's. Only a digest of the text is ever kept.

use super::store::Schedule;
use crate::Gateway;
use serde_json::json;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;

/// How the gateway reads a watched page.
pub enum Reader {
    /// The agent's own browser, as `browser.read` does.
    Browser,
    /// For tests: each address's text, or why it can't be read.
    Fixed(Mutex<HashMap<String, Result<String, String>>>),
}

impl Default for Reader {
    fn default() -> Self {
        Reader::Fixed(Mutex::default())
    }
}

impl Reader {
    /// For tests: what `url` reads as from now on.
    pub fn set(&self, url: &str, page: Result<&str, &str>) {
        if let Reader::Fixed(m) = self {
            m.locked().insert(
                url.to_string(),
                page.map(str::to_string).map_err(str::to_string),
            );
        }
    }

    /// The page's text for schedule `s`, read under its agent's own
    /// browser rules.
    pub async fn read(&self, gw: &Gateway, s: &Schedule, url: &str) -> Result<String, String> {
        match self {
            Reader::Fixed(m) => m
                .locked()
                .get(url)
                .cloned()
                .unwrap_or_else(|| Err("the page didn't load".into())),
            Reader::Browser => {
                let scope = crate::owners::Scope {
                    owner: s.owner.clone(),
                    topic: String::new(),
                };
                let page = crate::browser::call(gw, &scope, &s.agent, "read", &json!({"url": url}))
                    .await?;
                // The page's own text when the reader names it; else all
                // it returned.
                Ok(match page.get("text").and_then(|t| t.as_str()) {
                    Some(t) => format!("{}\n{t}", page["title"].as_str().unwrap_or("")),
                    None => page.to_string(),
                })
            }
        }
    }
}

/// A digest of a page's text, with runs of whitespace as one space, so a
/// reflowed page is the same page.
pub fn digest(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    sesh_core::util::sha256_hex(flat.as_bytes())
}

/// Whether `url` may be watched: an http(s) address on the public
/// internet, by the rule the gateway applies to a feed's address (ADR
/// 0026). Each check goes through the browser's egress proxy as well, so
/// an address that later moves to the home network is refused there.
pub async fn address_ok(gw: &Gateway, url: &str) -> Result<(), String> {
    let u = url::Url::parse(url).map_err(|_| "watch must be a web address".to_string())?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return Err("watch must be a plain http or https address".into());
    }
    crate::connectors::feeds::check_public(&u, &gw.settings.browser.egress_allow)
        .await
        .map_err(|_| {
            "that address isn't on the public internet, so it can't be watched".to_string()
        })
}

/// What a check of a watched page found.
#[derive(Debug, PartialEq)]
pub enum Checked {
    /// The first check: the page is recorded, and nothing runs.
    First(String),
    /// The same text as last time.
    Same,
    /// Different text: a run is due. The new digest is recorded only
    /// once that run has happened.
    Changed(String),
    /// The page couldn't be read; a short reason, with no content.
    Failed(String),
}

/// Reads schedule `s`'s watched page and compares it with its last check.
pub async fn check(gw: &Gateway, s: &Schedule, url: &str) -> Checked {
    match gw.pages.read(gw, s, url).await {
        Err(why) => Checked::Failed(sesh_core::util::truncate(&why, 100, "…")),
        Ok(text) => {
            let d = digest(&text);
            if s.page_digest.is_empty() {
                Checked::First(d)
            } else if s.page_digest == d {
                Checked::Same
            } else {
                Checked::Changed(d)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reflowed_page_is_the_same_page_and_a_changed_one_isnt() {
        let a = digest("Status:  In transit\n\n  Oslo");
        assert_eq!(a, digest("Status: In transit Oslo"));
        assert_eq!(a.len(), 64);
        assert_ne!(a, digest("Status: Out for delivery Oslo"));
        assert_ne!(a, digest("status: in transit oslo"), "case is content");
    }
}
