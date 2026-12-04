//! The Postgres harness for the kernel, conformance and feature tests
//! (specs/037 contract §13; ADR 0043 d23). Test builds only.
//!
//! `make test-db` starts the stack's pinned pgvector image on
//! 127.0.0.1:55432. Each test gets its own fresh database: the harness
//! creates it, applies the test's SQL as the admin, puts each named
//! owner-scoped table under the owner policy ([`data::owner_policy_sql`]),
//! grants the table to `sesh_test_gateway` (a login that is not a
//! superuser and cannot bypass row-level security, as the gateway's own
//! role), and returns a [`Pool`] connected as that role.
//!
//! `SESH_TEST_PG` overrides the admin URL. The password `sesh-test` is a
//! fixed local test value, not a secret.

use super::data::{self, Pool};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::OnceCell;

const DEFAULT_ADMIN: &str = "postgres://postgres:sesh-test@127.0.0.1:55432/postgres";
const ROLE: &str = "sesh_test_gateway";
const ROLE_PASSWORD: &str = "sesh-test";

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
             END $$;"
        ))
        .await
        .unwrap_or_else(|e| panic!("creating {ROLE}: {e:?}"));
    })
    .await;
}

/// A fresh database with `sql` applied and each of `owner_tables` under
/// the owner policy; a pool of up to four connections as the test role.
pub(crate) async fn database(sql: &str, owner_tables: &[&str]) -> Pool {
    database_max(sql, owner_tables, 4).await
}

/// As [`database`], with a pool of at most `max` connections.
pub(crate) async fn database_max(sql: &str, owner_tables: &[&str], max: usize) -> Pool {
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

    // The admin, on the new database.
    let mut on_db = url::Url::parse(&admin).unwrap_or_else(|_| panic!("SESH_TEST_PG is not a URL"));
    on_db.set_path(&format!("/{name}"));
    let db = data::connect_admin(on_db.as_str())
        .await
        .unwrap_or_else(|e| unreachable(e));
    db.batch_execute(sql)
        .await
        .unwrap_or_else(|e| panic!("applying the test's SQL: {e:?}"));
    for table in owner_tables {
        let policy = data::owner_policy_sql(table)
            .unwrap_or_else(|_| panic!("{table:?} is not a plain table name"));
        db.batch_execute(&policy)
            .await
            .unwrap_or_else(|e| panic!("the owner policy on {table}: {e:?}"));
        db.batch_execute(&format!(
            "GRANT SELECT, INSERT, UPDATE, DELETE ON {table} TO {ROLE};"
        ))
        .await
        .unwrap_or_else(|e| panic!("granting {table}: {e:?}"));
        // Its sequences: serial and identity columns.
        let seqs = db
            .query(
                "SELECT s.relname::text FROM pg_class s
                 JOIN pg_depend d ON d.objid = s.oid AND d.classid = 'pg_class'::regclass
                 JOIN pg_class t ON t.oid = d.refobjid
                 WHERE s.relkind = 'S' AND t.relname = $1",
                &[table],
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
    drop(db);
    Pool::new(url_for(&admin, ROLE, ROLE_PASSWORD, &name), max)
}
