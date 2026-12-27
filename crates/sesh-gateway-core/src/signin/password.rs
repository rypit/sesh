//! Passwords (specs/123 research R3): Argon2id with OWASP's minimum
//! (19 MiB, two passes, one lane), a 16-byte salt, kept as its PHC
//! string; at least [`PASSWORD_MIN`](super::PASSWORD_MIN) characters.
//! A sign-in compares in constant time, hashes even for a user name
//! that doesn't exist, and answers alike for any wrong part.

use super::{PASSWORD_MAX, PASSWORD_MIN, Refused, SignedIn, slow_keys};
use crate::audit::{Outcome as Logged, Who};
use crate::cx::Owner;
use crate::data::Scope;
use crate::kernel::Kernel;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

/// A hash no password matches, compared against when the user name is
/// unknown, so that it takes as long as a known one.
const NOBODY: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2VzaC1ub2JvZHktc2FsdA$8x3l4OfyH0dz5YrdTt4pSCSd0P8DkLyb3mfIoL1fXcQ";

#[cfg(test)]
pub(crate) const NOBODY_FOR_TESTS: &str = NOBODY;

fn argon() -> argon2::Argon2<'static> {
    // m = 19 MiB, t = 2, p = 1: argon2's own default, OWASP's minimum.
    argon2::Argon2::default()
}

/// Whether `p` may be a new password.
pub fn acceptable(p: &str) -> bool {
    (PASSWORD_MIN..=PASSWORD_MAX).contains(&p.chars().count())
}

/// `p`'s hash, as kept: an Argon2id PHC string with a fresh salt.
pub fn hash(p: &str) -> Result<String, Refused> {
    let salt = sesh_core::util::random_bytes(16).map_err(|_| Refused::Down)?;
    argon()
        .hash_password_with_salt(p.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| Refused::Down)
}

/// Whether `p` is the password `hash` was made from.
pub fn matches(p: &str, hash: &str) -> bool {
    p.len() <= PASSWORD_MAX * 4 && argon().verify_password(p.as_bytes(), hash).is_ok()
}

/// The most password hashes, made or checked, at once: each holds
/// 19 MiB, so a burst of sign-ins can't take the gateway's memory.
pub const ARGON_AT_ONCE: usize = 4;

impl Kernel {
    /// [`matches`] off the async threads (a hash takes tens of
    /// milliseconds of work), one of [`ARGON_AT_ONCE`];
    /// [`Refused::Slowed`] while they all run.
    async fn checked(&self, p: &str, hash: String) -> Result<bool, Refused> {
        let _turn = self.argon.try_acquire().map_err(|_| Refused::Slowed(1))?;
        let p = p.to_string();
        Ok(tokio::task::spawn_blocking(move || matches(&p, &hash))
            .await
            .unwrap_or(false))
    }

    /// [`hash`] off the async threads, as [`Kernel::checked`] is.
    pub(crate) async fn hashed(&self, p: &str) -> Result<String, Refused> {
        let _turn = self.argon.try_acquire().map_err(|_| Refused::Slowed(1))?;
        let p = p.to_string();
        tokio::task::spawn_blocking(move || hash(&p))
            .await
            .map_err(|_| Refused::Down)?
    }
}

impl Kernel {
    /// Signs `user` in with `password` from `client`; the new sign-in's
    /// token. Wrong and unknown answer alike, after the same work;
    /// while the name or the client is slowed, nothing is checked.
    pub async fn sign_in_password(
        &self,
        user: &str,
        password: &str,
        client: &str,
        device: &str,
    ) -> Result<String, Refused> {
        let now = self.now();
        let keys = slow_keys(user, client);
        let wait = self.signins.wait(&keys, now);
        if wait > 0 {
            self.signin_refused(None, "password", "slowed").await;
            return Err(Refused::Slowed(wait));
        }
        let known = sesh_core::valid_user_name(user) && self.directory.user(user).is_some();
        let kept = if known {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(user)?).await?;
            tx.rows()
                .query_opt(
                    "SELECT hash FROM signin_methods WHERE kind = 'password'",
                    &[],
                )
                .await?
                .map(|r| r.get::<_, String>("hash"))
        } else {
            None
        };
        let have = kept.is_some();
        let ok = self
            .checked(password, kept.unwrap_or_else(|| NOBODY.into()))
            .await?
            && have;
        if !ok {
            self.signins.failed(&keys, now);
            self.signin_refused(None, "password", "signin-failed").await;
            return Err(Refused::Wrong);
        }
        self.signins.cleared(&keys);
        let owner = Owner(user.to_string());
        let e = self.signin_row(Who::Person, Some(&owner), "password");
        let begun = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
            tx.rows()
                .execute(
                    "UPDATE signin_methods SET used_at = $1 WHERE kind = 'password'",
                    &[&now],
                )
                .await?;
            let token = self.begin_signin(&tx.rows(), &owner, device).await?;
            tx.commit().await?;
            Ok::<_, crate::data::Error>(token)
        };
        self.audit
            .step(e, begun, |r| match r {
                Ok(_) => (Logged::Allowed, None),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)?
            .map_err(Refused::from)
    }

    /// Sets the person's password, or changes it: a change asks for the
    /// current one, or a check of theirs in the last ten minutes. Every
    /// other sign-in of theirs ends.
    pub async fn set_password(
        &self,
        s: &SignedIn,
        current: Option<&str>,
        new: &str,
    ) -> Result<(), Refused> {
        if !acceptable(new) {
            return Err(Refused::Weak);
        }
        let now = self.now();
        let kept = {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(s.owner.as_str())?).await?;
            tx.rows()
                .query_opt(
                    "SELECT hash FROM signin_methods WHERE kind = 'password'",
                    &[],
                )
                .await?
                .map(|r| r.get::<_, String>("hash"))
        };
        // The current password is guessed no faster than at sign-in.
        let keys = vec![format!("u:{}", s.owner.as_str())];
        let wait = self.signins.wait(&keys, now);
        if wait > 0 && current.is_some() {
            self.signin_refused(Some(&s.owner), "set-password", "slowed")
                .await;
            return Err(Refused::Slowed(wait));
        }
        let proven = match (&kept, current) {
            (Some(h), Some(c)) => self.checked(c, h.clone()).await?,
            _ => s.fresh(now),
        };
        if !proven {
            let why = if current.is_some() {
                self.signins.failed(&keys, now);
                "signin-failed"
            } else {
                "not checked"
            };
            self.signin_refused(Some(&s.owner), "set-password", why)
                .await;
            return Err(if current.is_some() {
                Refused::Wrong
            } else {
                Refused::Fresh
            });
        }
        if current.is_some() {
            self.signins.cleared(&keys);
        }
        let new_hash = self.hashed(new).await?;
        let id = sesh_core::util::random_hex(16).map_err(|_| Refused::Down)?;
        let e = self.signin_row(Who::Person, Some(&s.owner), "set-password");
        let set = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(s.owner.as_str())?).await?;
            let rows = tx.rows();
            let changed = rows
                .execute(
                    "UPDATE signin_methods SET hash = $1, added_at = $2, used_at = NULL \
                     WHERE kind = 'password'",
                    &[&new_hash, &now],
                )
                .await?;
            if changed == 0 {
                rows.execute(
                    "INSERT INTO signin_methods (id, owner, kind, hash, added_at) \
                     VALUES ($1, $2, 'password', $3, $4)",
                    &[&id, &s.owner.0, &new_hash, &now],
                )
                .await?;
            }
            rows.execute(
                "UPDATE signins SET ended_at = $2 WHERE token_hash <> $1 AND ended_at IS NULL",
                &[&s.id, &now],
            )
            .await?;
            rows.execute(
                "UPDATE signins SET checked_at = $2 WHERE token_hash = $1",
                &[&s.id, &now],
            )
            .await?;
            tx.commit().await
        };
        self.audit
            .step(e, set, |r| match r {
                Ok(_) => (Logged::Allowed, None),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??;
        Ok(())
    }
}
