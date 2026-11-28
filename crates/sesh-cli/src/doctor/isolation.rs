//! `db-isolation` (specs/007): every service logs in as its own role.

use super::*;

/// The `db-isolation` query (specs/007 research.md R6): one line per
/// problem, nothing when every service logs in as its own role.
/// `sesh up`, doctor and the operator use the superuser over the Postgres
/// container's local socket, which has no client address; a superuser
/// session with one comes from another container.
pub(super) fn isolation_sql() -> String {
    let roles: Vec<String> = crate::up::SERVICE_DATABASES
        .iter()
        .map(|(role, _)| format!("('{role}')"))
        .collect();
    let names: Vec<String> = crate::up::SERVICE_DATABASES
        .iter()
        .map(|(role, _)| format!("'{role}'"))
        .collect();
    format!(
        "SELECT DISTINCT 'superuser session from ' || host(a.client_addr) || ' (' || \
           coalesce(nullif(a.application_name, ''), 'no application name') || ')' \
         FROM pg_stat_activity a JOIN pg_roles r ON r.oid = a.usesysid \
         WHERE r.rolsuper AND a.client_addr IS NOT NULL \
         UNION ALL \
         SELECT 'database ' || e.name || CASE WHEN d.oid IS NULL THEN ' is missing' \
           ELSE ' is owned by ' || pg_get_userbyid(d.datdba) END \
         FROM (VALUES {}) AS e(name) LEFT JOIN pg_database d ON d.datname = e.name \
         WHERE d.oid IS NULL OR pg_get_userbyid(d.datdba) <> e.name \
         UNION ALL \
         SELECT 'role ' || rolname || ' has administrative rights' FROM pg_roles \
         WHERE rolname IN ({}) \
           AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls);",
        roles.join(", "),
        names.join(", ")
    )
}

/// specs/007 FR-010: no service uses the superuser; each service database
/// belongs to its own login, which has no administrative rights.
pub(super) fn isolation_check(compose: &dyn Compose) -> Check {
    match compose.exec_sql("sesh", &isolation_sql()) {
        Ok(out) if out.trim().is_empty() => Check::pass(
            "db-isolation",
            "every service logs in as its own role, owning only its database",
        ),
        Ok(out) => Check::fail(
            "db-isolation",
            out.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("; "),
            "run `sesh up`",
        ),
        Err(e) => Check::fail(
            "db-isolation",
            format!("can't check the database logins: {e}"),
            "run `sesh up`",
        ),
    }
}
