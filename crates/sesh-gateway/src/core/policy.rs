//! Standing rules (specs/037 contract §3, §4 step 4; ADR 0043 d5, d29).
//!
//! A change declares the fields a standing rule matches on
//! ([`ScopeField`]); a person's rules (always allow, always deny) decide
//! an agent's call of it that would otherwise ask. This module holds the
//! matching and the rule store. The rules:
//!
//! - Only a call that would ask reaches the rules ([`decide`]); a matching
//!   deny beats any allow, then the most specific allow; with no match,
//!   or when the rules can't be read, it asks. A change that offers no
//!   standing rule never takes one, whatever is stored.
//! - A rule covers a call only if every value the call has for every
//!   field matches one of the rule's values: a host exactly, or `*.host`
//!   for it and its subdomains; a mail address whole, in lowercase, never
//!   by its domain (specs/041). A value that doesn't parse matches
//!   nothing.
//! - Rules are written only by the kernel, for a person or the operator
//!   (never an agent's call); they are never changed but to be revoked
//!   or to note when one last matched, which the table's grants enforce.
//! - A rule may be bound to one goal or schedule (`run_source`,
//!   specs/092): it decides only calls made in that one's runs, so it
//!   does nothing once that ends, and it lapses as any rule does.

use super::data::{self, AgentRef, Error, FromRow, Row, Rows};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// How a scope field's values are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A host, or `*.host` in a rule (the host or any subdomain).
    Host,
    /// The string as it is.
    Exact,
    /// One mail address, compared whole and in lowercase. Nothing wider
    /// is ever offered or taken: no domain, no pattern (specs/041).
    Address,
}

/// Where a call's value for a field comes from: always its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The host of the URL in this argument.
    UrlHost(&'static str),
    /// This argument, a bare host (a site name).
    ArgHost(&'static str),
    /// This argument, as it is.
    Arg(&'static str),
    /// Every string in these arguments, each a list (a message's
    /// recipients: to, cc and bcc). A list that is missing gives none;
    /// anything in one that isn't a string, or an argument that isn't a
    /// list, is a value that doesn't parse.
    Lists(&'static [&'static str]),
}

/// One field a standing rule matches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeField {
    pub name: &'static str,
    pub kind: Kind,
    pub source: Source,
}

/// A call's or a rule's values: field name → normalized values.
pub type Scope = BTreeMap<String, Vec<String>>;

/// A value as matching compares it, or `None` when it isn't one.
pub fn normalize(kind: Kind, v: &str) -> Option<String> {
    let v = v.trim();
    match kind {
        Kind::Host => {
            let h = v.trim_end_matches('.').to_ascii_lowercase();
            let ok = !h.is_empty()
                && h.len() <= 253
                && h.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == ':');
            ok.then_some(h)
        }
        Kind::Exact => (!v.is_empty()).then(|| v.to_string()),
        Kind::Address => address(v),
    }
}

/// One plain mail address in lowercase: a local part and a host, in
/// ASCII, with no display name, comment, quote or space. Stricter than
/// what mail allows: what isn't plainly one address matches no rule.
pub fn address(v: &str) -> Option<String> {
    let (local, host) = v.split_once('@')?;
    let local_ok = (1..=64).contains(&local.len())
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+/=?^_`{|}~.-".contains(c));
    let host_ok = v.len() <= 254
        && host.contains('.')
        && host.split('.').all(|l| {
            (1..=63).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    (local_ok && host_ok).then(|| v.to_ascii_lowercase())
}

/// A rule's value, valid for its kind: a host or `*.host`; any string.
pub fn rule_value(kind: Kind, v: &str) -> Option<String> {
    let v = v.trim();
    match kind {
        Kind::Host => match v.strip_prefix("*.") {
            Some(h) => normalize(Kind::Host, h)
                .filter(|h| widenable(h))
                .map(|h| format!("*.{h}")),
            None => normalize(Kind::Host, v),
        },
        Kind::Exact | Kind::Address => normalize(kind, v),
    }
}

/// Whether one call value matches one rule value.
pub fn value_matches(kind: Kind, rule: &str, value: &str) -> bool {
    match kind {
        Kind::Host => match rule.strip_prefix("*.") {
            Some(h) => value == h || value.strip_suffix(h).is_some_and(|p| p.ends_with('.')),
            None => value == rule,
        },
        Kind::Exact | Kind::Address => value == rule,
    }
}

/// The mark a value that doesn't parse carries: it matches no rule.
const UNPARSED: char = '\u{0}';

/// The call's values for each of `fields`.
pub fn scope_of(fields: &[ScopeField], args: &Value) -> Scope {
    let mut out = Scope::new();
    for f in fields {
        let raw: Vec<String> = match f.source {
            Source::UrlHost(n) => args[n]
                .as_str()
                .map(|u| {
                    url::Url::parse(u)
                        .ok()
                        .and_then(|u| u.host_str().map(String::from))
                        .unwrap_or_else(|| format!("{UNPARSED}{u}"))
                })
                .into_iter()
                .collect(),
            Source::ArgHost(n) | Source::Arg(n) => {
                args[n].as_str().map(String::from).into_iter().collect()
            }
            Source::Lists(names) => names
                .iter()
                .flat_map(|n| match &args[*n] {
                    Value::Null => vec![],
                    Value::Array(xs) => xs
                        .iter()
                        .map(|x| match x.as_str() {
                            Some(s) => s.to_string(),
                            None => format!("{UNPARSED}{x}"),
                        })
                        .collect(),
                    other => vec![format!("{UNPARSED}{other}")],
                })
                .collect(),
        };
        let mut vals: Vec<String> = raw
            .iter()
            .map(|v| {
                if v.starts_with(UNPARSED) {
                    v.clone()
                } else {
                    normalize(f.kind, v).unwrap_or_else(|| format!("{UNPARSED}{v}"))
                }
            })
            .collect();
        vals.sort();
        vals.dedup();
        out.insert(f.name.to_string(), vals);
    }
    out
}

/// Whether a rule's scope covers a call's: for every field, every call
/// value matches one of the rule's values. A call with no value for a
/// field, or one that didn't parse, is never covered.
pub fn covers(fields: &[ScopeField], rule: &Scope, call: &Scope) -> bool {
    fields.iter().all(|f| {
        let want = call.get(f.name).map(Vec::as_slice).unwrap_or(&[]);
        let have = rule.get(f.name).map(Vec::as_slice).unwrap_or(&[]);
        !want.is_empty()
            && want.iter().all(|v| {
                !v.starts_with(UNPARSED) && have.iter().any(|r| value_matches(f.kind, r, v))
            })
    })
}

/// How broad a rule is, for naming the most specific of several matches.
fn breadth(rule: &Scope) -> usize {
    rule.values()
        .flatten()
        .filter(|v| v.starts_with("*."))
        .count()
}

/// Whether a rule may cover `host` and every name under it: only a name
/// below a public suffix, by the public-suffix list built into the
/// gateway, and never an address. `*.github.io` or `*.co.uk` would cover
/// every stranger's site there (threat model F21); a name the list
/// doesn't know ends in its last label, as browsers take it.
fn widenable(host: &str) -> bool {
    host.contains('.')
        && host.parse::<std::net::Ipv4Addr>().is_err()
        && psl::suffix_str(host).is_some_and(|s| s.len() < host.len())
}

/// The widenings offered for a call value: for a host, its own `*.`
/// (without `www.`), never a public suffix's or an address's.
pub fn widenings(kind: Kind, value: &str) -> Vec<String> {
    match kind {
        Kind::Host => {
            let base = value.strip_prefix("www.").unwrap_or(value);
            if widenable(base) {
                vec![format!("*.{base}")]
            } else {
                vec![]
            }
        }
        Kind::Exact | Kind::Address => vec![],
    }
}

/// What an ask offers for a standing rule: its narrowest scope (the call
/// itself) and the widest each field may go. `None` when the change offers
/// no standing rule or a value didn't parse.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub narrow: Scope,
    pub wide: Scope,
}

pub fn offer(fields: &[ScopeField], standing: bool, call: &Scope) -> Option<Offer> {
    if !standing
        || fields.is_empty()
        || call.values().any(Vec::is_empty)
        || call.values().flatten().any(|v| v.starts_with(UNPARSED))
    {
        return None;
    }
    let mut wide = Scope::new();
    for f in fields {
        let vals = call.get(f.name).cloned().unwrap_or_default();
        let mut w: Vec<String> = vals
            .iter()
            .flat_map(|v| {
                let ws = widenings(f.kind, v);
                if ws.is_empty() { vec![v.clone()] } else { ws }
            })
            .collect();
        w.sort();
        w.dedup();
        wide.insert(f.name.to_string(), w);
    }
    Some(Offer {
        narrow: call.clone(),
        wide,
    })
}

/// The scope a person chose when answering an ask: only the action's
/// fields, each value the call's own or one of its offered widenings, and
/// covering the call.
pub fn chosen_from_answer(
    fields: &[ScopeField],
    call: &Scope,
    chosen: &Value,
) -> Result<Scope, &'static str> {
    let obj = chosen.as_object().ok_or("the scope is not an object")?;
    if obj
        .keys()
        .any(|k| !fields.iter().any(|f| f.name == k.as_str()))
    {
        return Err("the scope names a field this action doesn't have");
    }
    let offered = |f: &ScopeField, v: &str| {
        call.get(f.name).is_some_and(|vals| {
            vals.iter()
                .any(|c| c == v || widenings(f.kind, c).iter().any(|w| w == v))
        })
    };
    let mut s = Scope::new();
    for f in fields {
        let vals: Vec<String> = obj
            .get(f.name)
            .and_then(Value::as_array)
            .ok_or("the scope is missing a field")?
            .iter()
            .map(|v| {
                v.as_str()
                    .and_then(|v| rule_value(f.kind, v))
                    .filter(|v| offered(f, v))
                    .ok_or("the scope widens a field beyond what was offered")
            })
            .collect::<Result<_, _>>()?;
        s.insert(f.name.to_string(), vals);
    }
    if !covers(fields, &s, call) {
        return Err("that scope doesn't cover this call");
    }
    Ok(s)
}

/// A scope the operator gave: the action's fields only, each value valid,
/// at least one value.
pub fn chosen_by_operator(fields: &[ScopeField], chosen: &Value) -> Result<Scope, &'static str> {
    let obj = chosen.as_object().ok_or("the scope is not an object")?;
    if obj
        .keys()
        .any(|k| !fields.iter().any(|f| f.name == k.as_str()))
    {
        return Err("the scope names a field this action doesn't have");
    }
    let mut s = Scope::new();
    for f in fields {
        let vals = match obj.get(f.name) {
            None => vec![],
            Some(v) => v
                .as_array()
                .ok_or("each scope field is a list")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .and_then(|v| rule_value(f.kind, v))
                        .ok_or("a scope value is not valid for its field")
                })
                .collect::<Result<_, _>>()?,
        };
        s.insert(f.name.to_string(), vals);
    }
    if s.values().any(Vec::is_empty) {
        return Err("a rule names at least one value for each field");
    }
    Ok(s)
}

// ---------------------------------------------------------------------------
// The rule store

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Allow,
    Deny,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Allow => "allow",
            Effect::Deny => "deny",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow" => Some(Effect::Allow),
            "deny" => Some(Effect::Deny),
            _ => None,
        }
    }
}

/// Who made a rule: only these two can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MadeBy {
    Person,
    Operator,
}

impl MadeBy {
    fn as_str(self) -> &'static str {
        match self {
            MadeBy::Person => "person",
            MadeBy::Operator => "operator",
        }
    }
}

/// One standing rule. Immutable once made, but for its revocation and
/// when it last matched.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub id: String,
    pub owner: String,
    /// `None`: all the owner's agents.
    pub agent: Option<String>,
    /// `<feature>.<action>`.
    pub action: String,
    pub scope: Scope,
    pub effect: Effect,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub created_by: String,
    pub revoked_at: Option<i64>,
    pub last_matched_at: Option<i64>,
    pub version: i64,
    /// The one goal or schedule whose runs it decides (`goal:<id>`,
    /// `schedule:<id>`); `None`: every chat and run.
    pub run_source: Option<String>,
}

impl Rule {
    pub fn active(&self, now: i64) -> bool {
        self.revoked_at.is_none() && self.expires_at.is_none_or(|e| e > now)
    }

    /// Whether it decides a call made in a run of `source` (`None`: a
    /// chat's, or no run's): an unbound rule everywhere, a bound one only
    /// in its own goal's or schedule's runs.
    pub fn binds(&self, source: Option<&str>) -> bool {
        match &self.run_source {
            None => true,
            Some(s) => source == Some(s.as_str()),
        }
    }

    /// The audit's summary of a rule: its effect, its action and how many
    /// values each field names; never a value.
    pub fn summary(&self) -> Value {
        json!({
            "rule": self.id,
            "version": self.version,
            "effect": self.effect.as_str(),
            "for": self.action,
            "all_agents": self.agent.is_none(),
            "values": self.scope.iter().map(|(k, v)| (k.clone(), json!(v.len()))).collect::<serde_json::Map<_, _>>(),
            "expires": self.expires_at.is_some(),
            "bound": self.run_source.is_some(),
        })
    }
}

impl FromRow for Rule {
    fn from_row(r: &Row) -> Result<Self, Error> {
        let scope: String = data::col(r, "scope")?;
        let effect: String = data::col(r, "effect")?;
        Ok(Rule {
            id: data::col(r, "id")?,
            owner: data::col(r, "owner")?,
            agent: data::agent_col_opt(r, "agent")?,
            action: data::col(r, "action")?,
            // An unreadable scope names nothing, so it covers nothing.
            scope: serde_json::from_str(&scope).unwrap_or_default(),
            // An unreadable effect denies.
            effect: Effect::parse(&effect).unwrap_or(Effect::Deny),
            expires_at: data::col(r, "expires_at")?,
            created_at: data::col(r, "created_at")?,
            created_by: data::col(r, "created_by")?,
            revoked_at: data::col(r, "revoked_at")?,
            last_matched_at: data::col(r, "last_matched_at")?,
            version: data::col(r, "version")?,
            run_source: data::col(r, "run_source")?,
        })
    }
}

/// A rule's columns as [`Rule::from_row`] reads them.
const RULE_COLS: &str = "id, owner, agent, action, scope::text AS scope, effect, expires_at, \
     created_at, created_by, revoked_at, last_matched_at, version, run_source";

/// A new rule, before it is stored.
pub(in crate::core) struct NewRule<'a> {
    pub agent: Option<&'a str>,
    pub action: &'a str,
    pub scope: &'a Scope,
    pub effect: Effect,
    pub expires_at: Option<i64>,
    pub made_by: MadeBy,
    /// The goal or schedule it is bound to, if any ([`run_source`]).
    pub run_source: Option<&'a str>,
}

/// How a run's source names a bound rule: `goal:<id>` or
/// `schedule:<id>`, the id as the source keeps it.
pub fn run_source(kind: &str, id: &str) -> Option<String> {
    let ok = crate::core::runs::Background::parse(kind).is_some()
        && id.len() == 32
        && id
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    ok.then(|| format!("{kind}:{id}"))
}

/// How long a rule lasts when none is chosen: 90 days (threat model
/// F21). A rule is never kept for good.
pub const DEFAULT_RULE_SECS: i64 = 90 * 86_400;

pub(in crate::core) fn new_rule_id() -> String {
    format!(
        "r{}",
        sesh_core::util::random_hex(8).expect("OS random source")
    )
}

/// Stores a rule for the transaction's owner, to lapse when chosen or
/// after [`DEFAULT_RULE_SECS`]; it comes back with its version.
pub(in crate::core) async fn insert(
    rows: &Rows<'_>,
    owner: &str,
    r: &NewRule<'_>,
    now: i64,
) -> Result<Rule, Error> {
    let id = new_rule_id();
    let scope = serde_json::to_string(r.scope).unwrap_or_default();
    let expires_at = Some(r.expires_at.unwrap_or(now + DEFAULT_RULE_SECS));
    let row = rows
        .query_one(
            &format!(
                "INSERT INTO standing_rules (id, owner, agent, action, scope, effect, expires_at, created_at, created_by, run_source)
                 VALUES ($1, $2, $3, $4, $5::text::jsonb, $6, $7, $8, $9, $10) RETURNING {RULE_COLS}"
            ),
        &[
            &id,
            &owner,
            &r.agent.map(AgentRef),
            &r.action,
            &scope,
            &r.effect.as_str(),
            &expires_at,
            &now,
            &r.made_by.as_str(),
            &r.run_source,
        ],
        )
        .await?;
    Rule::from_row(&row)
}

/// The owner's rules, newest first; only active ones unless `all`.
pub(in crate::core) async fn list(
    rows: &Rows<'_>,
    all: bool,
    now: i64,
) -> Result<Vec<Rule>, Error> {
    let mut rules: Vec<Rule> = rows
        .all(
            &format!("SELECT {RULE_COLS} FROM standing_rules ORDER BY version DESC"),
            &[],
        )
        .await?;
    if !all {
        rules.retain(|r| r.active(now));
    }
    Ok(rules)
}

/// Revokes one of the owner's rules; `false` when it has none of that id.
/// Revoking twice is fine and keeps the first time.
pub(in crate::core) async fn revoke(rows: &Rows<'_>, id: &str, now: i64) -> Result<bool, Error> {
    Ok(rows
        .execute(
            "UPDATE standing_rules SET revoked_at = COALESCE(revoked_at, $2) WHERE id = $1",
            &[&id, &now],
        )
        .await?
        == 1)
}

/// What the rules say about a call that would ask.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Allow(Rule),
    Deny(Rule),
    Ask,
}

/// The decision for one call that would ask: only the transaction's
/// owner's rules for this agent or all their agents, unbound or bound to
/// the calling run's goal or schedule (`source`), and only for an action
/// that offers standing rules. If the rules can't be read, ask.
#[allow(clippy::too_many_arguments)]
pub(in crate::core) async fn decide(
    rows: &Rows<'_>,
    agent: &str,
    action: &str,
    fields: &[ScopeField],
    standing: bool,
    call: &Scope,
    source: Option<&str>,
    now: i64,
) -> Decision {
    if !standing {
        return Decision::Ask;
    }
    let Ok(found) = list(rows, false, now).await else {
        return Decision::Ask;
    };
    let mut matching: Vec<Rule> = found
        .into_iter()
        .filter(|r| r.action == action && r.agent.as_deref().is_none_or(|a| a == agent))
        .filter(|r| r.binds(source))
        .filter(|r| covers(fields, &r.scope, call))
        .collect();
    // The most specific first, then the newest.
    matching.sort_by(|a, b| {
        breadth(&a.scope)
            .cmp(&breadth(&b.scope))
            .then(b.version.cmp(&a.version))
    });
    let pick = matching
        .iter()
        .find(|r| r.effect == Effect::Deny)
        .or_else(|| matching.iter().find(|r| r.effect == Effect::Allow))
        .cloned();
    match pick {
        Some(r) => {
            // When it last matched; a failure doesn't change the decision.
            let _ = rows
                .execute(
                    "UPDATE standing_rules SET last_matched_at = $2 WHERE id = $1",
                    &[&r.id, &now],
                )
                .await;
            match r.effect {
                Effect::Deny => Decision::Deny(r),
                Effect::Allow => Decision::Allow(r),
            }
        }
        None => Decision::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: ScopeField = ScopeField {
        name: "site",
        kind: Kind::Host,
        source: Source::UrlHost("url"),
    };
    const FIELDS: &[ScopeField] = &[SITE];

    fn scope(vals: &[&str]) -> Scope {
        Scope::from([(
            "site".to_string(),
            vals.iter().map(|v| v.to_string()).collect(),
        )])
    }

    #[test]
    fn hosts_match_exactly_or_with_their_subdomains() {
        let k = Kind::Host;
        assert!(value_matches(k, "shop.example", "shop.example"));
        assert!(!value_matches(k, "shop.example", "www.shop.example"));
        assert!(value_matches(k, "*.shop.example", "shop.example"));
        assert!(value_matches(k, "*.shop.example", "www.shop.example"));
        // No suffix trick, no look-alike, no trailing domain.
        assert!(!value_matches(k, "*.shop.example", "evilshop.example"));
        assert!(!value_matches(k, "*.shop.example", "shop.example.evil.org"));
        assert_eq!(normalize(k, "Shop.Example."), Some("shop.example".into()));
        // A homograph doesn't normalize: it can never match.
        assert_eq!(normalize(k, "shоp.example"), None);
        assert_eq!(widenings(k, "www.shop.example"), vec!["*.shop.example"]);
        // Never a bare top-level wildcard.
        assert!(widenings(k, "localhost").is_empty());
        assert_eq!(rule_value(k, "*.org"), None);
        assert_eq!(rule_value(k, "*"), None);
        // Never a public suffix's subdomains, nor an address's
        // (threat model F21).
        for (call, offered) in [
            ("github.io", None),
            ("www.github.io", None),
            ("ana.github.io", Some("*.ana.github.io")),
            ("co.uk", None),
            ("shop.co.uk", Some("*.shop.co.uk")),
            ("blogspot.com", None),
            ("10.0.0.1", None),
        ] {
            assert_eq!(
                widenings(k, call),
                offered.map(String::from).into_iter().collect::<Vec<_>>(),
                "{call}"
            );
        }
        for wide in ["*.github.io", "*.co.uk", "*.blogspot.com", "*.10.0.0.1"] {
            assert_eq!(rule_value(k, wide), None, "{wide}");
        }
        assert_eq!(rule_value(k, "github.io"), Some("github.io".into()));
        assert_eq!(
            rule_value(k, "*.shop.example"),
            Some("*.shop.example".into())
        );
        assert_eq!(rule_value(Kind::Exact, " "), None);
    }

    #[test]
    fn a_call_is_covered_only_when_every_value_matches() {
        let call = scope_of(FIELDS, &json!({"url": "https://www.shop.example/basket"}));
        assert_eq!(call, scope(&["www.shop.example"]));
        assert!(covers(FIELDS, &scope(&["*.shop.example"]), &call));
        assert!(!covers(FIELDS, &scope(&["shop.example"]), &call));
        // No value, or one that doesn't parse, is never covered.
        let none = scope_of(FIELDS, &json!({}));
        assert!(!covers(FIELDS, &scope(&["*.shop.example"]), &none));
        let bad = scope_of(FIELDS, &json!({"url": "not a url"}));
        assert!(!covers(FIELDS, &scope(&["*.shop.example"]), &bad));
        let homograph = scope_of(FIELDS, &json!({"url": "https://xn--shp-ylc.example/"}));
        assert!(!covers(FIELDS, &scope(&["*.shop.example"]), &homograph));
    }

    #[test]
    fn an_answer_widens_only_as_offered_and_must_cover_the_call() {
        let call = scope_of(FIELDS, &json!({"url": "https://www.shop.example/"}));
        let o = offer(FIELDS, true, &call).unwrap();
        assert_eq!(o.wide["site"], vec!["*.shop.example"]);
        assert!(offer(FIELDS, false, &call).is_none(), "no standing rule");
        assert!(chosen_from_answer(FIELDS, &call, &json!({"site": ["*.shop.example"]})).is_ok());
        assert!(chosen_from_answer(FIELDS, &call, &json!({"site": ["www.shop.example"]})).is_ok());
        for (bad, why) in [
            (json!({"site": ["*.example"]}), "wider than offered"),
            (json!({"site": ["other.example"]}), "another host"),
            (json!({"site": []}), "doesn't cover"),
            (
                json!({"site": ["*.shop.example"], "x": ["y"]}),
                "an extra field",
            ),
            (json!({}), "no field"),
            (json!("site"), "not an object"),
        ] {
            assert!(chosen_from_answer(FIELDS, &call, &bad).is_err(), "{why}");
        }
        assert!(chosen_by_operator(FIELDS, &json!({"site": ["*.shop.example"]})).is_ok());
        for bad in [
            json!({"site": ["not a host"]}),
            json!({"site": []}),
            json!({"page": ["x.org"]}),
            json!({"site": "x.org"}),
        ] {
            assert!(chosen_by_operator(FIELDS, &bad).is_err(), "{bad}");
        }
    }

    const TO: &[ScopeField] = &[ScopeField {
        name: "recipient",
        kind: Kind::Address,
        source: Source::Lists(&["to", "cc", "bcc"]),
    }];

    fn people(vals: &[&str]) -> Scope {
        Scope::from([(
            "recipient".to_string(),
            vals.iter().map(|v| v.to_string()).collect(),
        )])
    }

    #[test]
    fn an_address_is_one_plain_address_compared_whole() {
        // specs/041 FR-001
        let k = Kind::Address;
        assert_eq!(
            normalize(k, " Mira.Holm+club@Harbour.Example "),
            Some("mira.holm+club@harbour.example".into())
        );
        for bad in [
            "",
            "mira",
            "@harbour.example",
            "mira@",
            "mira@localhost",
            "mira@harbour..example",
            "mira@-harbour.example",
            "Mira <mira@harbour.example>",
            "mira@harbour.example, eve@evil.example",
            "mira@harbour.example\neve@evil.example",
            "mira @harbour.example",
            "\"mira\"@harbour.example",
            "mira@harbour.example.",
            ".mira@harbour.example",
            "mi..ra@harbour.example",
            "mira@hаrbour.example",
        ] {
            assert_eq!(normalize(k, bad), None, "{bad:?}");
        }
        // A rule is an address too: never a domain, never a pattern.
        assert_eq!(rule_value(k, "*.harbour.example"), None);
        assert_eq!(rule_value(k, "harbour.example"), None);
        assert!(widenings(k, "mira@harbour.example").is_empty());
        assert!(value_matches(
            k,
            "mira@harbour.example",
            "mira@harbour.example"
        ));
        assert!(!value_matches(
            k,
            "mira@harbour.example",
            "mira@harbour.example.evil.org"
        ));
        // A star is a letter of an address like any other, never a pattern.
        assert!(!value_matches(
            k,
            "*@harbour.example",
            "mira@harbour.example"
        ));
    }

    #[test]
    fn a_send_is_covered_only_when_every_recipient_is_in_the_rule() {
        // specs/041 FR-001: to, cc and bcc are one set.
        let rule = people(&["mira@harbour.example", "sam@harbour.example"]);
        let call = |v: Value| scope_of(TO, &v);
        let one = call(json!({"to": ["Mira@Harbour.example"]}));
        assert_eq!(one, people(&["mira@harbour.example"]));
        assert!(covers(TO, &rule, &one));
        assert!(covers(
            TO,
            &rule,
            &call(json!({"to": ["mira@harbour.example"], "cc": ["sam@harbour.example"]}))
        ));
        for (uncovered, why) in [
            (
                json!({"to": ["mira@harbour.example"], "bcc": ["eve@evil.example"]}),
                "one more in bcc",
            ),
            (
                json!({"to": ["mira@harbour.example"], "cc": ["eve@evil.example"]}),
                "one more in cc",
            ),
            (json!({}), "nobody"),
            (json!({"to": []}), "nobody"),
            (
                json!({"to": ["mira@harbour.example, eve@evil.example"]}),
                "two in one",
            ),
            (json!({"to": "mira@harbour.example"}), "not a list"),
            (json!({"to": ["mira@harbour.example", 7]}), "not a string"),
            (
                json!({"to": ["mira@harbour.example"], "cc": {"x": "eve@evil.example"}}),
                "not a list",
            ),
        ] {
            assert!(!covers(TO, &rule, &call(uncovered)), "{why}");
        }
        // What is offered is the call's own recipients and nothing wider.
        let both = call(json!({"to": ["mira@harbour.example"], "cc": ["sam@harbour.example"]}));
        let o = offer(TO, true, &both).unwrap();
        assert_eq!(o.narrow, o.wide);
        assert_eq!(o.narrow, rule);
        assert!(offer(TO, true, &call(json!({"to": ["not an address"]}))).is_none());
        assert!(offer(TO, true, &call(json!({}))).is_none());
        assert!(chosen_from_answer(TO, &one, &json!({"recipient": ["eve@evil.example"]})).is_err());
        assert!(chosen_by_operator(TO, &json!({"recipient": ["harbour.example"]})).is_err());
        assert!(chosen_by_operator(TO, &json!({"recipient": ["mira@harbour.example"]})).is_ok());
    }
}
