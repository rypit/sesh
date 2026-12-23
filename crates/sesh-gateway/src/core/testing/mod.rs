//! The Postgres harness for the kernel, conformance and feature tests
//! (specs/037 contract §13; ADR 0043 d23). Test builds only.
//!
//! `make test-db` starts the stack's pinned pgvector image on
//! 127.0.0.1:55432. Each test gets its own fresh database: the harness
//! creates it, applies the test's SQL as the admin, puts each named
//! owner-scoped table under the owner policy ([`data::owner_policy_sql`]),
//! grants the table to `sesh_test_gateway` (a login that is not a
//! superuser and cannot bypass row-level security, as the gateway's own
//! role), and returns a [`Pool`] connected as that role, with the
//! sweeper's login (`sesh_sweeper`, a member of the test role, as in the
//! stack: specs/086) for the core's sweeps across every owner.
//!
//! [`with_schemas`] applies declared schemas (the core's, a feature's)
//! the way `sesh up` does, grants included, and keeps the admin for the
//! test to read every owner's rows and the audit log, or to break things.
//!
//! `SESH_TEST_PG` overrides the admin URL. The password `sesh-test` is a
//! fixed local test value, not a secret. Each process drops the test
//! databases earlier processes left (not one still in use).

use super::data::{self, Pool};
use super::declare::Schema;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::OnceCell;

const DEFAULT_ADMIN: &str = "postgres://postgres:sesh-test@127.0.0.1:55432/postgres";
pub(crate) const ROLE: &str = "sesh_test_gateway";
const ROLE_PASSWORD: &str = "sesh-test";
const SWEEPER: &str = sesh_core::SWEEPER_DB_ROLE;

fn admin_url() -> String {
    std::env::var("SESH_TEST_PG")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| DEFAULT_ADMIN.to_string())
}

fn unreachable(why: impl std::fmt::Display) -> ! {
    panic!(
        "the test database is unreachable ({why}): run `make test-db` \
         (or set SESH_TEST_PG to a Postgres admin URL)"
    )
}

/// `url` with another user, password and database.
fn url_for(admin: &str, user: &str, password: &str, db: &str) -> String {
    let mut u = url::Url::parse(admin).unwrap_or_else(|_| panic!("SESH_TEST_PG is not a URL"));
    u.set_username(user).expect("a postgres URL has a user");
    u.set_password(Some(password))
        .expect("a postgres URL has a password");
    u.set_path(&format!("/{db}"));
    u.to_string()
}

/// The gateway-like role, made once per process and safe when several
/// test processes make it at the same time.
async fn ensure_role(admin: &str) {
    static ONCE: OnceCell<()> = OnceCell::const_new();
    ONCE.get_or_init(|| async {
        let c = data::connect_admin(admin)
            .await
            .unwrap_or_else(|e| unreachable(e));
        c.batch_execute(&format!(
            "DO $$ BEGIN
               CREATE ROLE {ROLE} LOGIN PASSWORD '{ROLE_PASSWORD}'
                 NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
             EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL;
             END $$;
             DO $$ BEGIN
               CREATE ROLE {SWEEPER} LOGIN PASSWORD '{ROLE_PASSWORD}'
                 NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
             EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL;
             END $$;
             DO $$ BEGIN
               GRANT {ROLE} TO {SWEEPER};
             EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL;
             END $$;"
        ))
        .await
        .unwrap_or_else(|e| panic!("creating {ROLE} and {SWEEPER}: {e:?}"));
        // Earlier test processes' databases: dropped, so the test
        // database's disk doesn't fill. One still in use is left alone.
        let mine = format!("sesh_t_{}_%", std::process::id());
        let old = c
            .query(
                "SELECT datname::text FROM pg_database WHERE datname LIKE 'sesh\\_t\\_%' \
                 AND datname NOT LIKE $1",
                &[&mine],
            )
            .await
            .unwrap_or_default();
        for r in old {
            let name: String = r.get(0);
            if data::plain_name(&name) {
                let _ = c
                    .batch_execute(&format!("DROP DATABASE IF EXISTS {name}"))
                    .await;
            }
        }
    })
    .await;
}

/// A fresh database with `sql` applied and each of `owner_tables` under
/// the owner policy and granted all four rights; a pool of up to four
/// connections as the test role.
pub(crate) async fn database(sql: &str, owner_tables: &[&str]) -> Pool {
    database_max(sql, owner_tables, 4).await
}

/// As [`database`], with a pool of at most `max` connections.
pub(crate) async fn database_max(sql: &str, owner_tables: &[&str], max: usize) -> Pool {
    let (db, url) = fresh().await;
    db.batch_execute(sql)
        .await
        .unwrap_or_else(|e| panic!("applying the test's SQL: {e:?}"));
    for table in owner_tables {
        put_under_owner(&db, table).await;
        grant(
            &db,
            &format!("TABLE {table}"),
            "SELECT, INSERT, UPDATE, DELETE",
        )
        .await;
    }
    drop(db);
    Pool::new(&url, max).with_sweeper(sweeper_url(&url), 2)
}

/// The test role's URL with the sweeper's login in its place.
fn sweeper_url(url: &str) -> String {
    let mut u = url::Url::parse(url).unwrap_or_else(|_| panic!("a test URL"));
    u.set_username(SWEEPER).expect("a postgres URL has a user");
    u.to_string()
}

/// A fresh database with each schema applied as `sesh up` applies it:
/// its steps in order, its owner tables under the policy, and exactly its
/// grants to the test role.
pub(crate) async fn with_schemas(schemas: &[&Schema]) -> TestDb {
    let (db, url) = fresh().await;
    for schema in schemas {
        for step in schema.steps {
            db.batch_execute(step.sql)
                .await
                .unwrap_or_else(|e| panic!("applying step {}: {e:?}", step.n));
        }
        // The rights exactly as `sesh-gateway schema` prints them.
        let rights = crate::core::declare::rights_sql(schema, ROLE)
            .unwrap_or_else(|e| panic!("the schema's rights: {e}"));
        db.batch_execute(&rights)
            .await
            .unwrap_or_else(|e| panic!("applying the schema's rights: {e:?}"));
    }
    TestDb {
        pool: Pool::new(url.clone(), 4).with_sweeper(sweeper_url(&url), 2),
        // The audit's own connections, as in the gateway.
        audit: Pool::new(url, 2),
        admin: db,
    }
}

/// A test database: the gateway's pools, and the admin for the test's own
/// reading and breaking.
pub(crate) struct TestDb {
    pub pool: Pool,
    pub audit: Pool,
    admin: tokio_postgres::Client,
}

impl TestDb {
    /// Runs `sql` as the admin.
    pub async fn admin(&self, sql: &str) {
        self.admin
            .batch_execute(sql)
            .await
            .unwrap_or_else(|e| panic!("as the admin: {e:?}"));
    }

    /// Runs `sql` as the admin, which may refuse it.
    pub async fn admin_try(&self, sql: &str) -> Result<(), tokio_postgres::Error> {
        self.admin.batch_execute(sql).await
    }

    /// Rows as the admin, who sees every owner's.
    pub async fn admin_rows(&self, sql: &str) -> Vec<data::Row> {
        self.admin
            .query(sql, &[])
            .await
            .unwrap_or_else(|e| panic!("as the admin: {e:?}"))
    }

    /// Every audit row, oldest first, each as JSON.
    pub async fn audit_rows(&self) -> Vec<serde_json::Value> {
        self.admin_rows(
            "SELECT json_build_object('actor', actor, 'agent', agent, 'owner', owner, 'run', run,
               'feature', feature, 'action', action, 'args', args_summary, 'outcome', outcome,
               'reason', reason, 'call', call_id)::text AS row FROM audit ORDER BY id",
        )
        .await
        .iter()
        .map(|r| serde_json::from_str(r.get::<_, &str>("row")).expect("a row is JSON"))
        .collect()
    }
}

/// A new database, the admin connected to it, and the test role's URL.
async fn fresh() -> (tokio_postgres::Client, String) {
    static N: AtomicU32 = AtomicU32::new(0);
    let admin = admin_url();
    ensure_role(&admin).await;
    let name = format!(
        "sesh_t_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    );
    let server = data::connect_admin(&admin)
        .await
        .unwrap_or_else(|e| unreachable(e));
    server
        .batch_execute(&format!("CREATE DATABASE {name}"))
        .await
        .unwrap_or_else(|e| panic!("creating the test database: {e:?}"));
    drop(server);
    let mut on_db = url::Url::parse(&admin).unwrap_or_else(|_| panic!("SESH_TEST_PG is not a URL"));
    on_db.set_path(&format!("/{name}"));
    let db = data::connect_admin(on_db.as_str())
        .await
        .unwrap_or_else(|e| unreachable(e));
    (db, url_for(&admin, ROLE, ROLE_PASSWORD, &name))
}

async fn put_under_owner(db: &tokio_postgres::Client, table: &str) {
    let policy = data::owner_policy_sql(table)
        .unwrap_or_else(|_| panic!("{table:?} is not a plain table name"));
    db.batch_execute(&policy)
        .await
        .unwrap_or_else(|e| panic!("the owner policy on {table}: {e:?}"));
}

/// `GRANT rights ON on` to the test role; a table granted INSERT gets its
/// sequences (serial and identity columns) too.
async fn grant(db: &tokio_postgres::Client, on: &str, rights: &str) {
    db.batch_execute(&format!("GRANT {rights} ON {on} TO {ROLE};"))
        .await
        .unwrap_or_else(|e| panic!("granting {on}: {e:?}"));
    let Some(table) = on.strip_prefix("TABLE ") else {
        return;
    };
    if !rights.contains("INSERT") {
        return;
    }
    let seqs = db
        .query(
            "SELECT s.relname::text FROM pg_class s
             JOIN pg_depend d ON d.objid = s.oid AND d.classid = 'pg_class'::regclass
             JOIN pg_class t ON t.oid = d.refobjid
             WHERE s.relkind = 'S' AND t.relname = $1",
            &[&table],
        )
        .await
        .unwrap_or_else(|e| panic!("finding {table}'s sequences: {e:?}"));
    for s in seqs {
        let seq: String = s.get(0);
        db.batch_execute(&format!("GRANT USAGE, SELECT ON SEQUENCE {seq} TO {ROLE};"))
            .await
            .unwrap_or_else(|e| panic!("granting {seq}: {e:?}"));
    }
}
pub(crate) mod conformance;
#[cfg(test)]
pub(crate) mod corpus;
pub(crate) mod fakes;
#[cfg(test)]
mod handles;
pub(crate) mod linked;
pub(crate) mod probe;
pub(crate) mod world;

#[cfg(test)]
mod tests {
    /// `sesh up` records each schema step under its part's name: `core`
    /// or a feature's id, which may hold underscores. The record's table,
    /// as `gateway.sql` makes it, takes every part the registry declares.
    #[tokio::test]
    async fn every_schema_part_can_be_recorded() {
        let sql = include_str!("../../../../../deploy/postgres/gateway.sql");
        let start = sql
            .find("CREATE TABLE IF NOT EXISTS schema_steps")
            .expect("gateway.sql makes schema_steps");
        let end = start + sql[start..].find(");").expect("its end") + 2;
        let (db, _) = super::fresh().await;
        db.batch_execute(&sql[start..end]).await.unwrap();
        let parts = std::iter::once("core").chain(
            crate::features::REGISTRY
                .iter()
                .chain(crate::features::TESTS)
                .filter(|f| !f.keeps.schema.steps.is_empty())
                .map(|f| f.id),
        );
        for part in parts {
            db.execute(
                "INSERT INTO schema_steps (part, n, sesh) VALUES ($1, 1, 'test')",
                &[&part],
            )
            .await
            .unwrap_or_else(|e| panic!("recording a step of {part}: {e:?}"));
        }
    }
}
