//! ClearURLs' rules (ADR 0086 d3): the one module that reads them.
//!
//! `clearurls/data.min.json` is ClearURLs' rule file
//! (<https://gitlab.com/ClearURLs/rules>), kept as it is under its own
//! licence, LGPL 3.0 (`clearurls/LICENSE`). It is data: each provider
//! names the addresses it applies to, the query keys that only track,
//! patterns removed from the whole address, the wrappers that only pass
//! you on (and where to), and whether its addresses are trackers through
//! and through. Updating it is a reviewed change to this repository.

use regex_automata::meta::Regex;
use regex_automata::util::syntax;
use std::sync::LazyLock;
use url::Url;

const DATA: &str = include_str!("clearurls/data.min.json");

/// One provider's rules, compiled.
struct Provider {
    url: Regex,
    complete: bool,
    /// Query and fragment keys removed: its rules and its referral
    /// marketing, each matched whole.
    keys: Vec<Regex>,
    raw: Vec<Regex>,
    exceptions: Vec<Regex>,
    redirections: Vec<Regex>,
}

fn compile(p: &str) -> Result<Regex, String> {
    Regex::builder()
        .syntax(syntax::Config::new().case_insensitive(true))
        .build(p)
        .map_err(|e| format!("{p}: {e}"))
}

fn parse(data: &str) -> Result<Vec<Provider>, String> {
    let v: serde_json::Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let providers = v["providers"].as_object().ok_or("no providers")?;
    let list = |p: &serde_json::Value, k: &str, whole: bool| -> Result<Vec<Regex>, String> {
        p[k].as_array()
            .map(|a| a.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.as_str())
            .map(|r| {
                if whole {
                    compile(&format!("^(?:{r})$"))
                } else {
                    compile(r)
                }
            })
            .collect()
    };
    let mut out = Vec::new();
    for p in providers.values() {
        let mut keys = list(p, "rules", true)?;
        keys.extend(list(p, "referralMarketing", true)?);
        out.push(Provider {
            url: compile(p["urlPattern"].as_str().ok_or("no urlPattern")?)?,
            complete: p["completeProvider"].as_bool().unwrap_or(false),
            keys,
            raw: list(p, "rawRules", false)?,
            exceptions: list(p, "exceptions", false)?,
            redirections: list(p, "redirections", false)?,
        });
    }
    Ok(out)
}

/// The rules, compiled once. A file that doesn't compile is a build
/// error in effect: a test compiles every pattern.
static PROVIDERS: LazyLock<Vec<Provider>> = LazyLock::new(|| parse(DATA).unwrap_or_default());

/// An address after ClearURLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cleaned {
    pub url: Url,
    /// Something was removed or unwrapped.
    pub changed: bool,
    /// A provider ClearURLs blocks whole: a tracker through and through.
    pub blocked: bool,
}

/// `u` without its trackers, unwrapped from the wrappers ClearURLs knows.
pub(super) fn clean(u: Url) -> Cleaned {
    clean_in(&PROVIDERS, u, 0)
}

fn clean_in(providers: &[Provider], u: Url, depth: u8) -> Cleaned {
    let mut s = u.as_str().to_string();
    let mut blocked = false;
    let mut changed = false;
    for p in providers {
        if !p.url.is_match(s.as_str()) || p.exceptions.iter().any(|e| e.is_match(s.as_str())) {
            continue;
        }
        blocked |= p.complete;
        for r in &p.redirections {
            let mut caps = r.create_captures();
            r.captures(s.as_str(), &mut caps);
            let Some(g) = caps.get_group(1) else {
                continue;
            };
            let target = percent_decode(&s[g.range()]);
            if depth < 5
                && let Ok(t) = Url::parse(&target)
                && matches!(t.scheme(), "http" | "https")
            {
                let mut c = clean_in(providers, t, depth + 1);
                c.changed = true;
                return c;
            }
        }
        for r in &p.raw {
            let mut kept = String::with_capacity(s.len());
            let mut last = 0;
            for m in r.find_iter(s.as_str()) {
                kept.push_str(&s[last..m.start()]);
                last = m.end();
            }
            kept.push_str(&s[last..]);
            if kept != s
                && let Ok(n) = Url::parse(&kept)
            {
                s = n.as_str().to_string();
                changed = true;
            }
        }
        if p.keys.is_empty() {
            continue;
        }
        let Ok(mut n) = Url::parse(&s) else {
            continue;
        };
        let drop = |key: &str| {
            let k = percent_decode(&key.replace('+', " "));
            p.keys
                .iter()
                .any(|r| r.is_match(k.as_str()) || r.is_match(key))
        };
        if let Some(q) = n.query().map(str::to_string) {
            let (kept, removed) = without(&q, &drop);
            if removed {
                n.set_query(if kept.is_empty() { None } else { Some(&kept) });
                changed = true;
            }
        }
        if let Some(f) = n.fragment().filter(|f| f.contains('=')).map(str::to_string) {
            let (kept, removed) = without(&f, &drop);
            if removed {
                n.set_fragment(if kept.is_empty() { None } else { Some(&kept) });
                changed = true;
            }
        }
        s = n.as_str().to_string();
    }
    Cleaned {
        url: Url::parse(&s).unwrap_or(u),
        changed,
        blocked,
    }
}

/// `pairs` (`a=1&b=2`) without the keys `drop` names, as written.
fn without(pairs: &str, drop: &dyn Fn(&str) -> bool) -> (String, bool) {
    let mut removed = false;
    let kept: Vec<&str> = pairs
        .split('&')
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            let d = !p.is_empty() && drop(key);
            removed |= d;
            !d
        })
        .collect();
    (kept.join("&"), removed)
}

/// `%xx` decoded, as `decodeURIComponent` does; what isn't UTF-8 is
/// replaced.
pub(super) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Cleaned {
        clean(Url::parse(s).unwrap())
    }

    #[test]
    fn every_pattern_compiles() {
        let p = parse(DATA).expect("ClearURLs' rules compile");
        assert!(p.len() > 150, "{}", p.len());
        assert_eq!(p.len(), PROVIDERS.len());
    }

    #[test]
    fn trackers_are_removed_and_the_rest_kept_as_written() {
        let x = c("https://news.example/a?id=7&utm_source=x&utm_medium=y&q=a%20b#top");
        assert_eq!(x.url.as_str(), "https://news.example/a?id=7&q=a%20b#top");
        assert!(x.changed && !x.blocked);
        let x = c("https://news.example/a?utm_source=x");
        assert_eq!(x.url.as_str(), "https://news.example/a");
        let x = c("https://news.example/a?fbclid=abc#utm_campaign=z");
        assert_eq!(x.url.as_str(), "https://news.example/a");
        let x = c("https://plain.example/a?id=1");
        assert!(!x.changed);
        assert_eq!(x.url.as_str(), "https://plain.example/a?id=1");
    }

    #[test]
    fn a_known_wrapper_is_unwrapped() {
        let x =
            c("https://www.google.com/url?q=https%3A%2F%2Fdest.example%2Fp%3Futm_source%3Dg&sa=U");
        assert_eq!(x.url.as_str(), "https://dest.example/p");
        assert!(x.changed);
    }

    #[test]
    fn an_exception_is_kept_and_a_tracker_marked() {
        let x = c("https://mail.google.com/mail/u/0/?ved=1");
        assert_eq!(x.url.as_str(), "https://mail.google.com/mail/u/0/?ved=1");
        assert!(c("https://pagead2.googlesyndication.com/pagead/x").blocked);
    }

    #[test]
    fn percent_decoding_is_lenient() {
        assert_eq!(percent_decode("a%2Fb%zz%"), "a/b%zz%");
        assert_eq!(percent_decode("%E2%9C%93"), "✓");
    }
}
