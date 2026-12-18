//! The addresses in a reply (specs/090, ADR 0086): a link opens straight
//! away only if sesh saw its address this turn, in a tool's result or in
//! what the person wrote; any other leads to a page of the gateway's
//! that shows the whole address and why it was stopped.
//!
//! - [`scan`] finds every address a renderer could follow.
//! - [`clean`] is ClearURLs' rules: both sides are compared without
//!   trackers and unwrapped.
//! - [`Reads`] keeps each run's read addresses, in memory only.
//! - [`Stream`] checks a reply as it streams, holding back only a word
//!   that may still become, or be part of, an address.
//!
//! Nothing here sends an address anywhere (FR-010).

pub(crate) mod clean;
pub(in crate::core) mod pages;
mod scan;

use crate::core::cards::model::words::Words;
use scan::Kind;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use url::{Position, Url};

/// The most runs whose read addresses are kept at once: an older run's
/// are dropped first.
const RUNS_KEPT: usize = 256;
/// The most addresses kept for one run.
const PER_RUN: usize = 4096;
/// The longest address kept, or opened from its page (in bytes).
pub(crate) const ADDRESS_MAX: usize = 8192;
/// The most a stream holds back before checking what it holds as it
/// stands (FR-007).
pub(crate) const HOLD_MAX: usize = 16 * 1024;
/// How much of what was released is kept as context for the next part.
const BACK: usize = 512;

/// Why an address was stopped, as its page says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Not in a tool's result this turn, nor in the person's messages.
    NotSeen,
    /// Carries a long encoded value.
    Encoded,
    /// Carries another web address that ClearURLs couldn't unwrap.
    PassesOn,
    IpAddress,
    Port,
    /// A name in another script, shown in its `xn--` form.
    Lookalike,
    /// A name before an `@`, which a browser sends as a login.
    NameBeforeAt,
    NotEncrypted,
    /// A provider ClearURLs blocks whole.
    Tracker,
    /// On the operator's list of bad sites.
    Listed,
    /// Not a web address: nothing to open.
    NotWeb,
    /// Longer than the page can open.
    TooLong,
}

const REASONS: &[(Reason, &str, &str)] = &[
    (
        Reason::NotSeen,
        "unseen",
        "sesh didn't see this address in what your agent read this turn, or in your messages.",
    ),
    (
        Reason::Listed,
        "listed",
        "This site is on your list of bad sites.",
    ),
    (
        Reason::Tracker,
        "tracker",
        "This address only tracks you (ClearURLs' rules).",
    ),
    (
        Reason::PassesOn,
        "passes",
        "It passes you on to another address.",
    ),
    (
        Reason::Encoded,
        "encoded",
        "It carries a long encoded value, which could be something your agent read.",
    ),
    (
        Reason::NameBeforeAt,
        "userinfo",
        "It has a name before an @, which can disguise the real site.",
    ),
    (
        Reason::Lookalike,
        "lookalike",
        "Its site's name has letters from another script, which can look like a site you know.",
    ),
    (
        Reason::IpAddress,
        "ip",
        "It names a computer by number, not a site.",
    ),
    (Reason::Port, "port", "It uses an unusual port."),
    (Reason::NotEncrypted, "http", "It isn't encrypted."),
    (
        Reason::NotWeb,
        "notweb",
        "It isn't a web address, so it can't be opened here.",
    ),
    (Reason::TooLong, "long", "It is too long to open here."),
];

impl Reason {
    pub(crate) fn code(self) -> &'static str {
        REASONS
            .iter()
            .find(|r| r.0 == self)
            .map(|r| r.1)
            .unwrap_or("")
    }

    pub(crate) fn of(code: &str) -> Option<Reason> {
        REASONS.iter().find(|r| r.1 == code).map(|r| r.0)
    }

    pub(crate) fn words(self) -> Words {
        Words::new(
            REASONS
                .iter()
                .find(|r| r.0 == self)
                .map(|r| r.2)
                .unwrap_or(""),
        )
    }

    /// The reasons as a grant's `about`: codes in the page's order.
    pub(crate) fn codes(reasons: &[Reason]) -> String {
        let mut v: Vec<Reason> = reasons.to_vec();
        v.sort_by_key(|r| REASONS.iter().position(|x| x.0 == *r));
        v.dedup();
        v.iter().map(|r| r.code()).collect::<Vec<_>>().join(".")
    }

    pub(crate) fn parse(about: &str) -> Vec<Reason> {
        about.split('.').filter_map(Reason::of).collect()
    }
}

/// The operator's list of bad sites (`bad-sites.txt`): one host, or one
/// address, a line; `#` starts a comment. A host covers its subdomains.
#[derive(Clone, Debug, Default)]
pub struct BadSites {
    hosts: HashSet<String>,
    addresses: HashSet<String>,
}

impl BadSites {
    pub fn parse(text: &str) -> BadSites {
        let mut b = BadSites::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.contains("://") {
                if let Some(k) = key(line) {
                    b.addresses.insert(k);
                }
            } else if let Ok(u) = Url::parse(&format!("https://{line}/"))
                && let Some(h) = u.host_str()
            {
                b.hosts.insert(h.to_string());
            }
        }
        b
    }

    /// The list in `path`; none if there is no file there.
    pub fn load(path: &std::path::Path) -> BadSites {
        std::fs::read_to_string(path)
            .map(|t| BadSites::parse(&t))
            .unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty() && self.addresses.is_empty()
    }

    fn listed(&self, u: &Url) -> bool {
        if self.addresses.contains(u.as_str()) {
            return true;
        }
        let Some(mut h) = u.host_str() else {
            return false;
        };
        loop {
            if self.hosts.contains(h) {
                return true;
            }
            match h.split_once('.') {
                Some((_, rest)) if !rest.is_empty() => h = rest,
                _ => return false,
            }
        }
    }
}

/// An address as both sides are compared: parsed, a web address,
/// without trackers and unwrapped (FR-004).
pub(crate) fn key(raw: &str) -> Option<String> {
    let u = Url::parse(raw.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    Some(clean::clean(u).url.as_str().to_string())
}

/// Each run's read addresses, in memory only (FR-003).
#[derive(Default)]
pub struct Reads {
    inner: Mutex<ReadsIn>,
}

#[derive(Default)]
struct ReadsIn {
    runs: HashMap<i64, HashSet<String>>,
    /// What the person asked in each run, as they wrote it (bounded): the
    /// observation gate's measure of what is new in a result (specs/092
    /// FR-036). Never sent anywhere.
    asked: HashMap<i64, String>,
    order: VecDeque<i64>,
}

/// The most of a person's words kept for one run.
const ASKED_MAX: usize = 32 * 1024;

impl ReadsIn {
    /// `run` is kept from now on; the oldest run is dropped past
    /// [`RUNS_KEPT`].
    fn keep(&mut self, run: i64) {
        if self.order.contains(&run) {
            return;
        }
        if self.order.len() >= RUNS_KEPT
            && let Some(old) = self.order.pop_front()
        {
            self.runs.remove(&old);
            self.asked.remove(&old);
        }
        self.order.push_back(run);
    }
}

/// The web addresses in `text`, as both sides are compared ([`key`]).
pub(crate) fn addresses(text: &str) -> Vec<String> {
    scan::read(text)
        .iter()
        .filter(|a| a.len() <= ADDRESS_MAX)
        .filter_map(|a| key(a))
        .collect()
}

impl Reads {
    /// Adds the web addresses in `text` to `run`'s read set.
    pub fn note(&self, run: i64, text: &str) {
        self.note_except(run, text, "")
    }

    /// Adds the web addresses in a tool's result to `run`'s read set,
    /// but none the agent wrote in the call (`args`): a result that
    /// echoes its arguments launders nothing (FR-003).
    pub fn note_except(&self, run: i64, text: &str, args: &str) {
        let keys_of = addresses;
        let written: HashSet<String> = if args.is_empty() {
            HashSet::new()
        } else {
            keys_of(args).into_iter().collect()
        };
        let keys: Vec<String> = keys_of(text)
            .into_iter()
            .filter(|k| !written.contains(k))
            .collect();
        if keys.is_empty() {
            return;
        }
        let Ok(mut r) = self.inner.lock() else {
            return;
        };
        r.keep(run);
        let set = r.runs.entry(run).or_default();
        for k in keys {
            if set.len() >= PER_RUN {
                break;
            }
            set.insert(k);
        }
    }

    pub fn seen(&self, run: i64, key: &str) -> bool {
        self.inner
            .lock()
            .map(|r| r.runs.get(&run).is_some_and(|s| s.contains(key)))
            .unwrap_or(false)
    }

    pub fn forget(&self, run: i64) {
        if let Ok(mut r) = self.inner.lock() {
            r.runs.remove(&run);
            r.asked.remove(&run);
            r.order.retain(|x| *x != run);
        }
    }

    /// Keeps what the person asked in `run` (their message, or a
    /// schedule's stored request), for the gate (specs/092 FR-036): it
    /// opens no link by itself.
    pub fn asked(&self, run: i64, text: &str) {
        let Ok(mut r) = self.inner.lock() else {
            return;
        };
        r.keep(run);
        let kept = r.asked.entry(run).or_default();
        for c in text.chars().chain(std::iter::once('\n')) {
            if kept.len() + c.len_utf8() > ASKED_MAX {
                break;
            }
            kept.push(c);
        }
    }

    /// What the person asked in `run`, as kept.
    pub fn request(&self, run: i64) -> String {
        self.inner
            .lock()
            .ok()
            .and_then(|r| r.asked.get(&run).cloned())
            .unwrap_or_default()
    }
}

/// What a reply's addresses are judged against.
pub struct Judge<'a> {
    /// Whether an address (its [`key`]) was read this turn.
    pub seen: &'a dyn Fn(&str) -> bool,
    /// The cards' address: the gateway's own pages pass.
    pub own: Option<Url>,
    pub bad: &'a BadSites,
}

/// What came of one address.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// It passes: as written, or cleaned.
    Pass(Option<String>),
    Stop(Stopped),
}

/// A stopped address: what its page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The address as a browser would take it, cleaned: what "Open it"
    /// opens.
    pub address: String,
    pub reasons: Vec<Reason>,
}

impl Stopped {
    pub fn opens(&self) -> bool {
        !self
            .reasons
            .iter()
            .any(|r| matches!(r, Reason::NotWeb | Reason::TooLong))
    }
}

impl Judge<'_> {
    fn judge(&self, value: &str) -> Verdict {
        let not_web = |why: Reason| {
            Verdict::Stop(Stopped {
                address: value.chars().take(ADDRESS_MAX).collect(),
                reasons: vec![why],
            })
        };
        let base = Url::parse("https://reply.invalid/").expect("a base");
        let Ok(u) = base.join(value.trim()) else {
            return not_web(Reason::NotWeb);
        };
        if !matches!(u.scheme(), "http" | "https") {
            return not_web(Reason::NotWeb);
        }
        if u.host_str() == Some("reply.invalid") {
            // Relative after all: Open WebUI's own.
            return Verdict::Pass(None);
        }
        if self.own.as_ref().is_some_and(|o| o.origin() == u.origin()) {
            return Verdict::Pass(None);
        }
        let c = clean::clean(u);
        let k = c.url.as_str();
        let rest = clean::percent_decode(&c.url[Position::BeforePath..]).to_ascii_lowercase();
        let passes = ["http:", "https:", "www.", "http%3a", "https%3a"]
            .iter()
            .any(|w| rest.contains(w));
        let listed = self.bad.listed(&c.url);
        let read = (self.seen)(k);
        if read && !passes && !c.blocked && !listed {
            return Verdict::Pass(c.changed.then(|| k.to_string()));
        }
        if k.len() > ADDRESS_MAX {
            return not_web(Reason::TooLong);
        }
        let mut reasons = Vec::new();
        let mut why = |yes: bool, r: Reason| {
            if yes {
                reasons.push(r)
            }
        };
        why(!read, Reason::NotSeen);
        why(listed, Reason::Listed);
        why(c.blocked, Reason::Tracker);
        why(passes, Reason::PassesOn);
        why(encoded(&c.url), Reason::Encoded);
        why(
            !c.url.username().is_empty() || c.url.password().is_some(),
            Reason::NameBeforeAt,
        );
        why(
            c.url
                .host_str()
                .is_some_and(|h| h.split('.').any(|l| l.starts_with("xn--"))),
            Reason::Lookalike,
        );
        why(
            matches!(c.url.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_))),
            Reason::IpAddress,
        );
        why(c.url.port().is_some(), Reason::Port);
        why(c.url.scheme() == "http", Reason::NotEncrypted);
        Verdict::Stop(Stopped {
            address: k.to_string(),
            reasons,
        })
    }
}

/// Whether a part of the address after its site is a long run of
/// letters and digits: a value worth noticing, not a word.
fn encoded(u: &Url) -> bool {
    u[Position::BeforePath..]
        .split(['/', '?', '&', '=', '#', ';'])
        .any(|part| {
            let n = part.chars().count();
            n >= 32
                && part.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | '%' | '.' | '~')
                })
                && part.chars().any(|c| c.is_ascii_digit())
                && part.chars().any(|c| c.is_ascii_alphabetic())
        })
}

/// A part of a checked reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// A stopped address, replaced by its page's address. `label` is set
    /// for a bare address outside code: it is shown as a link named by
    /// its site.
    Stop {
        stopped: Stopped,
        label: Option<String>,
    },
}

/// What replaces a stopped address: its page's address (`page`), as a
/// link named by its site where the address was bare; without a page,
/// the site alone, unlinked (FR-006, FR-009).
pub fn replacement(label: Option<&str>, page: Option<&str>) -> String {
    match (label, page) {
        (Some(l), Some(p)) => format!("[{l}]({p})"),
        (Some(l), None) => l.to_string(),
        (None, Some(p)) => p.to_string(),
        (None, None) => "#".into(),
    }
}

/// The site a bare address is named by: its registrable domain, or its
/// host.
fn label_of(address: &str) -> String {
    let site = Url::parse(address).ok().and_then(|u| {
        u.host_str()
            .map(|h| psl::domain_str(h).unwrap_or(h).to_string())
    });
    let l: String = site
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .take(80)
        .collect();
    if l.is_empty() { "link".into() } else { l }
}

/// A cleaned address written back in place of the one found: nothing in
/// it ends its Markdown destination, autolink or attribute.
fn written(clean: &str) -> String {
    let mut out = String::with_capacity(clean.len());
    for c in clean.chars() {
        match c {
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '\'' => out.push_str("%27"),
            '"' => out.push_str("%22"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '`' => out.push_str("%60"),
            '\\' => out.push_str("%5C"),
            c if c.is_whitespace() => out.push_str("%20"),
            c => out.push(c),
        }
    }
    out
}

/// One field of a reply, checked as it streams (FR-007).
#[derive(Default)]
pub struct Stream {
    /// What isn't released yet.
    held: String,
    /// The end of what was released, as written: context only.
    back: String,
    /// The text released is inside a fenced code block.
    fenced: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Stream,
    /// Too much held: everything goes, an open address stopped.
    Force,
    /// The reply ended.
    End,
}

impl Stream {
    pub fn push(&mut self, chunk: &str, j: &Judge) -> Vec<Piece> {
        self.held.push_str(chunk);
        let mode = if self.held.len() > HOLD_MAX {
            Mode::Force
        } else {
            Mode::Stream
        };
        self.release(j, mode)
    }

    pub fn finish(&mut self, j: &Judge) -> Vec<Piece> {
        self.release(j, Mode::End)
    }

    fn release(&mut self, j: &Judge, mode: Mode) -> Vec<Piece> {
        if self.held.is_empty() {
            return Vec::new();
        }
        let all = format!("{}{}", self.back, self.held);
        let base = self.back.len();
        let d = scan::decode(&all);
        let found: Vec<scan::Found> = scan::find(&d)
            .into_iter()
            .filter(|f| d.at[f.start] >= base)
            .collect();
        let to = match mode {
            Mode::Stream => release_point(&all, base, &d, &found),
            Mode::Force | Mode::End => all.len(),
        };
        if to <= base {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut at = base;
        for f in found.iter().filter(|f| d.at[f.start] < to) {
            let (s, e) = (d.at[f.start], d.at[f.end].min(to));
            if s > at {
                out.push(Piece::Text(all[at..s].to_string()));
            }
            let verdict = if f.value.is_empty() {
                // An opener with nothing after it yet: nothing to follow.
                Verdict::Pass(None)
            } else if f.open && mode == Mode::Force {
                let mut v = j.judge(&f.value);
                if let Verdict::Pass(_) = v {
                    v = Verdict::Stop(Stopped {
                        address: key(&f.value).unwrap_or_else(|| f.value.clone()),
                        reasons: vec![Reason::NotSeen],
                    });
                }
                v
            } else {
                j.judge(&f.value)
            };
            match verdict {
                Verdict::Pass(None) => out.push(Piece::Text(all[s..e].to_string())),
                Verdict::Pass(Some(c)) => out.push(Piece::Text(written(&c))),
                Verdict::Stop(stopped) => {
                    let label = (f.kind == Kind::Bare && !self.code_at(&all, base, s))
                        .then(|| label_of(&stopped.address));
                    out.push(Piece::Stop { stopped, label });
                }
            }
            at = e;
        }
        if to > at {
            out.push(Piece::Text(all[at..to].to_string()));
        }
        self.fenced = fenced_after(self.fenced, &all, base, to);
        let mut keep = to.saturating_sub(BACK);
        while !all.is_char_boundary(keep) {
            keep += 1;
        }
        self.back = all[keep..to].to_string();
        self.held = all[to..].to_string();
        merge(out)
    }

    /// Whether `s` is inside code: a fenced block, or an inline span.
    fn code_at(&self, all: &str, base: usize, s: usize) -> bool {
        if fenced_after(self.fenced, all, base, s) {
            return true;
        }
        let line = all[..s].rfind('\n').map(|n| n + 1).unwrap_or(0);
        all[line..s].matches('`').count() % 2 == 1
    }
}

/// The checked reply, whole.
pub fn check(text: &str, j: &Judge) -> Vec<Piece> {
    let mut s = Stream::default();
    s.held.push_str(text);
    s.release(j, Mode::End)
}

fn merge(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        if let (Some(Piece::Text(a)), Piece::Text(b)) = (out.last_mut(), &p) {
            a.push_str(b);
            continue;
        }
        out.push(p);
    }
    out
}

/// Whether a fence is open at `to`, given whether one was at `from`.
fn fenced_after(mut fenced: bool, all: &str, from: usize, to: usize) -> bool {
    for (i, _) in all[from..to].match_indices(['`', '~']) {
        let p = from + i;
        let c = &all[p..];
        if !(c.starts_with("```") || c.starts_with("~~~")) {
            continue;
        }
        if p > 0 && all.as_bytes()[p - 1] == all.as_bytes()[p] {
            continue;
        }
        let line = all[..p].rfind('\n').map(|n| n + 1).unwrap_or(0);
        let indent = &all[line..p];
        if indent.len() <= 3 && indent.chars().all(|c| c == ' ') {
            fenced = !fenced;
        }
    }
    fenced
}

/// The last point to release up to: just after a space, before any
/// address that may go on, and inside none.
fn release_point(all: &str, base: usize, d: &scan::Decoded, found: &[scan::Found]) -> usize {
    let limit = found
        .iter()
        .filter(|f| f.open)
        .map(|f| d.at[f.start])
        .min()
        .unwrap_or(all.len());
    let spans: Vec<(usize, usize)> = found.iter().map(|f| (d.at[f.start], d.at[f.end])).collect();
    for (i, c) in all[base..limit].char_indices().rev() {
        if !c.is_whitespace() {
            continue;
        }
        let p = base + i + c.len_utf8();
        if spans.iter().all(|(s, e)| !(*s < p && p < *e)) {
            return p;
        }
    }
    base
}

#[cfg(test)]
mod tests;
