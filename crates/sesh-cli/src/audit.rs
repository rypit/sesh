//! `sesh audit` and `sesh audit prune` (specs/020 contracts/cli.md,
//! research.md R3, R4). The gateway may only add audit rows, so the
//! operator reads them here, as the database's admin over the postgres
//! container's own socket. Every filter value is checked before any SQL is
//! built, and only checked text reaches it.

use crate::host::compose::Compose;
use crate::secrets::refuse;
use anyhow::Result;
use serde_json::Value;
use std::path::Path;

/// The outcomes a row can have (the core's `audit` check).
pub const OUTCOMES: [&str; 8] = [
    "allowed",
    "attempted",
    "failed",
    "refused",
    "asked",
    "approved",
    "denied",
    "delivered",
];

/// Who acted, besides an agent (the core's `audit.actor`).
const NOT_AGENTS: [&str; 3] = ["person", "operator", "core"];

/// `sesh audit`'s filters.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub owner: Option<String>,
    pub agent: Option<String>,
    pub feature: Option<String>,
    pub outcome: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub limit: u32,
}

/// A time as SQL, from RFC 3339, a date, or `30m`/`24h`/`7d` ago.
fn time_sql(t: &str) -> Result<String> {
    let bad = || {
        refuse(format!(
            "can't read the time {t:?}: use 2026-11-30, 2026-11-30T08:00:00Z, or 30m, 24h, 7d"
        ))
    };
    if let Some((n, unit)) = t
        .strip_suffix('m')
        .map(|n| (n, "minutes"))
        .or_else(|| t.strip_suffix('h').map(|n| (n, "hours")))
        .or_else(|| t.strip_suffix('d').map(|n| (n, "days")))
        && let Ok(n) = n.parse::<u32>()
    {
        return Ok(format!("now() - interval '{n} {unit}'"));
    }
    let b = t.as_bytes();
    let date = b.len() >= 10
        && b[..10].iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    let rest_ok = t[10.min(t.len())..]
        .bytes()
        .all(|c| c.is_ascii_digit() || b"T:Z+-.".contains(&c));
    if !(date && rest_ok) || t.len() > 35 || (t.len() > 10 && b[10] != b'T') {
        return Err(bad());
    }
    // A date, or a time with no zone, is UTC's: the audit log is the
    // operator's record, in UTC (specs/124 contracts/cli.md), whatever
    // the database session's zone.
    let zoned = t.len() > 10 && (t.ends_with('Z') || t[11..].contains(['+', '-']));
    Ok(match (t.len(), zoned) {
        (10, _) => format!("'{t}T00:00:00Z'::timestamptz"),
        (_, false) => format!("'{t}Z'::timestamptz"),
        _ => format!("'{t}'::timestamptz"),
    })
}

/// The query for `f`, newest first, as one JSON array.
pub fn query(dir: &Path, f: &Filter) -> Result<String> {
    let mut wh: Vec<String> = vec![];
    if let Some(owner) = &f.owner {
        let users = crate::user::load(dir)?;
        if users.get(owner).is_none() || !sesh_core::valid_user_name(owner) {
            return Err(refuse(format!(
                "no user named {owner}; see `sesh user list`"
            )));
        }
        wh.push(format!("owner = '{owner}'"));
    }
    if let Some(agent) = &f.agent {
        if NOT_AGENTS.contains(&agent.as_str()) {
            wh.push(format!("actor = '{agent}'"));
        } else {
            // <owner>/<name>, an id or its start (ADR 0073 d4); only an
            // id (a UUID) reaches the query.
            let file = crate::agent::load(dir)?;
            let id = match file.find(agent) {
                Ok(a) if sesh_core::valid_agent_id(&a.id) => a.id.clone(),
                Ok(_) => return Err(refuse(format!("no agent {agent}"))),
                Err(e) => return Err(refuse(format!("{e} (or person, operator, core)"))),
            };
            wh.push(format!("agent = '{id}'"));
        }
    }
    // Any plain name: a feature's, or the core's own (`rules`, `run`). The
    // gateway is the list of features; a name it never wrote matches none.
    if let Some(c) = &f.feature {
        if !sesh_core::valid_feature_id(c) {
            return Err(refuse(format!("no feature named {c:?}")));
        }
        wh.push(format!("feature = '{c}'"));
    }
    if let Some(o) = &f.outcome {
        if !OUTCOMES.contains(&o.as_str()) {
            return Err(refuse(format!(
                "the outcome is one of {}",
                OUTCOMES.join(", ")
            )));
        }
        wh.push(format!("outcome = '{o}'"));
    }
    if let Some(t) = &f.since {
        wh.push(format!("at >= {}", time_sql(t)?));
    }
    if let Some(t) = &f.until {
        wh.push(format!("at <= {}", time_sql(t)?));
    }
    if !(1..=10_000).contains(&f.limit) {
        return Err(refuse("--limit is 1-10000"));
    }
    let wh = if wh.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", wh.join(" AND "))
    };
    Ok(format!(
        "SELECT coalesce(json_agg(r ORDER BY r.at DESC, r.id DESC), '[]') FROM (\
SELECT id, to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS at, actor, agent, owner, \
run, feature, action, outcome, reason, args_summary FROM audit{wh} ORDER BY at DESC, id DESC LIMIT {}) r;\n",
        f.limit
    ))
}

/// The rows `f` selects, newest first.
pub fn rows(dir: &Path, compose: &dyn Compose, f: &Filter) -> Result<Vec<Value>> {
    let sql = query(dir, f)?;
    let out = compose.exec_sql("gateway", &sql).map_err(|e| {
        refuse(format!(
            "can't read the audit log ({e}); start the stack with `sesh up` first"
        ))
    })?;
    let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
    let Value::Array(rows) = v else {
        anyhow::bail!("the audit log's answer wasn't understood");
    };
    // The id orders the rows; it isn't shown. An agent is named as the
    // operator names it, beside its id (ADR 0073 d4).
    let agents = crate::agent::load(dir)?;
    Ok(rows
        .into_iter()
        .map(|mut r| {
            if let Some(o) = r.as_object_mut() {
                o.remove("id");
                let known = o
                    .get("agent")
                    .and_then(Value::as_str)
                    .and_then(|id| agents.get(id));
                if let Some(a) = known {
                    o.insert(
                        "agent_name".into(),
                        Value::String(crate::agent::reference(a)),
                    );
                }
            }
            r
        })
        .collect())
}

/// One line per row: time, who (the agent, or the actor), feature.action,
/// outcome, reason.
pub fn lines(rows: &[Value]) -> Vec<String> {
    if rows.is_empty() {
        return vec!["no audit rows match".into()];
    }
    // Every time below is UTC's, as its `Z` says (specs/124).
    std::iter::once("times in UTC".to_string())
        .chain(rows.iter().map(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let call = match (s("feature"), s("action")) {
                (c, _) if c.is_empty() => "-".to_string(),
                (c, m) if m.is_empty() => c,
                (c, m) => format!("{c}.{m}"),
            };
            let who = match (s("agent_name"), s("agent")) {
                (n, _) if !n.is_empty() => n,
                (_, a) if a.is_empty() => s("actor"),
                (_, a) => a,
            };
            let line = format!("{}  {who}  {call}  {}", s("at"), s("outcome"));
            match s("reason") {
                r if r.is_empty() => line,
                r => format!("{line}  {r}"),
            }
        }))
        .collect()
}

/// `sesh audit prune`: rows older than `keep_days`, in batches, through
/// the same function the gateway runs; records the run when it deleted
/// any.
pub fn prune(compose: &dyn Compose, keep_days: u32) -> Result<String> {
    if keep_days < sesh_core::AuditSettings::MIN_RETENTION_DAYS {
        return Err(refuse(format!(
            "audit rows are kept at least {} days",
            sesh_core::AuditSettings::MIN_RETENTION_DAYS
        )));
    }
    let mut total: u64 = 0;
    loop {
        let out = compose
            .exec_sql("gateway", &format!("SELECT audit_prune({keep_days});\n"))
            .map_err(|e| {
                refuse(format!(
                    "can't prune the audit log ({e}); start the stack with `sesh up` first"
                ))
            })?;
        let n: u64 = out.trim().parse().unwrap_or(0);
        if n == 0 {
            break;
        }
        total += n;
    }
    if total > 0 {
        compose.exec_sql(
            "gateway",
            &format!(
                "INSERT INTO audit (actor, feature, action, args_summary, outcome, reason) VALUES \
('operator', 'audit', 'prune', '{{\"deleted\": {total}, \"older_than_days\": {keep_days}}}', 'allowed', \
'retention: deleted {total} rows older than {keep_days} days');\n"
            ),
        )?;
    }
    Ok(format!(
        "deleted {total} audit rows older than {keep_days} days"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeCompose;

    fn home(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-audit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::init::run(
            &d,
            &crate::init::InitOptions {
                stub: true,
                ..Default::default()
            },
        )
        .unwrap();
        crate::user::add_record(&d, "ana").unwrap();
        crate::user::add_record(&d, "ben").unwrap();
        crate::agent::add(&d, "anabot", &["web".into()], "ana", None).unwrap();
        crate::agent::add(&d, "anahelper", &["web".into()], "ana", None).unwrap();
        crate::agent::add(&d, "benbot", &["web".into()], "ben", None).unwrap();
        d
    }

    fn filter() -> Filter {
        Filter {
            limit: 50,
            ..Filter::default()
        }
    }

    #[test]
    fn filters_are_checked_before_any_sql() {
        let d = home("checks");
        for (f, why) in [
            (
                Filter {
                    owner: Some("zed".into()),
                    ..filter()
                },
                "no user named zed",
            ),
            (
                Filter {
                    agent: Some("nobody".into()),
                    ..filter()
                },
                "names no agent",
            ),
            (
                Filter {
                    agent: Some("x'; DROP TABLE audit; --".into()),
                    ..filter()
                },
                "names no agent",
            ),
            (
                Filter {
                    feature: Some("news'; --".into()),
                    ..filter()
                },
                "no feature named",
            ),
            (
                Filter {
                    outcome: Some("ok".into()),
                    ..filter()
                },
                "the outcome is one of",
            ),
            (
                Filter {
                    since: Some("yesterday".into()),
                    ..filter()
                },
                "can't read the time",
            ),
            (
                Filter {
                    since: Some("2026-11-30' OR '1'='1".into()),
                    ..filter()
                },
                "can't read the time",
            ),
            (
                Filter {
                    until: Some("5y".into()),
                    ..filter()
                },
                "can't read the time",
            ),
            (
                Filter {
                    limit: 0,
                    ..filter()
                },
                "--limit",
            ),
        ] {
            let e = query(&d, &f).unwrap_err();
            assert!(
                e.downcast_ref::<crate::secrets::Refusal>().is_some(),
                "{f:?}"
            );
            assert!(e.to_string().contains(why), "{f:?}: {e}");
        }
    }

    #[test]
    fn the_query_is_built_from_checked_values_only() {
        let d = home("sql");
        let q = query(
            &d,
            &Filter {
                owner: Some("ana".into()),
                outcome: Some("refused".into()),
                since: Some("24h".into()),
                until: Some("2026-11-30T08:00:00Z".into()),
                feature: Some("news".into()),
                ..filter()
            },
        )
        .unwrap();
        assert!(q.contains("owner = 'ana'"), "the owner's rows: {q}");
        assert!(q.contains("outcome = 'refused'") && q.contains("feature = 'news'"));
        assert!(q.contains("at >= now() - interval '24 hours'"));
        assert!(q.contains("at <= '2026-11-30T08:00:00Z'::timestamptz"));
        assert!(q.contains("LIMIT 50"));
        let q = query(
            &d,
            &Filter {
                agent: Some("operator".into()),
                since: Some("2026-11-30".into()),
                ..filter()
            },
        )
        .unwrap();
        assert!(q.contains("actor = 'operator'"), "the operator's: {q}");
        // An agent by owner and name, or its id's start: its id is asked.
        let id = crate::agent::load(&d)
            .unwrap()
            .find("ana/anabot")
            .unwrap()
            .id
            .clone();
        for r in ["ana/anabot", "ana/AnaBot", &id[..8]] {
            let q = query(
                &d,
                &Filter {
                    agent: Some(r.into()),
                    ..filter()
                },
            )
            .unwrap();
            assert!(q.contains(&format!("agent = '{id}'")), "{r}: {q}");
        }
        // specs/124: a date with no zone is UTC's midnight.
        assert!(q.contains("'2026-11-30T00:00:00Z'::timestamptz"));
        let q = query(&d, &filter()).unwrap();
        assert!(!q.contains("WHERE"));
    }

    #[test]
    fn rows_print_newest_first_without_ids() {
        let d = home("rows");
        let c = FakeCompose::healthy(&[]);
        *c.sql_output.borrow_mut() = r#"[{"id": 9, "at": "2026-11-30T08:00:00Z", "actor": "agent", "agent": "anabot", "feature": "web", "action": "search", "outcome": "refused", "reason": "reply too large", "args_summary": {}}, {"id": 8, "at": "2026-11-30T07:00:00Z", "actor": "operator", "agent": null, "feature": null, "action": null, "outcome": "allowed", "reason": "retention", "args_summary": {}}]"#.into();
        let r = rows(&d, &c, &filter()).unwrap();
        assert!(r.iter().all(|x| x.get("id").is_none()));
        assert_eq!(
            lines(&r),
            vec![
                "times in UTC",
                "2026-11-30T08:00:00Z  anabot  web.search  refused  reply too large",
                "2026-11-30T07:00:00Z  operator  -  allowed  retention",
            ]
        );
        assert_eq!(lines(&[]), vec!["no audit rows match"]);
        assert_eq!(
            c.calls.borrow().as_slice(),
            ["sql gateway"],
            "read as the admin"
        );
    }

    #[test]
    fn prune_runs_batches_and_records_the_run() {
        let c = FakeCompose::healthy(&[]);
        c.sql_by_query
            .borrow_mut()
            .push(("audit_prune(365)".into(), "0".into()));
        let out = prune(&c, 365).unwrap();
        assert_eq!(out, "deleted 0 audit rows older than 365 days");
        assert_eq!(c.calls.borrow().len(), 1, "nothing to record");
        assert!(
            prune(&c, 29)
                .unwrap_err()
                .to_string()
                .contains("at least 30 days")
        );
    }
}
