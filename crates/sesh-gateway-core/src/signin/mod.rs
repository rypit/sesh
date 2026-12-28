//! Who is signed in to the chat app (specs/123, ADR 0117 d2): the
//! gateway's own sign-ins, the only accounts a person has with sesh.
//!
//! - A person signs in with their password (`password.rs`) or a passkey
//!   (`passkey.rs`), or the first time with a link the operator made
//!   (`links.rs`). Each sign-in is a 256-bit token the browser keeps in
//!   an `HttpOnly` cookie; the gateway keeps only its SHA-256.
//! - A sign-in lasts 30 days from its last use ([`LASTS_SECS`]); its use
//!   is written at most once a minute. It ends on sign-out, on "sign out
//!   everywhere else", for the others when the password changes, and at
//!   its next use once its owner is no longer in the users file.
//! - A change to how a person signs in needs a check of theirs (a
//!   password or a passkey) within [`FRESH_SECS`].
//! - Failed sign-ins are slowed per user name and per client address
//!   ([`Slowed`]): after five, each next wait doubles from 1 s to 60 s,
//!   and a success clears them. A passkey's count by client, and by its
//!   owner once the credential is known. Each failure is audited as
//!   `signin-failed`, with no password, credential or user name.

#[cfg(test)]
pub(crate) mod authenticator;
pub mod links;
pub mod passkey;
pub mod password;

use crate::audit::{Entry, Outcome as Logged, Who};
use crate::cx::Owner;
use crate::data::{Error, Scope};
use crate::kernel::Kernel;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

/// How long a sign-in lasts after its last use: 30 days.
pub const LASTS_SECS: i64 = 30 * 86_400;
/// How often a sign-in's last use is written, at most.
pub const TOUCH_SECS: i64 = 60;
/// How recent a check must be for a change to how one signs in.
pub const FRESH_SECS: i64 = 600;
/// The fewest characters a password has.
pub const PASSWORD_MIN: usize = 12;
/// The most a password has: longer is refused before it is hashed.
pub const PASSWORD_MAX: usize = 1024;
/// The most characters of a device's name that are kept.
pub const DEVICE_MAX: usize = 60;
/// The failures before the first wait, and the longest wait.
pub const FREE_FAILURES: u32 = 5;
pub const LONGEST_WAIT_SECS: i64 = 60;

/// Why a sign-in step didn't go. Its words never say which part was
/// wrong, or name anyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A wrong user name, password or passkey: all the same.
    Wrong,
    /// Too many failures: try again after this many seconds.
    Slowed(i64),
    /// A first link that is spent, past its day, replaced or unknown.
    Link,
    /// A new password shorter than [`PASSWORD_MIN`] or too long.
    Weak,
    /// The last way to sign in can't be removed.
    Last,
    /// A change that needs a check made in the last ten minutes.
    Fresh,
    /// Nothing of that name is the person's.
    NotFound,
    /// The database or the audit log is unavailable: nothing changed.
    Down,
}

impl From<Error> for Refused {
    fn from(_: Error) -> Refused {
        Refused::Down
    }
}

/// A live sign-in, as a request found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    pub owner: Owner,
    /// The SHA-256 of its token, which names it.
    pub id: String,
    pub device: String,
    /// When a password or passkey of the person's was last checked in
    /// it.
    pub checked_at: i64,
}

impl SignedIn {
    /// Whether it was checked recently enough to change how one signs
    /// in.
    pub fn fresh(&self, now: i64) -> bool {
        now - self.checked_at <= FRESH_SECS
    }
}

/// A sign-in as the person's account lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Listed {
    pub current: bool,
    pub device: String,
    pub used_at: i64,
    /// Its zone, as kept beside it (specs/124).
    pub used_at_zone: Option<String>,
}

/// A new token: 256 random bits, as the browser keeps it.
pub fn new_token() -> String {
    use base64::Engine;
    let b = sesh_core::util::random_bytes(32).expect("the system's random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// A token's name: the SHA-256 of its text, in hex.
pub fn token_hash(token: &str) -> String {
    crate::asks::sha256_hex(token)
}

/// A token as the browser may send one: 43 to 128 base64url characters.
pub fn plain_token(t: &str) -> bool {
    (16..=128).contains(&t.len())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A device's name as it is kept: one line, at most [`DEVICE_MAX`]
/// characters, no control characters.
pub fn device(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(DEVICE_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Failed sign-ins in memory, by user name and by client address.
#[derive(Default)]
pub struct Slowed(Mutex<HashMap<String, (u32, i64)>>);

impl Slowed {
    /// How long `keys` must still wait at `now`; 0 for not at all.
    pub fn wait(&self, keys: &[String], now: i64) -> i64 {
        let m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        keys.iter()
            .filter_map(|k| m.get(k))
            .map(|(n, last)| (last + Self::delay(*n)) - now)
            .max()
            .unwrap_or(0)
            .max(0)
    }

    /// The wait after `n` failures.
    pub fn delay(n: u32) -> i64 {
        if n < FREE_FAILURES {
            return 0;
        }
        let doubled = 1i64.checked_shl(n - FREE_FAILURES).unwrap_or(i64::MAX);
        doubled.min(LONGEST_WAIT_SECS)
    }

    pub fn failed(&self, keys: &[String], now: i64) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        // A crowd of names from one client can't fill the memory.
        if m.len() > 10_000 {
            m.retain(|_, (_, last)| now - *last < LONGEST_WAIT_SECS);
        }
        for k in keys {
            let e = m.entry(k.clone()).or_insert((0, now));
            *e = (e.0.saturating_add(1), now);
        }
    }

    pub fn cleared(&self, keys: &[String]) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for k in keys {
            m.remove(k);
        }
    }
}

/// The key a sign-in is slowed by: its user name, never a network
/// address, which everyone behind one proxy shares (FR-010).
pub(crate) fn slow_key(user: &str) -> String {
    format!("u:{user}")
}

impl Kernel {
    /// One audit row of the sign-in's, with no content.
    pub(crate) fn signin_row(&self, who: Who, owner: Option<&Owner>, action: &str) -> Entry {
        let mut e = Entry::new(who, Logged::Allowed);
        e.owner = owner.map(|o| o.0.clone());
        e.feature = Some("signin".into());
        e.action = Some(action.into());
        e.args = json!({});
        e
    }

    /// Notes a refused sign-in step, with a fixed reason and no content.
    pub(crate) async fn signin_refused(&self, owner: Option<&Owner>, action: &str, why: &str) {
        let mut e = self.signin_row(Who::Person, owner, action);
        e.outcome = Logged::Refused;
        e.reason = Some(why.into());
        self.audit.note(&e).await;
    }

    /// The live sign-in `token` names, or none: unknown, ended, unused
    /// for [`LASTS_SECS`], or its owner gone from the users file (it is
    /// ended then). Its use is written at most once a minute.
    pub async fn signed_in(&self, token: &str) -> Option<SignedIn> {
        if !plain_token(token) {
            return None;
        }
        let hash = token_hash(token);
        let row = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            tx.rows()
                .query_opt(
                    "SELECT owner, device, used_at, checked_at FROM signins \
                     WHERE token_hash = $1 AND ended_at IS NULL",
                    &[&hash],
                )
                .await
        }
        .await
        .ok()??;
        let owner = Owner(row.get::<_, String>("owner"));
        let used: i64 = row.get("used_at");
        let now = self.now();
        let gone = self.directory.user(owner.as_str()).is_none();
        if gone || now - used > LASTS_SECS {
            let _ = self.end_signins(&owner, Some(&hash), false).await;
            return None;
        }
        if now - used >= TOUCH_SECS {
            let touched = async {
                let mut conn = self.pool.conn().await?;
                let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
                tx.rows()
                    .execute(
                        "UPDATE signins SET used_at = $2 WHERE token_hash = $1",
                        &[&hash, &now],
                    )
                    .await?;
                tx.commit().await
            };
            if touched.await.is_err() {
                return None;
            }
        }
        Some(SignedIn {
            owner,
            id: hash,
            device: row.get("device"),
            checked_at: row.get("checked_at"),
        })
    }

    /// Begins a sign-in for `owner` in `rows`' transaction; its token.
    pub(crate) async fn begin_signin(
        &self,
        rows: &crate::data::Rows<'_>,
        owner: &Owner,
        device_name: &str,
    ) -> Result<String, Error> {
        let token = new_token();
        let now = self.now();
        rows.execute(
            "INSERT INTO signins (token_hash, owner, device, began_at, used_at, checked_at) \
             VALUES ($1, $2, $3, $4, $4, $4)",
            &[&token_hash(&token), &owner.0, &device(device_name), &now],
        )
        .await?;
        Ok(token)
    }

    /// Ends one of `owner`'s sign-ins (`only`), or every one but `keep`
    /// when `others`; how many ended.
    async fn end_signins(
        &self,
        owner: &Owner,
        only: Option<&str>,
        others: bool,
    ) -> Result<u64, Error> {
        let now = self.now();
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        let n = match (only, others) {
            (Some(id), false) => tx
                .rows()
                .execute(
                    "UPDATE signins SET ended_at = $2 WHERE token_hash = $1 AND ended_at IS NULL",
                    &[&id, &now],
                )
                .await?,
            (keep, _) => {
                let keep = keep.unwrap_or("");
                tx.rows()
                    .execute(
                        "UPDATE signins SET ended_at = $2 WHERE token_hash <> $1 AND ended_at IS NULL",
                        &[&keep, &now],
                    )
                    .await?
            }
        };
        tx.commit().await?;
        Ok(n)
    }

    /// Signs out the sign-in `s`.
    pub async fn sign_out(&self, s: &SignedIn) -> Result<(), Refused> {
        let e = self.signin_row(Who::Person, Some(&s.owner), "sign-out");
        self.audit
            .step(
                e,
                self.end_signins(&s.owner, Some(&s.id), false),
                |r| match r {
                    Ok(_) => (Logged::Allowed, None),
                    Err(_) => (Logged::Failed, Some("database unavailable".into())),
                },
            )
            .await
            .map_err(|_| Refused::Down)??;
        Ok(())
    }

    /// Ends every sign-in of the person's but `s`; how many.
    pub async fn sign_out_others(&self, s: &SignedIn) -> Result<u64, Refused> {
        let e = self.signin_row(Who::Person, Some(&s.owner), "sign-out-others");
        Ok(self
            .audit
            .step(
                e,
                self.end_signins(&s.owner, Some(&s.id), true),
                |r| match r {
                    Ok(_) => (Logged::Allowed, None),
                    Err(_) => (Logged::Failed, Some("database unavailable".into())),
                },
            )
            .await
            .map_err(|_| Refused::Down)??)
    }

    /// How the person signs in: each password and passkey, with when it
    /// was added and last used; never a hash or a credential.
    pub async fn methods(&self, owner: &Owner) -> Result<Vec<serde_json::Value>, Refused> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT id, kind, device, added_at, added_at_zone, used_at, used_at_zone \
                 FROM signin_methods ORDER BY added_at",
                &[],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| {
                json!({
                    "id": r.get::<_, String>("id"),
                    "kind": r.get::<_, String>("kind"),
                    "device": r.get::<_, String>("device"),
                    "added_at": crate::chats::moment_of(
                        r.get("added_at"),
                        r.get::<_, Option<&str>>("added_at_zone"),
                    ),
                    "used_at": r.get::<_, Option<i64>>("used_at").map(|u| {
                        crate::chats::moment_of(u, r.get::<_, Option<&str>>("used_at_zone"))
                    }),
                })
            })
            .collect())
    }

    /// Removes one of the person's ways to sign in: never the last, and
    /// only with a check of theirs in the last ten minutes.
    pub async fn remove_method(&self, s: &SignedIn, id: &str) -> Result<(), Refused> {
        if !s.fresh(self.now()) {
            return Err(Refused::Fresh);
        }
        let e = self.signin_row(Who::Person, Some(&s.owner), "remove-method");
        let id = id.to_string();
        let gone = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(s.owner.as_str())?).await?;
            let rows = tx.rows();
            let n: i64 = rows
                .query_one("SELECT count(*) AS n FROM signin_methods", &[])
                .await?
                .get("n");
            let mine = rows
                .query_opt("SELECT id FROM signin_methods WHERE id = $1", &[&id])
                .await?
                .is_some();
            if !mine {
                return Ok(Err(Refused::NotFound));
            }
            if n <= 1 {
                return Ok(Err(Refused::Last));
            }
            rows.execute("DELETE FROM signin_methods WHERE id = $1", &[&id])
                .await?;
            tx.commit().await?;
            Ok::<_, Error>(Ok(()))
        };
        self.audit
            .step(e, gone, |r| match r {
                Ok(Ok(())) => (Logged::Allowed, None),
                Ok(Err(_)) => (Logged::Refused, Some("not removed".into())),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??
    }

    /// The person's live sign-ins, `s` marked as the current one.
    pub async fn signins_of(&self, s: &SignedIn) -> Result<Vec<Listed>, Refused> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(s.owner.as_str())?).await?;
        let since = self.now() - LASTS_SECS;
        let rows = tx
            .rows()
            .query(
                "SELECT token_hash, device, used_at, used_at_zone FROM signins \
                 WHERE ended_at IS NULL AND used_at >= $1 ORDER BY used_at DESC",
                &[&since],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| Listed {
                current: r.get::<_, String>("token_hash") == s.id,
                device: r.get("device"),
                used_at: r.get("used_at"),
                used_at_zone: r.get("used_at_zone"),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests;
