//! First sign-in links (specs/123 research R4): the operator asks for one
//! through the admin port (`sesh user add`, `sesh user link`), and the
//! person opens it once, within a day, to set a password or make a
//! passkey. The token is in the link's fragment, so no server's log sees
//! it; the gateway keeps its hash. A newer link replaces every open one
//! of the person's; spending one signs in, in the same transaction.

use super::{Refused, plain_token, token_hash};
use crate::audit::{Outcome as Logged, Who};
use crate::cx::Owner;
use crate::data::{Error, Rows, Scope};
use crate::kernel::Kernel;

/// How long a link lasts: a day.
pub const LASTS_SECS: i64 = 86_400;

/// The path of the chat app that opens a link, before its fragment.
pub const PATH: &str = "/first#";

impl Kernel {
    /// A new first sign-in link's token for `owner`, ending every open
    /// one of theirs: the operator's (`sesh user link`).
    pub async fn first_link(&self, owner: &Owner) -> Result<String, Refused> {
        if self.directory.user(owner.as_str()).is_none() {
            return Err(Refused::NotFound);
        }
        let token = super::new_token();
        let hash = token_hash(&token);
        let now = self.now();
        let e = self.signin_row(Who::Operator, Some(owner), "first-link");
        let made = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
            tx.rows()
                .execute("DELETE FROM first_links WHERE spent_at IS NULL", &[])
                .await?;
            tx.rows()
                .execute(
                    "INSERT INTO first_links (token_hash, owner, made_at, ends_at) \
                     VALUES ($1, $2, $3, $4)",
                    &[&hash, &owner.0, &now, &(now + LASTS_SECS)],
                )
                .await?;
            tx.commit().await
        };
        self.audit
            .step(e, made, |r| match r {
                Ok(_) => (Logged::Allowed, None),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??;
        Ok(token)
    }

    /// Whose open first link `token` is; [`Refused::Link`] for one that
    /// is spent, past its day, replaced or unknown, alike.
    pub async fn first_link_owner(&self, token: &str) -> Result<Owner, Refused> {
        if !plain_token(token) {
            return Err(Refused::Link);
        }
        let hash = token_hash(token);
        let now = self.now();
        let row = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            tx.rows()
                .query_opt(
                    "SELECT owner FROM first_links WHERE token_hash = $1 \
                     AND spent_at IS NULL AND ends_at > $2",
                    &[&hash, &now],
                )
                .await
        }
        .await?;
        let Some(r) = row else {
            return Err(Refused::Link);
        };
        let owner = Owner(r.get("owner"));
        if self.directory.user(owner.as_str()).is_none() {
            return Err(Refused::Link);
        }
        Ok(owner)
    }

    /// Spends `token`'s link in `owner`'s transaction `rows`, first of
    /// all: false if another use won it, or it is no longer open.
    pub(crate) async fn spend_link(&self, rows: &Rows<'_>, token: &str) -> Result<bool, Error> {
        let now = self.now();
        let n = rows
            .execute(
                "UPDATE first_links SET spent_at = $2 WHERE token_hash = $1 \
                 AND spent_at IS NULL AND ends_at > $2",
                &[&token_hash(token), &now],
            )
            .await?;
        Ok(n == 1)
    }

    /// Sets the person's first password through their link, spending it,
    /// and signs them in; the sign-in's token.
    pub async fn first_password(
        &self,
        token: &str,
        password: &str,
        device: &str,
    ) -> Result<String, Refused> {
        let owner = self.first_link_owner(token).await?;
        if !super::password::acceptable(password) {
            return Err(Refused::Weak);
        }
        let hash = self.hashed(password).await?;
        let id = sesh_core::util::random_hex(16).map_err(|_| Refused::Down)?;
        let now = self.now();
        let e = self.signin_row(Who::Person, Some(&owner), "first-password");
        let set = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
            let rows = tx.rows();
            if !self.spend_link(&rows, token).await? {
                return Ok(None);
            }
            let changed = rows
                .execute(
                    "UPDATE signin_methods SET hash = $1, added_at = $2, used_at = $2 \
                     WHERE kind = 'password'",
                    &[&hash, &now],
                )
                .await?;
            if changed == 0 {
                rows.execute(
                    "INSERT INTO signin_methods (id, owner, kind, hash, added_at, used_at) \
                     VALUES ($1, $2, 'password', $3, $4, $4)",
                    &[&id, &owner.0, &hash, &now],
                )
                .await?;
            }
            // A new link is how a person gets back in: no sign-in made
            // before it outlives it.
            end_all(&rows, now).await?;
            let t = self.begin_signin(&rows, &owner, device).await?;
            tx.commit().await?;
            Ok::<_, Error>(Some(t))
        };
        let done = self
            .audit
            .step(e, set, |r| match r {
                Ok(Some(_)) => (Logged::Allowed, None),
                Ok(None) => (Logged::Refused, Some("link spent".into())),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??;
        done.ok_or(Refused::Link)
    }
}

/// Ends every sign-in of the transaction's owner, at `now`.
pub(crate) async fn end_all(rows: &crate::data::Rows<'_>, now: i64) -> Result<u64, Error> {
    rows.execute(
        "UPDATE signins SET ended_at = $1 WHERE ended_at IS NULL",
        &[&now],
    )
    .await
}
