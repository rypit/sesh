//! The core's data (specs/037 contract §5; ADR 0043 d17, d24): the only
//! code that connects to Postgres for the new core, the seam to it.
//!
//! - One small pool: a semaphore holds the limit, idle clients wait in a
//!   list, and a connection's guard gives its client back when dropped,
//!   unless the connection has closed.
//! - Every transaction is begun for someone ([`Scope`]): one owner, whose
//!   name is set transaction-locally as `sesh.owner`, or all owners,
//!   which only the core may ask for, on a connection from
//!   [`Pool::sweep`]. Nothing set in one transaction reaches the next use
//!   of the pooled connection.
//! - Every owner's rows are the sweeper's login's alone
//!   ([`sesh_core::SWEEPER_DB_ROLE`], specs/086): the policy admits them
//!   to that role, not to a setting, so no statement on the gateway's own
//!   login can turn them on.
//! - The owner is enforced by Postgres: each owner-scoped table has
//!   forced row-level security and the one policy [`owner_policy_sql`]
//!   writes. A statement that forgets `WHERE owner =` still sees one
//!   owner's rows; a transaction begun for nobody sees none.
//! - A feature receives [`Rows`]: statements within that transaction,
//!   rows read by column name. It never gets the client or the
//!   transaction.
//! - [`Error`] never carries the database's message or detail (a
//!   constraint's detail can hold a person's content): only the SQLSTATE
//!   code and a fixed word for its class.

use std::fmt;
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_postgres::{Client, NoTls, Transaction};

use super::cx::AgentId;
pub use tokio_postgres::Row;
pub use tokio_postgres::types::ToSql;
use tokio_postgres::types::{FromSql, IsNull, Type};

/// The parameters of a statement.
pub type Params<'p> = [&'p (dyn ToSql + Sync)];

// ---------------------------------------------------------------------------
// Errors

/// What went wrong, without the database's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The database couldn't be reached, or the connection closed.
    Connect,
    /// The database refused a statement: see [`Error::code`].
    Statement,
    /// A column was missing or of another type than asked for.
    Column,
    /// A name that isn't a plain identifier, or an owner that is empty.
    Name,
}

/// A database error that is safe to log: its kind and SQLSTATE only.
#[derive(Clone, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    code: Option<String>,
}

impl Error {
    fn of(kind: ErrorKind) -> Error {
        Error { kind, code: None }
    }

    /// The database couldn't be written: for a step that was not begun
    /// because its audit row could not be.
    pub(crate) fn unreached() -> Error {
        Error::of(ErrorKind::Connect)
    }

    fn from_pg(e: tokio_postgres::Error) -> Error {
        match e.code() {
            Some(code) => Error {
                kind: ErrorKind::Statement,
                code: Some(code.code().to_string()),
            },
            None if e.is_closed() => Error::of(ErrorKind::Connect),
            // A connection or protocol failure: its message names hosts
            // or bytes, never rows, but is kept out all the same.
            None => Error::of(ErrorKind::Connect),
        }
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The SQLSTATE code, when the database refused a statement.
    pub fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }

    /// A unique constraint was violated (23505).
    pub fn is_unique_violation(&self) -> bool {
        self.code() == Some("23505")
    }

    /// Row-level security or a grant refused it (42501).
    pub fn is_refused(&self) -> bool {
        self.code() == Some("42501")
    }

    /// The fixed word for a SQLSTATE's class.
    fn class(code: &str) -> &'static str {
        match code.get(..2).unwrap_or("") {
            "08" => "connection",
            "0A" => "feature not supported",
            "21" => "cardinality",
            "22" => "data",
            "23" => "integrity constraint",
            "25" => "transaction state",
            "28" => "authorization",
            "40" => "transaction rollback",
            "42" => "syntax or access rule",
            "53" => "insufficient resources",
            "54" => "program limit",
            "55" => "object state",
            "57" => "operator intervention",
            "58" => "system",
            "P0" => "procedure",
            "XX" => "internal",
            _ => "other",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.kind, &self.code) {
            (_, Some(code)) => write!(f, "database error {code} ({})", Error::class(code)),
            (ErrorKind::Connect, None) => f.write_str("database connection failed"),
            (ErrorKind::Statement, None) => f.write_str("database error"),
            (ErrorKind::Column, None) => f.write_str("database column missing or mistyped"),
            (ErrorKind::Name, None) => f.write_str("not a plain database name"),
        }
    }
}

// Debug is Display: a derived Debug is just as safe today, but this
// stays safe if a field is added.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for Error {}

// ---------------------------------------------------------------------------
// The pool

struct Inner {
    url: String,
    permits: Arc<Semaphore>,
    idle: Mutex<Vec<Client>>,
    /// The sweeper's login: its connections begin only for every owner.
    sweeper: bool,
}

impl Inner {
    fn new(url: String, max: usize, sweeper: bool) -> Arc<Inner> {
        Arc::new(Inner {
            url,
            permits: Arc::new(Semaphore::new(max.max(1))),
            idle: Mutex::new(Vec::new()),
            sweeper,
        })
    }
}

/// At most `max` connections to one database, reused; and, when given,
/// the sweeper's own few.
#[derive(Clone)]
pub struct Pool {
    inner: Arc<Inner>,
    sweeper: Option<Arc<Inner>>,
}

impl Pool {
    /// A pool for `url`; it connects only when a connection is asked for.
    pub fn new(url: impl Into<String>, max: usize) -> Pool {
        Pool {
            inner: Inner::new(url.into(), max, false),
            sweeper: None,
        }
    }

    /// The same pool with the sweeper's login at `url`, at most `max`
    /// connections (specs/086).
    pub fn with_sweeper(self, url: impl Into<String>, max: usize) -> Pool {
        Pool {
            sweeper: Some(Inner::new(url.into(), max, true)),
            ..self
        }
    }

    /// A connection: an idle one, or a new one; waits while `max` are out.
    pub async fn conn(&self) -> Result<Conn, Error> {
        Self::take(&self.inner).await
    }

    /// A connection on the sweeper's login, for a transaction for every
    /// owner. Only the core asks; a pool without that login refuses.
    pub(crate) async fn sweep(&self) -> Result<Conn, Error> {
        match &self.sweeper {
            Some(s) => Self::take(s).await,
            None => Err(Error::of(ErrorKind::Connect)),
        }
    }

    async fn take(inner: &Arc<Inner>) -> Result<Conn, Error> {
        let permit = inner
            .permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::of(ErrorKind::Connect))?;
        let reused = {
            let mut idle = inner.idle.lock().unwrap_or_else(|p| p.into_inner());
            idle.retain(|c| !c.is_closed());
            idle.pop()
        };
        let client = match reused {
            Some(c) => c,
            None => connect(&inner.url).await?,
        };
        Ok(Conn {
            client: Some(client),
            pool: inner.clone(),
            _permit: permit,
        })
    }
}

async fn connect(url: &str) -> Result<Client, Error> {
    let (client, connection) = tokio_postgres::connect(url, NoTls)
        .await
        .map_err(Error::from_pg)?;
    // The connection's error is dropped: it is seen as a closed client.
    tokio::spawn(async move {
        let _ = connection.await;
    });
    Ok(client)
}

/// A client outside any pool, for the test harness's admin work.
#[cfg(any(test, feature = "testing"))]
pub(crate) async fn connect_admin(url: &str) -> Result<Client, Error> {
    connect(url).await
}

/// One pooled connection. Dropped, its client goes back to the pool
/// (unless the connection closed) and its place is freed.
pub struct Conn {
    client: Option<Client>,
    pool: Arc<Inner>,
    // Dropped after `drop` has put the client back.
    _permit: OwnedSemaphorePermit,
}

impl Drop for Conn {
    fn drop(&mut self) {
        if let Some(c) = self.client.take()
            && !c.is_closed()
        {
            self.pool
                .idle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(c);
        }
    }
}

impl Conn {
    fn client(&mut self) -> &mut Client {
        self.client
            .as_mut()
            .expect("a connection holds its client until dropped")
    }

    /// Begins a transaction for `scope`. Dropped without `commit`, it
    /// rolls back; either way its settings end with it. One owner's on
    /// the gateway's login, every owner's on the sweeper's: the other
    /// pairs are refused before anything runs.
    pub async fn begin(&mut self, scope: Scope) -> Result<Tx<'_>, Error> {
        let sweeper = self.pool.sweeper;
        let owner = match (scope.0, sweeper) {
            (For::Owner(owner), false) => Some(owner),
            (For::AllOwners, true) => None,
            _ => return Err(Error::of(ErrorKind::Name)),
        };
        let tx = self.client().transaction().await.map_err(Error::from_pg)?;
        let mut zone = sesh_core::time::UTC.to_string();
        if let Some(owner) = &owner {
            // The owner, and their zone for every time this transaction
            // writes (specs/124 research R2).
            zone = tx
                .query_one("SELECT sesh_enter($1)", &[owner])
                .await
                .map_err(Error::from_pg)?
                .get(0);
        }
        Ok(Tx {
            tx,
            owner,
            zone,
            changed: std::sync::atomic::AtomicBool::new(false),
            woken: std::sync::Mutex::default(),
        })
    }

    /// One statement outside any owner's transaction, on a table the core
    /// owns that has no owner policy: the audit log. Only the core.
    pub(crate) async fn execute_core(
        &mut self,
        sql: &str,
        params: &Params<'_>,
    ) -> Result<u64, Error> {
        self.client()
            .execute(sql, params)
            .await
            .map_err(Error::from_pg)
    }

    /// As [`Conn::execute_core`], returning one row.
    pub(crate) async fn query_one_core(
        &mut self,
        sql: &str,
        params: &Params<'_>,
    ) -> Result<Row, Error> {
        self.client()
            .query_one(sql, params)
            .await
            .map_err(Error::from_pg)
    }

    /// The tables among `declared`, and every table in the current schema
    /// with an `owner` column but those in `exempt`, that lack forced
    /// row-level security with the `sesh_owner` policy (or don't exist),
    /// sorted.
    #[cfg_attr(not(test), allow(dead_code))] // the conformance test's
    pub(crate) async fn tables_without_owner_policy(
        &mut self,
        declared: &[&str],
        exempt: &[&str],
    ) -> Result<Vec<String>, Error> {
        let declared: Vec<String> = declared.iter().map(|s| s.to_string()).collect();
        let exempt: Vec<String> = exempt.iter().map(|s| s.to_string()).collect();
        let rows = self
            .client()
            .query(
                "WITH wanted AS (
                   SELECT unnest($1::text[]) AS name
                   UNION
                   SELECT c.relname::text FROM pg_class c
                   JOIN pg_namespace n ON n.oid = c.relnamespace
                   JOIN pg_attribute a ON a.attrelid = c.oid
                   WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p')
                     AND a.attname = 'owner' AND NOT a.attisdropped
                     AND NOT c.relname::text = ANY($2::text[])
                 )
                 SELECT w.name FROM wanted w
                 LEFT JOIN (pg_class c JOIN pg_namespace n
                   ON n.oid = c.relnamespace AND n.nspname = current_schema())
                   ON c.relname = w.name AND c.relkind IN ('r', 'p')
                 WHERE c.oid IS NULL OR NOT c.relrowsecurity OR NOT c.relforcerowsecurity
                   OR NOT EXISTS (SELECT 1 FROM pg_policy p
                                  WHERE p.polrelid = c.oid AND p.polname = 'sesh_owner')
                 ORDER BY 1",
                &[&declared, &exempt],
            )
            .await
            .map_err(Error::from_pg)?;
        rows.iter().map(|r| col(r, "name")).collect()
    }
}

// ---------------------------------------------------------------------------
// Who a transaction is for

enum For {
    Owner(String),
    AllOwners,
}

/// Who a transaction is for: one owner, or (the core only) all owners.
pub struct Scope(For);

impl Scope {
    /// One owner's rows. An empty name is refused: it would name nobody.
    pub fn owner(owner: &str) -> Result<Scope, Error> {
        if owner.is_empty() {
            return Err(Error::of(ErrorKind::Name));
        }
        Ok(Scope(For::Owner(owner.to_string())))
    }

    /// Every owner's rows: a sweep, the scheduler finding what is due.
    /// Only the core may ask for it (d24); no feature handler holds one.
    #[cfg_attr(not(test), allow(dead_code))] // the kernel's, from phase 2
    pub(crate) fn all_owners() -> Scope {
        Scope(For::AllOwners)
    }
}

/// An open transaction, for one owner or all. The core holds it; a
/// feature is given its [`Rows`].
pub struct Tx<'c> {
    tx: Transaction<'c>,
    owner: Option<String>,
    /// The owner's zone when it began (UTC for none, or all owners).
    zone: String,
    /// A statement that writes has run in it (contract §4: no model or
    /// outside call while a handler holds rows it has changed).
    changed: std::sync::atomic::AtomicBool,
    /// Who is woken once it has committed ([`Rows::wake`]): a rollback,
    /// or a commit that fails, wakes nobody (specs/117, ADR 0111 d4).
    woken: std::sync::Mutex<Vec<Arc<tokio::sync::Notify>>>,
}

impl<'c> Tx<'c> {
    /// What a feature's handler is given.
    pub fn rows(&self) -> Rows<'_> {
        Rows {
            tx: &self.tx,
            owner: self.owner.as_deref(),
            zone: &self.zone,
            changed: &self.changed,
            woken: &self.woken,
        }
    }

    pub async fn commit(self) -> Result<(), Error> {
        self.tx.commit().await.map_err(Error::from_pg)?;
        // What waits on what this transaction stored can read it now.
        for wake in self.woken.into_inner().unwrap_or_else(|p| p.into_inner()) {
            wake.notify_waiters();
        }
        Ok(())
    }

    pub async fn rollback(self) -> Result<(), Error> {
        self.tx.rollback().await.map_err(Error::from_pg)
    }
}

// ---------------------------------------------------------------------------
// What a feature holds

/// Statements within one transaction bound to its owner. There is no way
/// to reach the client or the transaction from here.
#[derive(Clone, Copy)]
pub struct Rows<'a> {
    tx: &'a Transaction<'a>,
    owner: Option<&'a str>,
    zone: &'a str,
    changed: &'a std::sync::atomic::AtomicBool,
    woken: &'a std::sync::Mutex<Vec<Arc<tokio::sync::Notify>>>,
}

/// Whether `sql` may write: anything but a plain `SELECT`.
fn writes(sql: &str) -> bool {
    let first: String = sql
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    !first.eq_ignore_ascii_case("select")
}

impl Rows<'_> {
    /// The owner the transaction is bound to; `None` for all owners.
    pub fn owner(&self) -> Option<&str> {
        self.owner
    }

    /// The owner's zone when the transaction began: the zone every time
    /// it writes takes (specs/124); UTC with none given, or all owners.
    pub fn zone(&self) -> &str {
        self.zone
    }

    /// Whether a statement that may write has run in this transaction.
    pub fn changed(&self) -> bool {
        self.changed.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Wakes whoever waits on `wake` once this transaction has
    /// committed, and not before: a waiter that reads then sees what it
    /// stored. Only the core registers one.
    pub(crate) fn wake(&self, wake: Arc<tokio::sync::Notify>) {
        self.woken
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(wake);
    }

    fn mark(&self, sql: &str) {
        if writes(sql) {
            self.changed
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    pub async fn query(&self, sql: &str, params: &Params<'_>) -> Result<Vec<Row>, Error> {
        self.mark(sql);
        self.tx.query(sql, params).await.map_err(Error::from_pg)
    }

    pub async fn query_opt(&self, sql: &str, params: &Params<'_>) -> Result<Option<Row>, Error> {
        self.mark(sql);
        self.tx.query_opt(sql, params).await.map_err(Error::from_pg)
    }

    pub async fn query_one(&self, sql: &str, params: &Params<'_>) -> Result<Row, Error> {
        self.mark(sql);
        self.tx.query_one(sql, params).await.map_err(Error::from_pg)
    }

    /// The number of rows changed.
    pub async fn execute(&self, sql: &str, params: &Params<'_>) -> Result<u64, Error> {
        self.mark(sql);
        self.tx.execute(sql, params).await.map_err(Error::from_pg)
    }

    /// Every row, each read into a `T` by column name.
    pub async fn all<T: FromRow>(&self, sql: &str, params: &Params<'_>) -> Result<Vec<T>, Error> {
        self.query(sql, params)
            .await?
            .iter()
            .map(T::from_row)
            .collect()
    }

    /// At most one row, read into a `T` by column name.
    pub async fn opt<T: FromRow>(
        &self,
        sql: &str,
        params: &Params<'_>,
    ) -> Result<Option<T>, Error> {
        self.query_opt(sql, params)
            .await?
            .as_ref()
            .map(T::from_row)
            .transpose()
    }
}

/// A feature's own struct, read from a row by column name (use [`col`]).
pub trait FromRow: Sized {
    fn from_row(row: &Row) -> Result<Self, Error>;
}

/// The column `name` of `row`, as a `T`.
pub fn col<'r, T: tokio_postgres::types::FromSql<'r>>(
    row: &'r Row,
    name: &str,
) -> Result<T, Error> {
    row.try_get(name).map_err(|_| Error::of(ErrorKind::Column))
}

/// A column that holds one word of a closed set, turned into the set's
/// value by `parse`: any other word is a column error, never a default
/// (ADR 0107 d1).
pub fn word<T>(row: &Row, name: &str, parse: impl Fn(&str) -> Option<T>) -> Result<T, Error> {
    let w: String = col(row, name)?;
    parse(&w).ok_or_else(|| Error::of(ErrorKind::Column))
}

/// As [`word`], for a column that may be null.
pub fn word_opt<T>(
    row: &Row,
    name: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>, Error> {
    let w: Option<String> = col(row, name)?;
    match w {
        Some(w) => parse(&w)
            .map(Some)
            .ok_or_else(|| Error::of(ErrorKind::Column)),
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Agent ids

/// An agent's id, bound to an agent column: every agent column is a
/// Postgres `uuid` (ADR 0073 d6). Binding an id that is not a UUID, as
/// `sesh agent add` writes one, fails before the query runs, so an agent
/// column holds nothing else.
#[derive(Clone, Copy, Debug)]
pub struct AgentRef<'a>(pub &'a str);

/// The agent column `name` of `row`, as the agents file writes the id:
/// lowercase, with hyphens.
pub fn agent_col(row: &Row, name: &str) -> Result<String, Error> {
    col::<AgentId>(row, name).map(|a| a.0)
}

/// As [`agent_col`], for a column that may be NULL (an action no agent
/// took).
pub fn agent_col_opt(row: &Row, name: &str) -> Result<Option<String>, Error> {
    col::<Option<AgentId>>(row, name).map(|a| a.map(|a| a.0))
}

fn uuid_bytes(id: &str) -> Option<[u8; 16]> {
    if !sesh_core::valid_agent_id(id) {
        return None;
    }
    let hex: Vec<u8> = id.bytes().filter(|&c| c != b'-').collect();
    let mut out = [0u8; 16];
    for (i, pair) in hex.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn uuid_text(b: &[u8]) -> Option<String> {
    let b: &[u8; 16] = b.try_into().ok()?;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Some(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

fn uuid_to_sql(
    id: &str,
    out: &mut bytes::BytesMut,
) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
    let b = uuid_bytes(id).ok_or("an agent id is a UUID")?;
    out.extend_from_slice(&b);
    Ok(IsNull::No)
}

impl ToSql for AgentRef<'_> {
    fn to_sql(
        &self,
        _: &Type,
        out: &mut bytes::BytesMut,
    ) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        uuid_to_sql(self.0, out)
    }
    fn accepts(ty: &Type) -> bool {
        *ty == Type::UUID
    }
    tokio_postgres::types::to_sql_checked!();
}

impl ToSql for AgentId {
    fn to_sql(
        &self,
        _: &Type,
        out: &mut bytes::BytesMut,
    ) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        uuid_to_sql(&self.0, out)
    }
    fn accepts(ty: &Type) -> bool {
        *ty == Type::UUID
    }
    tokio_postgres::types::to_sql_checked!();
}

impl<'a> FromSql<'a> for AgentId {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        uuid_text(raw)
            .map(AgentId)
            .ok_or_else(|| "a uuid is 16 bytes".into())
    }
    fn accepts(ty: &Type) -> bool {
        *ty == Type::UUID
    }
}

// ---------------------------------------------------------------------------
// The policy

/// The policy's condition. `NULLIF` matters: once a session has set
/// `sesh.owner`, even transaction-locally, Postgres reads it back as ''
/// (not NULL) after the transaction ends, so without it a later
/// transaction with no owner would see rows whose owner is ''. With it,
/// no owner set means NULL, and NULL admits nothing. Every owner's rows
/// are the sweeper's login's (specs/086): a role, which no statement on
/// the gateway's login can become, not a setting, which any could set.
fn owner_condition() -> String {
    format!(
        "owner = NULLIF(current_setting('sesh.owner', true), '') \
         OR current_user = '{}'",
        sesh_core::SWEEPER_DB_ROLE
    )
}

/// A plain identifier: lowercase letters, digits and underscores, not
/// starting with a digit, at most 63 bytes.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The statements that put one owner-scoped table under the owner: forced
/// row-level security and the one policy, `sesh_owner`, for every command.
pub fn owner_policy_sql(table: &str) -> Result<String, Error> {
    if !plain_name(table) {
        return Err(Error::of(ErrorKind::Name));
    }
    Ok(format!(
        "ALTER TABLE {table} ENABLE ROW LEVEL SECURITY;\n\
         ALTER TABLE {table} FORCE ROW LEVEL SECURITY;\n\
         DROP POLICY IF EXISTS sesh_owner ON {table};\n\
         CREATE POLICY sesh_owner ON {table} FOR ALL\n  \
         USING ({c})\n  \
         WITH CHECK ({c});\n\
         DO $$ BEGIN\n  \
         IF to_regproc('sesh_times_zone') IS NOT NULL AND EXISTS (\n    \
         SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema()\n    \
         AND table_name = '{table}' AND column_name LIKE '%\\_zone' AND length(column_name) > 5) THEN\n    \
         DROP TRIGGER IF EXISTS sesh_zone ON {table};\n    \
         CREATE TRIGGER sesh_zone BEFORE INSERT OR UPDATE ON {table}\n      \
         FOR EACH ROW EXECUTE FUNCTION sesh_times_zone();\n  \
         END IF;\nEND $$;\n",
        c = owner_condition()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use std::time::Duration;

    const NOTES: &str = "CREATE TABLE notes (
        id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        owner text NOT NULL,
        text text NOT NULL UNIQUE
    );
    CREATE TABLE loose (owner text NOT NULL, text text NOT NULL);";

    #[derive(Debug, PartialEq)]
    struct Note {
        owner: String,
        text: String,
    }

    impl FromRow for Note {
        fn from_row(row: &Row) -> Result<Self, Error> {
            Ok(Note {
                owner: col(row, "owner")?,
                text: col(row, "text")?,
            })
        }
    }

    async fn seeded() -> Pool {
        let pool = testing::database(NOTES, &["notes"]).await;
        let mut c = pool.conn().await.unwrap();
        for (owner, text) in [("ana", "ana's"), ("ben", "ben's"), ("ben", "ben's too")] {
            let tx = c.begin(Scope::owner(owner).unwrap()).await.unwrap();
            tx.rows()
                .execute(
                    "INSERT INTO notes (owner, text) VALUES ($1, $2)",
                    &[&owner, &text],
                )
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }
        pool
    }

    async fn count(rows: &Rows<'_>) -> i64 {
        rows.query_one("SELECT count(*) AS n FROM notes", &[])
            .await
            .unwrap()
            .get("n")
    }

    #[test]
    fn the_policy_is_only_written_for_a_plain_name() {
        assert!(owner_policy_sql("memories_2").is_ok());
        for bad in [
            "",
            "Notes",
            "notes; DROP TABLE x",
            "2notes",
            "no-tes",
            "a\"b",
        ] {
            assert_eq!(owner_policy_sql(bad).unwrap_err().kind(), ErrorKind::Name);
        }
        let sql = owner_policy_sql("notes").unwrap();
        assert!(sql.contains("FORCE ROW LEVEL SECURITY"));
        assert!(sql.contains("USING (") && sql.contains("WITH CHECK ("));
    }

    #[tokio::test]
    async fn a_statement_without_an_owner_clause_sees_only_its_owner() {
        let pool = seeded().await;
        let mut c = pool.conn().await.unwrap();
        let tx = c.begin(Scope::owner("ben").unwrap()).await.unwrap();
        let rows = tx.rows();
        assert_eq!(rows.owner(), Some("ben"));
        let notes: Vec<Note> = rows
            .all("SELECT owner, text FROM notes ORDER BY text", &[])
            .await
            .unwrap();
        assert_eq!(
            notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["ben's", "ben's too"]
        );
        assert!(notes.iter().all(|n| n.owner == "ben"));
        // An update and a delete with no owner clause touch ben's rows only.
        assert_eq!(
            rows.execute("UPDATE notes SET text = text || '!'", &[])
                .await
                .unwrap(),
            2
        );
        assert_eq!(rows.execute("DELETE FROM notes", &[]).await.unwrap(), 2);
        tx.commit().await.unwrap();
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let ana: Option<Note> = tx.rows().opt("SELECT * FROM notes", &[]).await.unwrap();
        assert_eq!(ana.unwrap().text, "ana's");
    }

    #[tokio::test]
    async fn an_insert_naming_another_owner_is_refused() {
        let pool = seeded().await;
        let mut c = pool.conn().await.unwrap();
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let e = tx
            .rows()
            .execute(
                "INSERT INTO notes (owner, text) VALUES ('ben', 'planted')",
                &[],
            )
            .await
            .unwrap_err();
        assert!(e.is_refused(), "{e}");
        drop(tx);
        // Nor can an update move a row to another owner.
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let e = tx
            .rows()
            .execute("UPDATE notes SET owner = 'ben'", &[])
            .await
            .unwrap_err();
        assert!(e.is_refused(), "{e}");
    }

    #[tokio::test]
    async fn a_transaction_with_no_owner_sees_nothing() {
        let pool = seeded().await;
        let mut c = pool.conn().await.unwrap();
        // First a transaction for an owner, so the setting exists in the
        // session and reads back as '' afterwards; a row with owner ''
        // must still not be seen.
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        tx.commit().await.unwrap();
        let client = c.client();
        let tx = client.transaction().await.unwrap();
        // No row can be added with no owner set, not even an empty one.
        assert!(
            tx.execute("INSERT INTO notes (owner, text) VALUES ('', 'x')", &[])
                .await
                .is_err()
        );
        drop(tx);
        let tx = client.transaction().await.unwrap();
        let n: i64 = tx
            .query_one("SELECT count(*) FROM notes", &[])
            .await
            .unwrap()
            .get(0);
        assert_eq!(n, 0);
        assert!(Scope::owner("").is_err());
    }

    const TIMES: &str = "CREATE TABLE whereabouts (owner text PRIMARY KEY, zone text);
    CREATE TABLE times (
        owner text NOT NULL,
        id int NOT NULL,
        made_at bigint,
        made_at_zone text,
        PRIMARY KEY (owner, id)
    );";

    async fn zone_of(rows: &Rows<'_>, id: i32) -> Option<String> {
        rows.query_one("SELECT made_at_zone FROM times WHERE id = $1", &[&id])
            .await
            .unwrap()
            .get(0)
    }

    #[tokio::test]
    async fn each_time_gets_the_zone_of_its_owner() {
        // specs/124 research R2: the database fills each time's zone from
        // the owner's, set when their transaction begins.
        let pool = testing::database(TIMES, &["whereabouts", "times"]).await;
        let mut c = pool.conn().await.unwrap();
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        tx.rows()
            .execute(
                "INSERT INTO whereabouts VALUES ('ana', 'America/New_York')",
                &[],
            )
            .await
            .unwrap();
        tx.commit().await.unwrap();

        // 2026-12-27 19:11 UTC.
        let t: i64 = 1_798_398_660;
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let rows = tx.rows();
        rows.execute(
            "INSERT INTO times (owner, id, made_at) VALUES ('ana', 1, $1)",
            &[&t],
        )
        .await
        .unwrap();
        assert_eq!(
            zone_of(&rows, 1).await.as_deref(),
            Some("-05:00[America/New_York]")
        );
        // A writer's own zone is kept.
        rows.execute(
            "INSERT INTO times VALUES ('ana', 2, $1, '+09:00[Asia/Tokyo]')",
            &[&t],
        )
        .await
        .unwrap();
        assert_eq!(
            zone_of(&rows, 2).await.as_deref(),
            Some("+09:00[Asia/Tokyo]")
        );
        // A time set again gets the zone again; a cleared one loses it.
        rows.execute("UPDATE times SET made_at = $1 WHERE id = 2", &[&(t + 1)])
            .await
            .unwrap();
        assert_eq!(
            zone_of(&rows, 2).await.as_deref(),
            Some("-05:00[America/New_York]")
        );
        rows.execute("UPDATE times SET made_at = NULL WHERE id = 1", &[])
            .await
            .unwrap();
        assert_eq!(zone_of(&rows, 1).await, None);
        // A statement that changes nothing of a time leaves its zone.
        rows.execute(
            "UPDATE times SET made_at_zone = '+01:00[Europe/Paris]' WHERE id = 2",
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            zone_of(&rows, 2).await.as_deref(),
            Some("+01:00[Europe/Paris]")
        );
        tx.commit().await.unwrap();

        // Someone who gave no zone: UTC.
        let tx = c.begin(Scope::owner("ben").unwrap()).await.unwrap();
        let rows = tx.rows();
        rows.execute(
            "INSERT INTO times (owner, id, made_at) VALUES ('ben', 3, $1)",
            &[&t],
        )
        .await
        .unwrap();
        assert_eq!(zone_of(&rows, 3).await.as_deref(), Some("+00:00[UTC]"));
        tx.commit().await.unwrap();

        // Every owner's sweep is no one's: UTC.
        let mut s = pool.sweep().await.unwrap();
        let tx = s.begin(Scope::all_owners()).await.unwrap();
        tx.rows()
            .execute("UPDATE times SET made_at = $1 WHERE id = 2", &[&(t + 2)])
            .await
            .unwrap();
        assert_eq!(zone_of(&tx.rows(), 2).await.as_deref(), Some("+00:00[UTC]"));
    }

    #[tokio::test]
    async fn a_sweep_sees_every_owner() {
        let pool = seeded().await;
        let mut c = pool.sweep().await.unwrap();
        let tx = c.begin(Scope::all_owners()).await.unwrap();
        assert_eq!(tx.rows().owner(), None);
        assert_eq!(count(&tx.rows()).await, 3);
    }

    #[tokio::test]
    async fn the_gateway_login_cannot_see_every_owner() {
        // specs/086: every owner's rows are the sweeper login's alone, so
        // a statement on the gateway's own login that sets any setting
        // still sees one owner's rows, or none.
        let pool = seeded().await;
        let mut c = pool.conn().await.unwrap();
        assert!(c.begin(Scope::all_owners()).await.is_err());
        let client = c.client();
        let tx = client.transaction().await.unwrap();
        tx.batch_execute("SELECT set_config('sesh.all_owners', 'on', true)")
            .await
            .unwrap();
        let n: i64 = tx
            .query_one("SELECT count(*) FROM notes", &[])
            .await
            .unwrap()
            .get(0);
        assert_eq!(n, 0, "no owner set, and no switch for every owner");
        tx.batch_execute("SELECT set_config('sesh.owner', 'ana', true)")
            .await
            .unwrap();
        let n: i64 = tx
            .query_one("SELECT count(*) FROM notes", &[])
            .await
            .unwrap()
            .get(0);
        assert_eq!(n, 1, "only ana's");
        let became = tx
            .batch_execute(&format!("SET LOCAL ROLE {}", sesh_core::SWEEPER_DB_ROLE))
            .await;
        assert!(
            became.is_err(),
            "the gateway's login can't become the sweeper"
        );
    }

    #[tokio::test]
    async fn a_sweep_connection_is_for_every_owner_only() {
        let pool = seeded().await;
        let mut c = pool.sweep().await.unwrap();
        assert!(c.begin(Scope::owner("ana").unwrap()).await.is_err());
    }

    #[tokio::test]
    async fn a_pool_without_the_sweeper_login_refuses_a_sweep() {
        let pool = seeded().await;
        let plain = Pool::new(pool.inner.url.clone(), 1);
        assert!(plain.sweep().await.is_err());
    }

    #[tokio::test]
    async fn the_owner_does_not_reach_the_next_transaction() {
        let pool = seeded().await;
        let small = pool.clone();
        // Committed and dropped: neither leaves its owner on the
        // connection.
        {
            let mut c = small.conn().await.unwrap();
            let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
            assert_eq!(count(&tx.rows()).await, 1);
            tx.commit().await.unwrap();
            let tx = c.begin(Scope::owner("ben").unwrap()).await.unwrap();
            drop(tx);
        }
        let mut c = pool.conn().await.unwrap();
        let client = c.client();
        let tx = client.transaction().await.unwrap();
        let row = tx
            .query_one(
                "SELECT current_setting('sesh.owner', true) AS o,
                        (SELECT count(*) FROM notes) AS n",
                &[],
            )
            .await
            .unwrap();
        let o: Option<String> = row.get("o");
        let n: i64 = row.get("n");
        assert!(o.unwrap_or_default().is_empty());
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn a_table_without_the_policy_is_found() {
        let pool = testing::database(NOTES, &["notes"]).await;
        let mut c = pool.conn().await.unwrap();
        assert_eq!(
            c.tables_without_owner_policy(&["notes"], &[])
                .await
                .unwrap(),
            ["loose"]
        );
        assert_eq!(
            c.tables_without_owner_policy(&["notes", "missing"], &[])
                .await
                .unwrap(),
            ["loose", "missing"]
        );
        // A table the core exempts (the audit log) is not asked for.
        assert!(
            c.tables_without_owner_policy(&["notes"], &["loose"])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn an_error_carries_none_of_the_rows_content() {
        let pool = seeded().await;
        let mut c = pool.conn().await.unwrap();
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let secret_ish = "ana's";
        let e = tx
            .rows()
            .execute(
                "INSERT INTO notes (owner, text) VALUES ('ana', $1)",
                &[&secret_ish],
            )
            .await
            .unwrap_err();
        assert!(e.is_unique_violation());
        drop(tx);
        for shown in [e.to_string(), format!("{e:?}")] {
            assert_eq!(shown, "database error 23505 (integrity constraint)");
            assert!(!shown.contains("ana") && !shown.contains("notes"));
        }
        // A column read under the wrong name or type says nothing either.
        let row = c
            .begin(Scope::owner("ana").unwrap())
            .await
            .unwrap()
            .rows()
            .query_one("SELECT text FROM notes", &[])
            .await
            .unwrap();
        assert_eq!(
            col::<i64>(&row, "text").unwrap_err().kind(),
            ErrorKind::Column
        );
    }

    #[tokio::test]
    async fn the_pool_hands_out_at_most_max_and_reuses_them() {
        let pool = testing::database_max(NOTES, &["notes"], 2).await;
        async fn backend(c: &mut Conn) -> i32 {
            c.client()
                .query_one("SELECT pg_backend_pid()", &[])
                .await
                .unwrap()
                .get(0)
        }
        let mut a = pool.conn().await.unwrap();
        let mut b = pool.conn().await.unwrap();
        // A third waits while two are out.
        let mut first = vec![backend(&mut a).await, backend(&mut b).await];
        first.sort();
        assert!(
            tokio::time::timeout(Duration::from_millis(200), pool.conn())
                .await
                .is_err(),
            "a third connection was handed out"
        );
        drop(a);
        let mut c = tokio::time::timeout(Duration::from_secs(5), pool.conn())
            .await
            .expect("a freed place is handed out")
            .unwrap();
        drop(b);
        let mut d = pool.conn().await.unwrap();
        let mut again = vec![backend(&mut c).await, backend(&mut d).await];
        again.sort();
        assert_eq!(first, again, "the same two connections are reused");
    }

    #[tokio::test]
    async fn an_agent_id_is_a_uuid_both_ways_and_nothing_else_binds() {
        // ADR 0073 d6: an agent column is a Postgres uuid, bound from and
        // read back as the agents file's lowercase, hyphenated id.
        let pool = testing::database(
            "CREATE TABLE seen (owner text NOT NULL, agent uuid NOT NULL);",
            &["seen"],
        )
        .await;
        let id = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
        let mut c = pool.conn().await.unwrap();
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let rows = tx.rows();
        rows.execute(
            "INSERT INTO seen (owner, agent) VALUES ($1, $2)",
            &[&"ana", &AgentRef(id)],
        )
        .await
        .unwrap();
        let got = rows
            .query_one(
                "SELECT agent FROM seen WHERE agent = $1",
                &[&AgentId(id.into())],
            )
            .await
            .unwrap();
        assert_eq!(agent_col(&got, "agent").unwrap(), id);
        for bad in [
            "a1",
            "",
            "sesh",
            "0A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D",
            "0a1b2c3d4e5f4a6b8c7d9e0f1a2b3c4d",
            "{0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d}",
            "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d ",
        ] {
            assert!(
                rows.execute(
                    "INSERT INTO seen (owner, agent) VALUES ($1, $2)",
                    &[&"ana", &AgentRef(bad)],
                )
                .await
                .is_err(),
                "{bad:?} bound"
            );
        }
        assert_eq!(uuid_text(&[0; 15]), None);
    }

    /// A wake-up armed now, and whether it has fired.
    fn armed(
        n: &Arc<tokio::sync::Notify>,
    ) -> std::pin::Pin<Box<tokio::sync::futures::Notified<'_>>> {
        let mut w = Box::pin(n.notified());
        w.as_mut().enable();
        w
    }

    async fn fired(w: std::pin::Pin<Box<tokio::sync::futures::Notified<'_>>>) -> bool {
        tokio::time::timeout(Duration::from_millis(50), w)
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn a_transactions_wake_ups_fire_when_it_commits_and_only_then() {
        // specs/117 FR-020 (data-model.md, "The transaction's wake-ups").
        let pool = seeded().await;
        let (one, two) = (
            Arc::new(tokio::sync::Notify::new()),
            Arc::new(tokio::sync::Notify::new()),
        );
        let mut c = pool.conn().await.unwrap();
        // Registered, not yet committed: nobody is woken.
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let (w1, w2) = (armed(&one), armed(&two));
        tx.rows().wake(one.clone());
        tx.rows().wake(two.clone());
        let early = armed(&one);
        assert!(!fired(early).await, "woken before the commit");
        // Committed: each is woken.
        tx.commit().await.unwrap();
        assert!(
            fired(w1).await && fired(w2).await,
            "not woken at the commit"
        );
        // Rolled back, and dropped: none.
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let w = armed(&one);
        tx.rows().wake(one.clone());
        tx.rollback().await.unwrap();
        assert!(!fired(w).await, "woken by a rollback");
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let w = armed(&one);
        tx.rows().wake(one.clone());
        drop(tx);
        assert!(!fired(w).await, "woken by a dropped transaction");
    }
}
