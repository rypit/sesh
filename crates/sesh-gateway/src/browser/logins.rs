//! Which sites a person has a login stored for (specs/033 US5; schema
//! 10, `site_logins`). The secret store keeps a login under a hash of
//! its owner and site, so it can't say what it holds; this table can.
//! It holds a host name, when it was saved and by whom: never a login.
//! A login stored before this table existed isn't listed until it is
//! saved again.

use sesh_core::util::Locked;
use std::sync::Mutex;

/// One stored login, as its owner's card lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteLogin {
    pub site: String,
    pub saved_at: u64,
    /// `person` (a card or form the person filled) or `operator`.
    pub saved_by: String,
}

pub enum Logins {
    Postgres { db: crate::db::Db },
    Memory(Mutex<Vec<(String, SiteLogin)>>),
}

impl Default for Logins {
    fn default() -> Self {
        Logins::Memory(Mutex::default())
    }
}

impl Logins {
    pub fn postgres(url: String) -> Self {
        Logins::Postgres {
            db: crate::db::Db::new(url),
        }
    }

    /// A login for `owner` on `site` was stored.
    pub async fn saved(&self, owner: &str, site: &str, by: &str, at: u64) -> anyhow::Result<()> {
        match self {
            Logins::Memory(m) => {
                let mut m = m.locked();
                m.retain(|(o, l)| !(o == owner && l.site == site));
                m.push((
                    owner.into(),
                    SiteLogin {
                        site: site.into(),
                        saved_at: at,
                        saved_by: by.into(),
                    },
                ));
                Ok(())
            }
            Logins::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.execute(
                        "INSERT INTO site_logins (owner, site, saved_at, saved_by) VALUES ($1, $2, $3, $4) \
                         ON CONFLICT (owner, site) DO UPDATE SET saved_at = $3, saved_by = $4",
                        &[&owner, &site, &(at as i64), &by],
                    )
                    .await
                };
                crate::db::Db::done(&mut g, res)?;
                Ok(())
            }
        }
    }

    /// `owner`'s stored logins, by site.
    pub async fn list(&self, owner: &str) -> anyhow::Result<Vec<SiteLogin>> {
        let mut out = match self {
            Logins::Memory(m) => m
                .locked()
                .iter()
                .filter(|(o, _)| o == owner)
                .map(|(_, l)| l.clone())
                .collect::<Vec<_>>(),
            Logins::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.query(
                        "SELECT site, saved_at, saved_by FROM site_logins WHERE owner = $1",
                        &[&owner],
                    )
                    .await
                };
                crate::db::Db::done(&mut g, res)?
                    .iter()
                    .map(|r| SiteLogin {
                        site: r.get(0),
                        saved_at: r.get::<_, i64>(1) as u64,
                        saved_by: r.get(2),
                    })
                    .collect()
            }
        };
        out.sort_by(|a, b| a.site.cmp(&b.site));
        Ok(out)
    }

    /// Whether `owner` has a login listed for `site`.
    pub async fn has(&self, owner: &str, site: &str) -> anyhow::Result<bool> {
        Ok(self.list(owner).await?.iter().any(|l| l.site == site))
    }

    /// `owner`'s login for `site` is gone.
    pub async fn remove(&self, owner: &str, site: &str) -> anyhow::Result<()> {
        match self {
            Logins::Memory(m) => {
                m.locked().retain(|(o, l)| !(o == owner && l.site == site));
                Ok(())
            }
            Logins::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.execute(
                        "DELETE FROM site_logins WHERE owner = $1 AND site = $2",
                        &[&owner, &site],
                    )
                    .await
                };
                crate::db::Db::done(&mut g, res)?;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_list_is_one_owners_and_holds_no_login() {
        let l = Logins::default();
        l.saved("ana", "b.org", "person", 5).await.unwrap();
        l.saved("ana", "a.org", "operator", 6).await.unwrap();
        l.saved("ben", "a.org", "person", 7).await.unwrap();
        l.saved("ana", "b.org", "operator", 9).await.unwrap();
        let ana = l.list("ana").await.unwrap();
        assert_eq!(
            ana.iter()
                .map(|x| (x.site.as_str(), x.saved_at, x.saved_by.as_str()))
                .collect::<Vec<_>>(),
            vec![("a.org", 6, "operator"), ("b.org", 9, "operator")]
        );
        l.remove("ana", "a.org").await.unwrap();
        assert!(!l.has("ana", "a.org").await.unwrap());
        assert!(l.has("ben", "a.org").await.unwrap(), "ben's stays");
    }
}
