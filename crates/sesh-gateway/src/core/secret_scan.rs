//! gitleaks's rules (specs/108 FR-031, research R6): the one module that
//! reads them.
//!
//! `secret_scan/gitleaks.toml` is gitleaks's default rule set
//! (<https://github.com/gitleaks/gitleaks>, v8.30.1, `config/gitleaks.toml`),
//! kept as it is under its own licence, MIT (`secret_scan/LICENSE`). It is
//! data: each rule is a regular expression, the words one of which a text
//! must hold before the expression is tried, the least entropy its value
//! must have, and what makes a match no secret after all (allowlists).
//! Nothing reaches gitleaks itself, and updating the file is a reviewed
//! change to this repository.
//!
//! What a scan finds is the rule's id and where the value is; the value
//! itself is never logged, audited, shown or returned by anything here
//! but [`redact`], which takes it out.

use regex_automata::meta::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

const DATA: &str = include_str!("secret_scan/gitleaks.toml");

#[derive(Deserialize)]
struct File {
    allowlist: Option<RawAllow>,
    #[serde(default)]
    rules: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRule {
    id: String,
    regex: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    entropy: Option<f64>,
    secret_group: Option<usize>,
    #[serde(default)]
    allowlists: Vec<RawAllow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAllow {
    condition: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
    regex_target: Option<String>,
    #[serde(default)]
    regexes: Vec<String>,
    #[serde(default)]
    stopwords: Vec<String>,
}

/// What an allowlist's expressions are tried on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Secret,
    Match,
    Line,
}

/// What makes a match no secret after all.
struct Allow {
    /// Every criterion it names must hold, not any one.
    all: bool,
    /// It names files by their path: a text has none, so such a
    /// criterion never holds here.
    paths: bool,
    target: Target,
    regexes: Vec<Regex>,
    stopwords: Vec<String>,
}

/// One rule; its expression compiled the first time a text holds one of
/// its words.
struct Rule {
    id: &'static str,
    source: String,
    regex: std::sync::OnceLock<Option<Regex>>,
    keywords: Vec<String>,
    entropy: Option<f64>,
    group: Option<usize>,
    allows: Vec<Allow>,
}

struct Rules {
    rules: Vec<Rule>,
    global: Option<Allow>,
}

/// A Go expression in Rust's syntax: Go reads a `{` that starts no
/// repetition (`{{`, `{name}`) as itself; Rust needs it escaped.
fn from_go(p: &str) -> String {
    let b = p.as_bytes();
    let mut out = String::with_capacity(p.len() + 8);
    let (mut i, mut class, mut open) = (0, false, false);
    while i < b.len() {
        let c = b[i];
        match c {
            b'\\' => {
                let n = p[i..].chars().nth(1).map_or(1, |c| c.len_utf8() + 1);
                out.push_str(&p[i..i + n]);
                i += n;
                continue;
            }
            b'[' if !class => class = true,
            b']' if class => class = false,
            b'{' if !class => {
                let rest = &p[i + 1..];
                let close = rest.find('}');
                let ok = close.is_some_and(|e| {
                    let inner = &rest[..e];
                    let mut parts = inner.splitn(2, ',');
                    let first = parts.next().unwrap_or("");
                    !first.is_empty()
                        && first.bytes().all(|b| b.is_ascii_digit())
                        && parts
                            .next()
                            .is_none_or(|m| m.bytes().all(|b| b.is_ascii_digit()))
                });
                if ok {
                    open = true;
                } else {
                    out.push_str("\\{");
                    i += 1;
                    continue;
                }
            }
            b'}' if !class => {
                if open {
                    open = false;
                } else {
                    out.push_str("\\}");
                    i += 1;
                    continue;
                }
            }
            _ => {}
        }
        let n = p[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&p[i..i + n]);
        i += n;
    }
    out
}

fn compile(p: &str) -> Result<Regex, String> {
    let p = &from_go(p);
    Regex::builder()
        .configure(Regex::config().nfa_size_limit(Some(64 << 20)))
        .build(p)
        .map_err(|e| format!("{p}: {e}"))
}

fn allow(a: RawAllow) -> Result<Allow, String> {
    Ok(Allow {
        all: a.condition.as_deref() == Some("AND"),
        paths: !a.paths.is_empty(),
        target: match a.regex_target.as_deref() {
            Some("match") => Target::Match,
            Some("line") => Target::Line,
            _ => Target::Secret,
        },
        regexes: a
            .regexes
            .iter()
            .map(|r| compile(r))
            .collect::<Result<_, _>>()?,
        stopwords: a.stopwords.iter().map(|s| s.to_lowercase()).collect(),
    })
}

fn parse(data: &str) -> Result<Rules, String> {
    let f: File = toml::from_str(data).map_err(|e| e.to_string())?;
    let mut rules = vec![];
    for r in f.rules {
        // A rule on a file's path alone has nothing to find in a text.
        let Some(regex) = r.regex else { continue };
        rules.push(Rule {
            id: Box::leak(r.id.into_boxed_str()),
            source: regex,
            regex: std::sync::OnceLock::new(),
            keywords: r.keywords.iter().map(|k| k.to_lowercase()).collect(),
            entropy: r.entropy,
            group: r.secret_group,
            allows: r
                .allowlists
                .into_iter()
                .map(allow)
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(Rules {
        rules,
        global: f.allowlist.map(allow).transpose()?,
    })
}

/// The rules, compiled once. A file that doesn't compile is a build error
/// in effect: a test compiles every rule.
static RULES: LazyLock<Rules> = LazyLock::new(|| {
    parse(DATA).unwrap_or(Rules {
        rules: vec![],
        global: None,
    })
});

/// Shannon entropy of a value, in bits a character, as gitleaks counts it.
fn entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts = [0usize; 256];
    for b in s.bytes() {
        counts[b as usize] += 1;
    }
    let n = s.len() as f64;
    counts
        .iter()
        .filter(|c| **c > 0)
        .map(|c| {
            let p = *c as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// The line of `text` that holds `start..end`.
fn line_of(text: &str, start: usize, end: usize) -> &str {
    let from = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let to = text[end..].find('\n').map_or(text.len(), |i| end + i);
    &text[from..to]
}

impl Allow {
    /// Whether this allowlist lets a match go.
    fn lets(&self, secret: &str, whole: &str, line: &str) -> bool {
        let tried = match self.target {
            Target::Secret => secret,
            Target::Match => whole,
            Target::Line => line,
        };
        let lower = secret.to_lowercase();
        let mut held = vec![];
        if self.paths {
            held.push(false);
        }
        if !self.regexes.is_empty() {
            held.push(self.regexes.iter().any(|r| r.is_match(tried)));
        }
        if !self.stopwords.is_empty() {
            held.push(self.stopwords.iter().any(|s| lower.contains(s.as_str())));
        }
        if held.is_empty() {
            return false;
        }
        if self.all {
            held.iter().all(|h| *h)
        } else {
            held.iter().any(|h| *h)
        }
    }
}

/// One value that looks like a secret: its rule and where it is. Never
/// the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The rule's id, as gitleaks names it (`github-pat`).
    pub rule: &'static str,
    pub start: usize,
    pub end: usize,
}

/// Every value in `text` that looks like a key, a token or a password,
/// in order, none overlapping.
pub fn scan(text: &str) -> Vec<Found> {
    let rules = &*RULES;
    let lower = text.to_lowercase();
    let mut out: Vec<Found> = vec![];
    for r in &rules.rules {
        if !r.keywords.is_empty() && !r.keywords.iter().any(|k| lower.contains(k.as_str())) {
            continue;
        }
        // A rule that doesn't compile finds nothing; a test compiles them all.
        let Some(regex) = r.regex.get_or_init(|| compile(&r.source).ok()) else {
            continue;
        };
        let mut caps = regex.create_captures();
        let mut at = 0;
        while at <= text.len() {
            let input = regex_automata::Input::new(text).range(at..);
            regex.search_captures(&input, &mut caps);
            let Some(m) = caps.get_match() else { break };
            at = if m.end() > m.start() {
                m.end()
            } else {
                m.end() + 1
            };
            let pick = match r.group {
                Some(g) if g > 0 => caps.get_group(g),
                _ => {
                    (1..caps.group_len()).find_map(|g| caps.get_group(g).filter(|s| !s.is_empty()))
                }
            };
            let span = pick.unwrap_or(m.span());
            let (Some(secret), Some(whole)) = (text.get(span.range()), text.get(m.range())) else {
                continue;
            };
            if secret.is_empty() {
                continue;
            }
            if let Some(e) = r.entropy {
                if entropy(secret) < e {
                    continue;
                }
                // gitleaks's own check: a generic value holds a digit.
                if r.id.starts_with("generic") && !secret.bytes().any(|b| b.is_ascii_digit()) {
                    continue;
                }
            }
            let line = line_of(text, m.start(), m.end());
            if rules
                .global
                .as_ref()
                .is_some_and(|g| g.lets(secret, whole, line))
                || r.allows.iter().any(|a| a.lets(secret, whole, line))
            {
                continue;
            }
            out.push(Found {
                rule: r.id,
                start: span.start,
                end: span.end,
            });
        }
    }
    // At one place, the widest value, and a named kind before a generic one.
    out.sort_by_key(|f| {
        (
            f.start,
            std::cmp::Reverse(f.end),
            f.rule.starts_with("generic"),
        )
    });
    let mut kept: Vec<Found> = vec![];
    for f in out {
        if kept.last().is_some_and(|k| f.start < k.end) {
            continue;
        }
        kept.push(f);
    }
    kept
}

/// What kind of value a rule finds, in plain words: its id's words
/// (`github-pat` → "github pat").
pub fn kind(rule: &str) -> String {
    rule.replace(['-', '_'], " ")
}

/// The kinds of value in `text`, each once, in the order they come.
pub fn kinds(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in scan(text) {
        let k = kind(f.rule);
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// `text` with each value that looks like a secret replaced by a note of
/// its kind.
pub fn redact(text: &str) -> String {
    let found = scan(text);
    if found.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for f in found {
        out.push_str(&text[at..f.start]);
        out.push_str(&format!("[withheld: {}]", kind(f.rule)));
        at = f.end;
    }
    out.push_str(&text[at..]);
    out
}

/// `text` with each value that looks like a secret taken out, a note of
/// its kind in its place (`[in secrets: github pat]`), and the values
/// taken, in order, each as a [`SecretValue`](super::seams::secrets::SecretValue):
/// for the person's own move of them into secrets, never shown.
pub fn take_out(text: &str) -> (String, Vec<super::seams::secrets::SecretValue>) {
    let found = scan(text);
    let mut out = String::with_capacity(text.len());
    let mut values = vec![];
    let mut at = 0;
    for f in found {
        out.push_str(&text[at..f.start]);
        out.push_str(&format!("[in secrets: {}]", kind(f.rule)));
        values.push(super::seams::secrets::SecretValue::new(
            text[f.start..f.end].to_string(),
        ));
        at = f.end;
    }
    out.push_str(&text[at..]);
    (out, values)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A value shaped like a GitHub token, made here and never written
    /// down whole: no real key is in this repository.
    pub(crate) fn github_token() -> String {
        let pool = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let pool: Vec<char> = pool.chars().collect();
        let tail: String = (0..36).map(|i| pool[(i * 37 + 11) % 62]).collect();
        format!("gh{}_{tail}", "p")
    }

    #[test]
    fn every_rule_compiles() {
        let r = parse(DATA).unwrap();
        assert!(r.rules.len() > 200, "{}", r.rules.len());
        for rule in &r.rules {
            compile(&rule.source).unwrap();
        }
        assert!(r.global.is_some());
    }

    #[test]
    fn a_token_is_found_by_kind_and_never_returned() {
        let t = github_token();
        let text = format!("Notes for the deploy.\nexport TOKEN={t}\nThat's all.\n");
        let found = scan(&text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(&text[found[0].start..found[0].end], t);
        assert_eq!(kinds(&text), ["github pat"]);
        let r = redact(&text);
        assert!(!r.contains(&t));
        assert!(r.contains("export TOKEN=[withheld: github pat]\n"), "{r}");
    }

    #[test]
    fn a_value_taken_out_leaves_its_kind_and_finds_nothing_after() {
        let t = github_token();
        let (out, values) = take_out(&format!("TOKEN={t}\n"));
        assert_eq!(out, "TOKEN=[in secrets: github pat]\n");
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].expose(), t);
        assert!(scan(&out).is_empty());
    }

    #[test]
    fn ordinary_text_finds_nothing() {
        for t in [
            "The bins go out on Tuesday evenings.",
            "password: see the card in the kitchen drawer",
            "My key is under the blue flowerpot.",
            "AKIAIOSFODNN7EXAMPLE is the example key in the docs.",
        ] {
            assert!(scan(t).is_empty(), "{t}: {:?}", scan(t));
        }
    }

    #[test]
    fn a_go_brace_that_starts_no_repetition_is_escaped() {
        assert_eq!(from_go("a{2,3}b{4}"), "a{2,3}b{4}");
        assert_eq!(from_go("\\${{[^}]+}}"), "\\$\\{\\{[^}]+\\}\\}");
        assert_eq!(from_go("[{]x{,"), "[{]x\\{,");
    }

    #[test]
    fn entropy_counts_bits_a_character() {
        assert_eq!(entropy("aaaa"), 0.0);
        assert!((entropy("ab") - 1.0).abs() < 1e-9);
    }
}
