//! The gateway's one way to Postgres (#25; AGENTS.md: each adopted
//! component is reached through exactly one module). The audit log,
//! approvals and memory each hold a [`Db`] and run their own SQL through
//! it; only this module connects, and it reconnects after a connection
//! closes.

use tokio::sync::{Mutex, MutexGuard};
use tokio_postgres::{Client, NoTls};

/// A lazily opened connection to the gateway's database.
pub struct Db {
    url: String,
    client: Mutex<Option<Client>>,
}

/// A locked, connected client: deref with `.as_ref().expect("connected")`,
/// and pass each result to [`Db::done`].
pub type Conn<'a> = MutexGuard<'a, Option<Client>>;

impl Db {
    pub fn new(url: String) -> Self {
        Db {
            url,
            client: Mutex::new(None),
        }
    }

    /// The client, connecting first if there is none.
    /// The highest schema version `sesh up` recorded, if any (specs/017):
    /// none for a stack from before versions.
    pub async fn stored_schema(&self) -> anyhow::Result<Option<u32>> {
        let mut g = self.lock().await?;
        let res = {
            let c = g.as_ref().expect("connected");
            c.query_one(
                "SELECT CASE WHEN to_regclass('public.schema_version') IS NULL THEN NULL ELSE (SELECT max(version) FROM schema_version) END",
                &[],
            )
            .await
        };
        let row = Db::done(&mut g, res)?;
        Ok(row.get::<_, Option<i32>>(0).map(|v| v as u32))
    }

    pub async fn lock(&self) -> Result<Conn<'_>, tokio_postgres::Error> {
        let mut guard = self.client.lock().await;
        if guard.is_none() {
            let (c, conn) = tokio_postgres::connect(&self.url, NoTls).await?;
            tokio::spawn(async move {
                let _ = conn.await;
            });
            *guard = Some(c);
        }
        Ok(guard)
    }

    /// Hands back a result, dropping a closed connection so the next call
    /// reconnects.
    pub fn done<T>(
        guard: &mut Conn<'_>,
        r: Result<T, tokio_postgres::Error>,
    ) -> Result<T, tokio_postgres::Error> {
        if let Err(e) = &r
            && e.is_closed()
        {
            **guard = None;
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_unreachable_database_is_an_error_not_a_panic() {
        let db = Db::new("postgresql://u:p@127.0.0.1:9/none?connect_timeout=2".into());
        assert!(db.lock().await.is_err());
        assert!(db.lock().await.is_err(), "and again, without poisoning");
    }
}

/// Whether this gateway may run against the stored schema (specs/017 FR-009):
/// never against one newer than its own.
pub fn schema_ok(stored: Option<u32>) -> Result<(), String> {
    match stored {
        Some(v) if v > sesh_core::SCHEMA_VERSION => Err(format!(
            "stored schema {v} is newer than this gateway (schema {}): use the matching gateway image",
            sesh_core::SCHEMA_VERSION
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod schema_tests {
    #[test]
    fn a_newer_schema_is_refused() {
        let have = sesh_core::SCHEMA_VERSION;
        assert!(super::schema_ok(None).is_ok(), "before versions");
        assert!(super::schema_ok(Some(have)).is_ok());
        let e = super::schema_ok(Some(have + 1)).unwrap_err();
        assert!(e.contains("newer than this gateway"), "{e}");
    }
}
