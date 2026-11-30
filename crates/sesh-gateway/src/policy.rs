//! The policy core (specs/015, ADR 0023): each connector declares a policy
//! row per action, and a person's standing rules (always allow, always
//! deny) decide a call that would otherwise ask them. This module holds
//! the rows' types, matching, the rule store and the one decision.
//!
//! Only a call that asks today reaches [`decide`]; a call that doesn't ask
//! is never touched, so with no rules every decision equals today's
//! (FR-003). Rules are made only by a person: on their approval page or
//! card, or by the operator through the admin API. No agent reaches them.

use anyhow::Result;
use serde_json::{Value, json};
use sesh_core::util::Locked;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// How a scope field's values are compared (research.md R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An address, or `@domain` in a rule.
    Address,
    /// A host, or `*.host` in a rule (the host or any subdomain).
    Host,
    /// The string as it is.
    Exact,
}

/// Where a call's values for a field come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Addresses in these arguments (each a string or a list of strings).
    Args(&'static [&'static str]),
    /// The host of the URL in this argument.
    UrlHost(&'static str),
    /// This argument, a bare host (a site name).
    ArgHost(&'static str),
    /// The host of the page element the call acts on (the approval's
    /// `target`, read by the connector).
    TargetHost,
    /// This argument, as it is.
    Arg(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeField {
    pub name: &'static str,
    pub kind: Kind,
    pub source: Source,
}

/// What happens with a call no rule decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Default {
    Allow,
    Ask,
    /// The connector's `asked()` decides per call (the browser's submit
    /// and first login).
    AskDynamic,
}

/// One action a connector declares (data-model.md, Policy row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub action: &'static str,
    pub methods: &'static [&'static str],
    pub scope: &'static [ScopeField],
    pub default: Default,
    /// Whether Always allow and Always deny are offered.
    pub standing: bool,
    /// For the later dry run: an allowed change that may run twice.
    pub repeat_safe: bool,
}

/// A read, or a change that never asks: allowed, no rules.
pub const fn allow(action: &'static str, methods: &'static [&'static str]) -> Policy {
    Policy {
        action,
        methods,
        scope: &[],
        default: Default::Allow,
        standing: false,
        repeat_safe: false,
    }
}

/// A row's scope values for one call: field name → normalized values.
pub type Scope = BTreeMap<String, Vec<String>>;

/// The row that covers `descriptor.method` among a connector's rows.
pub fn row_for(rows: &'static [Policy], descriptor: &str, method: &str) -> Option<&'static Policy> {
    rows.iter().find(|p| {
        p.action.split_once('.').map(|(d, _)| d) == Some(descriptor) && p.methods.contains(&method)
    })
}

/// A stored call's row and scope, if its action has a row.
pub fn for_request(
    connector: &str,
    method: &str,
    args: &Value,
    target: Option<&Value>,
) -> Option<(&'static Policy, Scope)> {
    let conn = crate::connectors::of(connector)?;
    let row = row_for(conn.policies(), connector, method)?;
    Some((row, scope_of(row, args, target)))
}

/// A value as matching compares it, or `None` when it isn't one.
pub fn normalize(kind: Kind, v: &str) -> Option<String> {
    let v = v.trim();
    match kind {
        Kind::Address => {
            // `Name <a@b>` names the address inside the brackets.
            let inner = match (v.rfind('<'), v.rfind('>')) {
                (Some(a), Some(b)) if a < b => &v[a + 1..b],
                _ => v,
            };
            let a = inner.trim().to_ascii_lowercase();
            let (local, domain) = a.rsplit_once('@')?;
            let ok = !domain.is_empty()
                && !local.contains('@')
                && !a.chars().any(|c| c.is_whitespace() || c.is_control());
            ok.then_some(a)
        }
        Kind::Host => {
            let h = v.trim_end_matches('.').to_ascii_lowercase();
            let ok = !h.is_empty()
                && h.len() <= 253
                && h.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == ':');
            ok.then_some(h)
        }
        Kind::Exact => Some(v.to_string()),
    }
}

/// A rule value, valid for its kind: an address or `@domain`; a host or
/// `*.host`; any string.
pub fn rule_value(kind: Kind, v: &str) -> Option<String> {
    let v = v.trim();
    match kind {
        Kind::Address => match v.strip_prefix('@') {
            Some(d) => {
                let d = normalize(Kind::Host, d)?;
                d.contains('.').then(|| format!("@{d}"))
            }
            None => normalize(Kind::Address, v),
        },
        Kind::Host => match v.strip_prefix("*.") {
            Some(h) => normalize(Kind::Host, h)
                .filter(|h| h.contains('.'))
                .map(|h| format!("*.{h}")),
            None => normalize(Kind::Host, v),
        },
        Kind::Exact => Some(v.to_string()),
    }
}

/// Whether one call value matches one rule value.
pub fn value_matches(kind: Kind, rule: &str, value: &str) -> bool {
    match kind {
        Kind::Address => match rule.strip_prefix('@') {
            Some(d) => value
                .rsplit_once('@')
                .is_some_and(|(l, vd)| !l.is_empty() && vd == d),
            None => value == rule,
        },
        Kind::Host => match rule.strip_prefix("*.") {
            Some(h) => value == h || value.strip_suffix(h).is_some_and(|p| p.ends_with('.')),
            None => value == rule,
        },
        Kind::Exact => value == rule,
    }
}

/// The call's values for each of the row's fields.
pub fn scope_of(row: &Policy, args: &Value, target: Option<&Value>) -> Scope {
    let mut out = Scope::new();
    for f in row.scope {
        let raw: Vec<String> = match f.source {
            Source::Args(names) => names
                .iter()
                .flat_map(|n| match &args[n] {
                    Value::String(s) => vec![s.clone()],
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect(),
                    _ => vec![],
                })
                .collect(),
            Source::UrlHost(n) => args[n]
                .as_str()
                .and_then(|u| url::Url::parse(u).ok())
                .and_then(|u| u.host_str().map(String::from))
                .into_iter()
                .collect(),
            Source::ArgHost(n) | Source::Arg(n) => {
                args[n].as_str().map(String::from).into_iter().collect()
            }
            Source::TargetHost => target
                .and_then(|t| t["host"].as_str())
                .map(String::from)
                .into_iter()
                .collect(),
        };
        let mut vals: Vec<String> = raw
            .iter()
            // A value that doesn't parse can't match any rule.
            .map(|v| normalize(f.kind, v).unwrap_or_else(|| format!("\u{0}{v}")))
            .collect();
        vals.sort();
        vals.dedup();
        out.insert(f.name.to_string(), vals);
    }
    out
}

/// Whether a rule's scope covers a call's: for every field, every call
/// value matches one of the rule's values. A field with no call values
/// is covered only by a rule with none either.
pub fn covers(row: &Policy, rule: &Scope, call: &Scope) -> bool {
    row.scope.iter().all(|f| {
        let want = call.get(f.name).map(Vec::as_slice).unwrap_or(&[]);
        let have = rule.get(f.name).map(Vec::as_slice).unwrap_or(&[]);
        if want.is_empty() {
            return have.is_empty();
        }
        want.iter()
            .all(|v| have.iter().any(|r| value_matches(f.kind, r, v)))
    })
}

/// How broad a rule is, for naming the most specific of several matches.
fn breadth(rule: &Scope) -> usize {
    rule.values()
        .flatten()
        .filter(|v| v.starts_with('@') || v.starts_with("*."))
        .count()
}

/// The widenings the page offers for a call value.
pub fn widenings(kind: Kind, value: &str) -> Vec<String> {
    match kind {
        Kind::Address => value
            .rsplit_once('@')
            .map(|(_, d)| vec![format!("@{d}")])
            .unwrap_or_default(),
        Kind::Host => {
            let base = value.strip_prefix("www.").unwrap_or(value);
            if base.contains('.') {
                vec![format!("*.{base}")]
            } else {
                vec![]
            }
        }
        Kind::Exact => vec![],
    }
}

/// What the page offers for a call: its narrowest scope, and the widest
/// each field may go (FR-013).
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub action: &'static str,
    pub narrow: Scope,
    pub wide: Scope,
}

pub fn offer(row: &'static Policy, call: &Scope) -> Option<Offer> {
    if !row.standing || call.values().flatten().any(|v| v.starts_with('\u{0}')) {
        return None;
    }
    let mut wide = Scope::new();
    for f in row.scope {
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
        action: row.action,
        narrow: call.clone(),
        wide,
    })
}

/// A person's chosen scope from the page: it must cover the call, and
/// widen only to what the offer allows.
pub fn chosen_from_page(row: &Policy, call: &Scope, chosen: &Value) -> Result<Scope, String> {
    let offer_wide = |f: &ScopeField, v: &str| {
        call.get(f.name).is_some_and(|vals| {
            vals.iter()
                .any(|c| c == v || widenings(f.kind, c).iter().any(|w| w == v))
        })
    };
    let mut s = Scope::new();
    for f in row.scope {
        let vals: Vec<String> = chosen[f.name]
            .as_array()
            .ok_or_else(|| format!("the scope has no {}", f.name))?
            .iter()
            .map(|v| {
                v.as_str()
                    .and_then(|v| rule_value(f.kind, v))
                    .filter(|v| offer_wide(f, v))
                    .ok_or_else(|| format!("{} can't be widened that way", f.name))
            })
            .collect::<Result<_, _>>()?;
        s.insert(f.name.to_string(), vals);
    }
    if let Some(extra) = chosen.as_object().and_then(|o| {
        o.keys()
            .find(|k| !row.scope.iter().any(|f| f.name == k.as_str()))
    }) {
        return Err(format!("{extra} isn't part of this action's scope"));
    }
    if !covers(row, &s, call) {
        return Err("that scope doesn't cover this request".into());
    }
    Ok(s)
}

/// A scope from the admin API: declared fields only, each value valid.
pub fn chosen_from_admin(row: &Policy, chosen: &Value) -> Result<Scope, String> {
    let obj = chosen.as_object().ok_or("scope must be an object")?;
    if let Some(k) = obj
        .keys()
        .find(|k| !row.scope.iter().any(|f| f.name == k.as_str()))
    {
        return Err(format!("{k} isn't part of {}'s scope", row.action));
    }
    let mut s = Scope::new();
    for f in row.scope {
        let vals = match obj.get(f.name) {
            None => vec![],
            Some(v) => v
                .as_array()
                .ok_or_else(|| format!("{} must be a list", f.name))?
                .iter()
                .map(|v| {
                    v.as_str()
                        .and_then(|v| rule_value(f.kind, v))
                        .ok_or_else(|| format!("{v} isn't a valid {}", f.name))
                })
                .collect::<Result<_, _>>()?,
        };
        s.insert(f.name.to_string(), vals);
    }
    if s.values().all(Vec::is_empty) {
        return Err("a rule names at least one value".into());
    }
    Ok(s)
}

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

/// One standing rule (data-model.md, Rule).
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub id: String,
    pub owner: String,
    /// `None`: all the owner's agents.
    pub agent: Option<String>,
    pub action: String,
    pub scope: Scope,
    pub effect: Effect,
    pub expires_at: Option<u64>,
    pub created_at: u64,
    pub created_via: String,
    pub created_by: String,
    pub revoked_at: Option<u64>,
    pub last_matched_at: Option<u64>,
    pub version: i64,
}

impl Rule {
    pub fn state(&self, now: u64) -> &'static str {
        if self.revoked_at.is_some() {
            "revoked"
        } else if self.expires_at.is_some_and(|e| e <= now) {
            "expired"
        } else {
            "active"
        }
    }

    pub fn to_json(&self, now: u64) -> Value {
        json!({
            "id": self.id, "owner": self.owner, "agent": self.agent, "action": self.action,
            "scope": self.scope, "effect": self.effect.as_str(), "expires_at": self.expires_at,
            "created_at": self.created_at, "created_via": self.created_via, "created_by": self.created_by,
            "revoked_at": self.revoked_at, "last_matched_at": self.last_matched_at,
            "version": self.version, "state": self.state(now),
        })
    }

    /// A content-free summary for the audit log (ADR 0016): the action and
    /// how many values each field names.
    pub fn summary(&self) -> String {
        let fields: Vec<String> = self
            .scope
            .iter()
            .map(|(k, v)| format!("{k} ×{}", v.len()))
            .collect();
        format!(
            "{} {} {} ({}, {})",
            self.effect.as_str(),
            self.action,
            self.agent.as_deref().unwrap_or("all agents"),
            fields.join(", "),
            if self.expires_at.is_some() {
                "expires"
            } else {
                "until revoked"
            }
        )
    }
}

pub fn new_rule_id() -> String {
    format!(
        "r{}",
        sesh_core::util::random_hex(6).expect("OS random source")
    )
}

/// The rule store (research.md R4): Postgres, or memory in tests.
pub enum Rules {
    Postgres {
        db: crate::db::Db,
    },
    Memory {
        rules: Mutex<Vec<Rule>>,
        version: Mutex<i64>,
        broken: bool,
    },
}

const RULE_COLS: &str = "id, owner, agent, action, scope::text, effect, expires_at, created_at, created_via, created_by, revoked_at, last_matched_at, version";

fn row_rule(r: &tokio_postgres::Row) -> Rule {
    let o = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    Rule {
        id: r.get(0),
        owner: r.get(1),
        agent: r.get(2),
        action: r.get(3),
        scope: serde_json::from_str(&r.get::<_, String>(4)).unwrap_or_default(),
        effect: Effect::parse(&r.get::<_, String>(5)).unwrap_or(Effect::Deny),
        expires_at: o(6),
        created_at: r.get::<_, i64>(7) as u64,
        created_via: r.get(8),
        created_by: r.get(9),
        revoked_at: o(10),
        last_matched_at: o(11),
        version: r.get(12),
    }
}

impl Rules {
    pub fn postgres(url: String) -> Self {
        Rules::Postgres {
            db: crate::db::Db::new(url),
        }
    }

    pub fn memory() -> Self {
        Rules::Memory {
            rules: Mutex::default(),
            version: Mutex::new(0),
            broken: false,
        }
    }

    /// For tests: a store that fails every read and write.
    pub fn broken() -> Self {
        Rules::Memory {
            rules: Mutex::default(),
            version: Mutex::new(0),
            broken: true,
        }
    }

    /// Saves a new rule and returns it with its version.
    pub async fn insert(&self, r: &Rule) -> Result<Rule> {
        match self {
            Rules::Memory {
                rules,
                version,
                broken,
            } => {
                anyhow::ensure!(!broken, "rules unavailable");
                let mut v = version.locked();
                *v += 1;
                let mut r = r.clone();
                r.version = *v;
                rules.locked().push(r.clone());
                Ok(r)
            }
            Rules::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.query_one(
                        "INSERT INTO policy_rules (id, owner, agent, action, scope, effect, expires_at, created_at, created_via, created_by) \
                         VALUES ($1,$2,$3,$4,$5::text::jsonb,$6,$7,$8,$9,$10) RETURNING version",
                        &[&r.id, &r.owner, &r.agent, &r.action, &serde_json::to_string(&r.scope)?,
                          &r.effect.as_str(), &r.expires_at.map(|v| v as i64), &(r.created_at as i64),
                          &r.created_via, &r.created_by],
                    )
                    .await
                };
                let row = crate::db::Db::done(&mut g, res)?;
                let mut r = r.clone();
                r.version = row.get(0);
                Ok(r)
            }
        }
    }

    /// The owner's active rules for one action.
    pub async fn active(&self, owner: &str, action: &str, now: u64) -> Result<Vec<Rule>> {
        let all = self.list(Some(owner), false, now).await?;
        Ok(all.into_iter().filter(|r| r.action == action).collect())
    }

    /// Rules, newest first: one owner's or everyone's, active only unless `all`.
    pub async fn list(&self, owner: Option<&str>, all: bool, now: u64) -> Result<Vec<Rule>> {
        let mut out = match self {
            Rules::Memory { rules, broken, .. } => {
                anyhow::ensure!(!broken, "rules unavailable");
                rules
                    .locked()
                    .iter()
                    .filter(|r| owner.is_none_or(|o| r.owner == o))
                    .cloned()
                    .collect::<Vec<_>>()
            }
            Rules::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    match owner {
                        Some(o) => {
                            c.query(
                                &format!("SELECT {RULE_COLS} FROM policy_rules WHERE owner = $1"),
                                &[&o],
                            )
                            .await
                        }
                        None => {
                            c.query(&format!("SELECT {RULE_COLS} FROM policy_rules"), &[])
                                .await
                        }
                    }
                };
                crate::db::Db::done(&mut g, res)?
                    .iter()
                    .map(row_rule)
                    .collect()
            }
        };
        if !all {
            out.retain(|r| r.state(now) == "active");
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.version));
        Ok(out)
    }

    pub async fn get(&self, id: &str) -> Result<Option<Rule>> {
        Ok(self
            .list(None, true, 0)
            .await?
            .into_iter()
            .find(|r| r.id == id))
    }

    /// Revokes a rule; `false` when there is none. Revoking twice is fine.
    pub async fn revoke(&self, id: &str, now: u64) -> Result<bool> {
        match self {
            Rules::Memory { rules, broken, .. } => {
                anyhow::ensure!(!broken, "rules unavailable");
                let mut g = rules.locked();
                let Some(r) = g.iter_mut().find(|r| r.id == id) else {
                    return Ok(false);
                };
                r.revoked_at.get_or_insert(now);
                Ok(true)
            }
            Rules::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.execute(
                        "UPDATE policy_rules SET revoked_at = COALESCE(revoked_at, $2) WHERE id = $1",
                        &[&id, &(now as i64)],
                    )
                    .await
                };
                Ok(crate::db::Db::done(&mut g, res)? == 1)
            }
        }
    }

    /// Records that a rule decided a call (FR-017b). A failure doesn't
    /// block the call.
    pub async fn touch(&self, id: &str, now: u64) {
        match self {
            Rules::Memory { rules, .. } => {
                if let Some(r) = rules.locked().iter_mut().find(|r| r.id == id) {
                    r.last_matched_at = Some(now);
                }
            }
            Rules::Postgres { db } => {
                if let Ok(mut g) = db.lock().await {
                    let res = match g.as_ref() {
                        Some(c) => {
                            c.execute(
                                "UPDATE policy_rules SET last_matched_at = $2 WHERE id = $1",
                                &[&id, &(now as i64)],
                            )
                            .await
                        }
                        None => return,
                    };
                    let _ = crate::db::Db::done(&mut g, res);
                }
            }
        }
    }
}

/// The decision for a call that would ask (FR-006, contracts/policy.md).
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Allow(Rule),
    Deny(Rule),
    /// Ask the person, as today, with the page's standing choices.
    Ask(Option<Offer>),
}

/// Precedence (contracts/policy.md): a matching deny, then a matching
/// allow on a standing row, else ask. Only the owner's rules for this
/// agent, or for all their agents, are read; if they can't be, ask.
pub async fn decide(
    rules: &Rules,
    owner: &str,
    agent: &str,
    row: &'static Policy,
    call: &Scope,
    now: u64,
) -> Decision {
    let ask = Decision::Ask(offer(row, call));
    if !row.standing {
        return ask;
    }
    let Ok(found) = rules.active(owner, row.action, now).await else {
        return ask;
    };
    let mut matching: Vec<Rule> = found
        .into_iter()
        .filter(|r| r.owner == owner && r.agent.as_deref().is_none_or(|a| a == agent))
        .filter(|r| covers(row, &r.scope, call))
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
            rules.touch(&r.id, now).await;
            match r.effect {
                Effect::Deny => Decision::Deny(r),
                Effect::Allow => Decision::Allow(r),
            }
        }
        None => ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECIPIENT: ScopeField = ScopeField {
        name: "recipient",
        kind: Kind::Address,
        source: Source::Args(&["to", "cc"]),
    };
    const SEND: Policy = Policy {
        action: "mail.send",
        methods: &["send"],
        scope: &[RECIPIENT],
        default: Default::Ask,
        standing: true,
        repeat_safe: false,
    };
    const SITE: ScopeField = ScopeField {
        name: "site",
        kind: Kind::Host,
        source: Source::TargetHost,
    };
    const SUBMIT: Policy = Policy {
        action: "browser.submit",
        methods: &["click"],
        scope: &[SITE],
        default: Default::AskDynamic,
        standing: true,
        repeat_safe: false,
    };
    const UPLOAD: Policy = Policy {
        action: "browser.upload",
        methods: &["upload"],
        scope: &[SITE],
        default: Default::Ask,
        standing: false,
        repeat_safe: false,
    };

    fn scope(field: &str, vals: &[&str]) -> Scope {
        Scope::from([(
            field.to_string(),
            vals.iter().map(|v| v.to_string()).collect(),
        )])
    }

    fn rule(owner: &str, agent: Option<&str>, action: &str, s: Scope, effect: Effect) -> Rule {
        Rule {
            id: new_rule_id(),
            owner: owner.into(),
            agent: agent.map(String::from),
            action: action.into(),
            scope: s,
            effect,
            expires_at: None,
            created_at: 1,
            created_via: "page".into(),
            created_by: "operator".into(),
            revoked_at: None,
            last_matched_at: None,
            version: 0,
        }
    }

    #[test]
    fn addresses_domains_and_look_alikes() {
        let k = Kind::Address;
        assert!(value_matches(k, "rypit@gmail.com", "rypit@gmail.com"));
        assert!(value_matches(k, "@gmail.com", "x@gmail.com"));
        assert!(!value_matches(k, "@gmail.com", "x@evilgmail.com"));
        assert!(!value_matches(k, "@gmail.com", "x@gmail.com.evil.org"));
        assert!(
            !value_matches(k, "@gmail.com", "@gmail.com"),
            "no empty local part"
        );
        assert!(
            !value_matches(k, "rypit@gmail.com", "rypit@gmаil.com"),
            "Cyrillic а"
        );
        assert_eq!(
            normalize(k, " Ana <Ana@Example.ORG> ").as_deref(),
            Some("ana@example.org")
        );
        assert_eq!(
            rule_value(k, "@Example.org").as_deref(),
            Some("@example.org")
        );
        for bad in ["@", "@localhost", "a b@c.d", "nope"] {
            assert!(rule_value(k, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn hosts_and_subdomains() {
        let k = Kind::Host;
        assert!(value_matches(k, "google.com", "google.com"));
        assert!(!value_matches(k, "google.com", "mail.google.com"));
        assert!(value_matches(k, "*.google.com", "google.com"));
        assert!(value_matches(k, "*.google.com", "mail.google.com"));
        assert!(!value_matches(k, "*.google.com", "evilgoogle.com"));
        assert!(!value_matches(k, "*.google.com", "google.com.evil.org"));
        assert_eq!(
            normalize(k, "Shop.Example.").as_deref(),
            Some("shop.example")
        );
        assert!(
            rule_value(k, "*.com").is_none(),
            "no bare top-level wildcard"
        );
        assert_eq!(widenings(k, "www.shop.example"), vec!["*.shop.example"]);
    }

    #[test]
    fn every_address_in_the_call_must_match() {
        let args = json!({"to": ["rypit@gmail.com"], "cc": ["Eve <eve@evil.example>"]});
        let call = scope_of(&SEND, &args, None);
        assert_eq!(
            call["recipient"],
            vec!["eve@evil.example", "rypit@gmail.com"]
        );
        let one = scope("recipient", &["rypit@gmail.com"]);
        assert!(
            !covers(&SEND, &one, &call),
            "SC-007: an injected Cc is never let through"
        );
        assert!(covers(
            &SEND,
            &one,
            &scope_of(&SEND, &json!({"to": ["RYPIT@gmail.com"]}), None)
        ));
        assert!(
            !covers(&SEND, &one, &scope_of(&SEND, &json!({}), None)),
            "no recipients"
        );
        let bad = scope_of(&SEND, &json!({"to": ["not an address"]}), None);
        assert!(!covers(&SEND, &scope("recipient", &["@gmail.com"]), &bad));
        assert!(
            offer(&SEND, &bad).is_none(),
            "nothing to offer for a bad value"
        );
    }

    #[test]
    fn the_page_widens_only_declared_fields_and_must_cover_the_call() {
        let call = scope_of(&SEND, &json!({"to": ["rypit@gmail.com"]}), None);
        let o = offer(&SEND, &call).unwrap();
        assert_eq!(o.wide["recipient"], vec!["@gmail.com"]);
        assert!(chosen_from_page(&SEND, &call, &json!({"recipient": ["@gmail.com"]})).is_ok());
        assert!(chosen_from_page(&SEND, &call, &json!({"recipient": ["rypit@gmail.com"]})).is_ok());
        for (bad, why) in [
            (
                json!({"recipient": ["@evil.example"]}),
                "a domain the call doesn't have",
            ),
            (json!({"recipient": ["@com"]}), "wider than offered"),
            (json!({"recipient": []}), "doesn't cover the call"),
            (
                json!({"recipient": ["@gmail.com"], "subject": ["x"]}),
                "an undeclared field",
            ),
            (json!({}), "no scope"),
        ] {
            assert!(chosen_from_page(&SEND, &call, &bad).is_err(), "{why}");
        }
        assert!(
            offer(&UPLOAD, &scope("site", &["x.org"])).is_none(),
            "uploads never stand"
        );
    }

    #[test]
    fn the_admin_api_checks_each_value() {
        assert!(chosen_from_admin(&SEND, &json!({"recipient": ["@gmail.com", "a@b.org"]})).is_ok());
        assert!(chosen_from_admin(&SEND, &json!({"recipient": ["bad"]})).is_err());
        assert!(chosen_from_admin(&SEND, &json!({"site": ["x.org"]})).is_err());
        assert!(chosen_from_admin(&SEND, &json!({"recipient": []})).is_err());
    }

    #[tokio::test]
    async fn deny_beats_allow_and_only_the_owners_rules_apply() {
        let rules = Rules::memory();
        let now = 100;
        let call = scope_of(&SEND, &json!({"to": ["rypit@gmail.com"]}), None);
        let d = decide(&rules, "ana", "anabot", &SEND, &call, now).await;
        assert!(matches!(d, Decision::Ask(Some(_))), "{d:?}");
        let wide = rules
            .insert(&rule(
                "ana",
                None,
                "mail.send",
                scope("recipient", &["@gmail.com"]),
                Effect::Allow,
            ))
            .await
            .unwrap();
        let exact = rules
            .insert(&rule(
                "ana",
                Some("anabot"),
                "mail.send",
                scope("recipient", &["rypit@gmail.com"]),
                Effect::Allow,
            ))
            .await
            .unwrap();
        match decide(&rules, "ana", "anabot", &SEND, &call, now).await {
            Decision::Allow(r) => assert_eq!(r.id, exact.id, "the most specific is named"),
            d => panic!("{d:?}"),
        }
        assert_eq!(
            rules.get(&exact.id).await.unwrap().unwrap().last_matched_at,
            Some(now)
        );
        assert!(
            matches!(
                decide(&rules, "ben", "benbot", &SEND, &call, now).await,
                Decision::Ask(_)
            ),
            "ana's rule never applies to ben"
        );
        match decide(&rules, "ana", "other", &SEND, &call, now).await {
            Decision::Allow(r) => assert_eq!(r.id, wide.id, "the all-agents rule"),
            d => panic!("{d:?}"),
        }
        rules
            .insert(&rule(
                "ana",
                None,
                "mail.send",
                scope("recipient", &["@gmail.com"]),
                Effect::Deny,
            ))
            .await
            .unwrap();
        assert!(matches!(
            decide(&rules, "ana", "anabot", &SEND, &call, now).await,
            Decision::Deny(_)
        ));
        rules.revoke(&exact.id, now).await.unwrap();
        assert!(
            rules
                .active("ana", "mail.send", now)
                .await
                .unwrap()
                .iter()
                .all(|r| r.id != exact.id)
        );
    }

    #[tokio::test]
    async fn a_non_standing_row_never_allows_and_a_broken_store_asks() {
        let rules = Rules::memory();
        let site = scope("site", &["shop.example"]);
        rules
            .insert(&rule(
                "ana",
                None,
                "browser.upload",
                site.clone(),
                Effect::Allow,
            ))
            .await
            .unwrap();
        assert_eq!(
            decide(&rules, "ana", "a", &UPLOAD, &site, 1).await,
            Decision::Ask(None),
            "SC-004: an upload always asks"
        );
        let broken = Rules::broken();
        assert!(
            matches!(
                decide(&broken, "ana", "a", &SUBMIT, &site, 1).await,
                Decision::Ask(_)
            ),
            "FR-009: never allow when rules can't be read"
        );
    }

    #[tokio::test]
    async fn expired_rules_stop_matching() {
        let rules = Rules::memory();
        let site = scope("site", &["shop.example"]);
        let mut r = rule(
            "ana",
            None,
            "browser.submit",
            scope("site", &["*.shop.example"]),
            Effect::Allow,
        );
        r.expires_at = Some(50);
        rules.insert(&r).await.unwrap();
        assert!(matches!(
            decide(&rules, "ana", "a", &SUBMIT, &site, 49).await,
            Decision::Allow(_)
        ));
        assert!(matches!(
            decide(&rules, "ana", "a", &SUBMIT, &site, 50).await,
            Decision::Ask(_)
        ));
        let all = rules.list(Some("ana"), true, 50).await.unwrap();
        assert_eq!(all[0].state(50), "expired");
    }
}
