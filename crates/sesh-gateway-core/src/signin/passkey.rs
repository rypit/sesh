//! Passkeys (specs/123 research R3): WebAuthn with user verification
//! required and discoverable credentials, so "Sign in with a passkey"
//! needs no user name. The gateway is the relying party through
//! `webauthn-rs` (the Kanidm project's, pure Rust from 0.6; it only ever
//! verifies, with the person's public key).
//!
//! - **The relying party** is the host of the first https address in
//!   `[gateway] app_origins`, or `localhost` when there is none (or it is
//!   no domain); a browser's answer must come from exactly one of
//!   `app_origins`, port included, never from a frame of another site.
//! - **A challenge is the gateway's**: each ceremony is kept here, in
//!   memory, by its challenge, with what it is for (a sign-in, a passkey
//!   added in Account, a first link's), for five minutes at most and
//!   [`CEREMONIES_MAX`] at once. An answer is matched to it by the
//!   challenge its client data carries, and takes it: a ceremony is used
//!   once, a replay finds nothing.
//! - **A passkey signs in as its owner only**: the credential is found by
//!   its id, and the assertion's user handle must be the one kept with
//!   it. A sign counter that didn't move on, where the authenticator
//!   keeps one, is refused; the kept state changes only from what it
//!   was read as, so two uses at once sign in once.
//! - **Refusals are alike**: an unknown credential, another person's, a
//!   bad signature, a missing user verification, a wrong origin or
//!   relying party and a spent challenge all answer [`Refused::Wrong`],
//!   count toward the same slow-down as a wrong password (by client
//!   address, and by the owner once the credential is known), and are
//!   audited as `signin-failed` with no content.
//! - **What is kept** in `signin_methods.credential`: the user handle
//!   (a UUID, base64url) and `webauthn-rs`'s own `Passkey` (the
//!   credential's id, the public key, the counter and flags); the
//!   credential's id beside it in `cred_id`. Never a challenge, and no
//!   private key exists here.

use super::{Refused, SignedIn};
use crate::audit::{Outcome as Logged, Who};
use crate::cx::Owner;
use crate::data::{Error, Rows, Scope};
use crate::kernel::Kernel;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url, Uuid, Webauthn, WebauthnBuilder,
};

/// How long a ceremony waits for the browser's answer: the options' own
/// timeout.
pub const CEREMONY_SECS: u64 = 300;
/// The most sign-in ceremonies, and apart from them the most new
/// passkeys' ceremonies, waiting at once (see `Ceremonies::keep`).
pub const CEREMONIES_MAX: usize = 1024;

/// What a ceremony is for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum For {
    SignIn,
    /// A passkey added in Account by its signed-in owner.
    Add(Owner),
    /// A first link's passkey: its owner and the link's token hash.
    First(Owner, String),
}

enum State {
    SignIn(DiscoverableAuthentication),
    /// A new passkey's ceremony, with the user handle its options gave.
    Register(PasskeyRegistration, Uuid),
}

struct Waiting {
    state: State,
    purpose: For,
    made: Instant,
}

/// The ceremonies waiting for the browser's answer, by challenge.
#[derive(Default)]
pub struct Ceremonies(Mutex<HashMap<Vec<u8>, Waiting>>);

impl Ceremonies {
    fn lifetime() -> Duration {
        Duration::from_secs(CEREMONY_SECS)
    }

    /// Keeps a ceremony. Sign-ins and new passkeys are counted apart,
    /// [`CEREMONIES_MAX`] each: past it a new sign-in pushes out the
    /// oldest waiting one (anyone may start one, so a flood of them
    /// mustn't shut out the next), and a new passkey, which only a
    /// first link or a signed-in person starts, waits for the oldest to
    /// lapse ([`Refused::Slowed`]).
    fn keep(&self, challenge: Vec<u8>, state: State, purpose: For) -> Result<(), Refused> {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let signin = purpose == For::SignIn;
        let alike = |w: &Waiting| (w.purpose == For::SignIn) == signin;
        if m.values().filter(|w| alike(w)).count() >= CEREMONIES_MAX {
            m.retain(|_, w| w.made.elapsed() < Self::lifetime());
        }
        if m.values().filter(|w| alike(w)).count() >= CEREMONIES_MAX {
            let oldest = m
                .iter()
                .filter(|(_, w)| alike(w))
                .min_by_key(|(_, w)| w.made)
                .map(|(c, w)| (c.clone(), w.made));
            match oldest {
                Some((c, _)) if signin => {
                    m.remove(&c);
                }
                Some((_, made)) => {
                    let left = Self::lifetime().saturating_sub(made.elapsed()).as_secs();
                    return Err(Refused::Slowed(i64::try_from(left.max(1)).unwrap_or(1)));
                }
                None => return Err(Refused::Slowed(1)),
            }
        }
        m.insert(
            challenge,
            Waiting {
                state,
                purpose,
                made: Instant::now(),
            },
        );
        Ok(())
    }

    /// Takes the ceremony `challenge` names, if it is still waiting.
    fn take(&self, challenge: &[u8]) -> Option<Waiting> {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        m.remove(challenge)
            .filter(|w| w.made.elapsed() < Self::lifetime())
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
}

/// The relying party for `origins`: the host of the first https one, or
/// `localhost` when there is none or its host is no domain.
pub fn relying_party(origins: &[String]) -> String {
    origins
        .iter()
        .find(|o| o.starts_with("https://"))
        .and_then(|o| url::Url::parse(o).ok())
        .and_then(|u| u.domain().map(str::to_ascii_lowercase))
        .unwrap_or_else(|| "localhost".into())
}

/// The relying party for `origins`, answering from exactly those
/// origins: the first that is the relying party's own (or a host under
/// it) starts it, the rest are added as they are.
fn relying(origins: &[String]) -> Result<Webauthn, Refused> {
    let rp = relying_party(origins);
    let urls: Vec<Url> = origins.iter().filter_map(|o| Url::parse(o).ok()).collect();
    let first = urls
        .iter()
        .find(|u| {
            u.domain()
                .is_some_and(|d| d == rp || d.ends_with(&format!(".{rp}")))
        })
        .ok_or(Refused::Down)?;
    let mut b = WebauthnBuilder::new(&rp, first)
        .map_err(|_| Refused::Down)?
        .rp_name("sesh")
        .timeout(Duration::from_secs(CEREMONY_SECS));
    for u in urls.iter().filter(|u| *u != first) {
        b = b.append_allowed_origin(u);
    }
    b.build().map_err(|_| Refused::Down)
}

/// A passkey as kept: its row's id, its credential's id and what
/// `credential` holds.
struct Kept {
    id: String,
    cred_id: String,
    credential: Value,
}

fn b64(b: &[u8]) -> String {
    B64.encode(b)
}

/// The user handle kept with a passkey.
fn handle_of(credential: &Value) -> Option<Uuid> {
    let b = B64.decode(credential.get("user")?.as_str()?).ok()?;
    Uuid::from_slice(&b).ok()
}

fn passkey_of(credential: &Value) -> Option<Passkey> {
    serde_json::from_value(credential.get("passkey")?.clone()).ok()
}

/// The challenge a browser's answer signed: its client data's, decoded.
fn challenge_of(client_data: &[u8]) -> Option<Vec<u8>> {
    let c: Value = serde_json::from_slice(client_data).ok()?;
    B64.decode(c.get("challenge")?.as_str()?.trim_end_matches('='))
        .ok()
}

/// The challenge of options as the browser is given them.
fn challenge_in(options: &Value) -> Result<Vec<u8>, Refused> {
    options
        .get("challenge")
        .and_then(Value::as_str)
        .and_then(|c| B64.decode(c).ok())
        .ok_or(Refused::Down)
}

impl Kernel {
    /// The origins a browser's answer may come from, exactly.
    fn passkey_origins(&self) -> Result<&[String], Refused> {
        let o = self.settings.app_origins.as_slice();
        if o.is_empty() {
            return Err(Refused::Down);
        }
        Ok(o)
    }

    /// `POST /api/signin/passkey/begin`: request options for a
    /// discoverable passkey, its challenge kept here.
    pub async fn passkey_signin_begin(&self, client: &str) -> Result<Value, Refused> {
        let wait = self.signins.wait(&[client_key(client)], self.now());
        if wait > 0 {
            return Err(Refused::Slowed(wait));
        }
        let rp = relying(self.passkey_origins()?)?;
        let (rcr, state) = rp
            .start_discoverable_authentication()
            .map_err(|_| Refused::Down)?;
        // The options alone: the page asks on a button, never as a
        // field's suggestion, so no mediation goes with them.
        let options = serde_json::to_value(&rcr.public_key).map_err(|_| Refused::Down)?;
        self.passkeys
            .keep(challenge_in(&options)?, State::SignIn(state), For::SignIn)?;
        Ok(options)
    }

    /// `POST /api/signin/passkey/finish`: signs in the owner of the
    /// passkey that made `assertion`; the new sign-in's token.
    pub async fn passkey_signin_finish(
        &self,
        assertion: &Value,
        client: &str,
        device: &str,
    ) -> Result<String, Refused> {
        let now = self.now();
        let mut keys = vec![client_key(client)];
        let wait = self.signins.wait(&keys, now);
        if wait > 0 {
            self.signin_refused(None, "passkey", "slowed").await;
            return Err(Refused::Slowed(wait));
        }
        let found = self.passkey_check(assertion, &mut keys).await;
        let (owner, method, before, after) = match found {
            Ok(f) => f,
            Err(Refused::Slowed(s)) => {
                self.signin_refused(None, "passkey", "slowed").await;
                return Err(Refused::Slowed(s));
            }
            Err(Refused::Down) => return Err(Refused::Down),
            Err(_) => {
                self.signins.failed(&keys, now);
                self.signin_refused(None, "passkey", "signin-failed").await;
                return Err(Refused::Wrong);
            }
        };
        let e = self.signin_row(Who::Person, Some(&owner), "passkey");
        let begun = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
            let rows = tx.rows();
            // Only from the state it was read as: a second use of the
            // same counter at once finds it moved on.
            let n = rows
                .execute(
                    "UPDATE signin_methods SET credential = $2::text::jsonb, used_at = $4 \
                     WHERE id = $1 AND kind = 'passkey' AND credential = $3::text::jsonb",
                    &[&method, &after.to_string(), &before.to_string(), &now],
                )
                .await?;
            if n != 1 {
                return Ok(None);
            }
            let token = self.begin_signin(&rows, &owner, device).await?;
            tx.commit().await?;
            Ok::<_, Error>(Some(token))
        };
        let done = self
            .audit
            .step(e, begun, |r| match r {
                Ok(Some(_)) => (Logged::Allowed, None),
                Ok(None) => (Logged::Refused, Some("signin-failed".into())),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??;
        match done {
            Some(t) => {
                self.signins.cleared(&keys);
                Ok(t)
            }
            None => {
                self.signins.failed(&keys, now);
                Err(Refused::Wrong)
            }
        }
    }

    /// Checks a sign-in's assertion: its owner, the method's id and its
    /// credential as read and as it is now. Any refusal but `Down` and
    /// `Slowed` is a failed sign-in. Adds the owner's key to `keys` once
    /// the credential is known.
    async fn passkey_check(
        &self,
        assertion: &Value,
        keys: &mut Vec<String>,
    ) -> Result<(Owner, String, Value, Value), Refused> {
        if !assertion.is_object() {
            return Err(Refused::Wrong);
        }
        let auth: PublicKeyCredential =
            serde_json::from_value(assertion.clone()).map_err(|_| Refused::Wrong)?;
        let challenge =
            challenge_of(auth.response.client_data_json.as_ref()).ok_or(Refused::Wrong)?;
        let waiting = self.passkeys.take(&challenge).ok_or(Refused::Wrong)?;
        let (State::SignIn(server), For::SignIn) = (waiting.state, waiting.purpose) else {
            return Err(Refused::Wrong);
        };
        let rp = relying(self.passkey_origins()?)?;
        let (user, raw_id) = rp
            .identify_discoverable_authentication(&auth)
            .map_err(|_| Refused::Wrong)?;
        let cred_id = b64(raw_id);
        let row = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            tx.rows()
                .query_opt(
                    "SELECT id, owner, credential::text AS credential FROM signin_methods \
                     WHERE cred_id = $1 AND kind = 'passkey'",
                    &[&cred_id],
                )
                .await
        }
        .await?
        .ok_or(Refused::Wrong)?;
        let owner = Owner(row.get("owner"));
        keys.push(owner_key(&owner));
        let wait = self.signins.wait(keys, self.now());
        if wait > 0 {
            return Err(Refused::Slowed(wait));
        }
        if self.directory.user(owner.as_str()).is_none() {
            return Err(Refused::Wrong);
        }
        let before: Value = serde_json::from_str(&row.get::<_, String>("credential"))
            .map_err(|_| Refused::Wrong)?;
        // The user handle must be the kept one.
        if handle_of(&before) != Some(user) {
            return Err(Refused::Wrong);
        }
        let mut key = passkey_of(&before).ok_or(Refused::Wrong)?;
        // The signature must be the kept key's, the counter must move on
        // where it is kept, the user must have been verified, and the
        // origin and relying party must be ours.
        let done = rp
            .finish_discoverable_authentication_v2(&auth, server, &key)
            .map_err(|_| Refused::Wrong)?;
        if !done.user_verified() {
            return Err(Refused::Wrong);
        }
        key.update_credential(&done);
        let mut after = before.clone();
        after["passkey"] = serde_json::to_value(&key).map_err(|_| Refused::Down)?;
        Ok((owner, row.get("id"), before, after))
    }

    /// Creation options for a passkey of `owner`'s, for `purpose`: the
    /// user handle their passkeys already have (or a new one), their
    /// passkeys excluded.
    async fn register_begin(&self, owner: &Owner, purpose: For) -> Result<Value, Refused> {
        let rp = relying(self.passkey_origins()?)?;
        let kept = self.passkeys_of(owner).await?;
        let user = kept
            .iter()
            .find_map(|k| handle_of(&k.credential))
            .unwrap_or_else(Uuid::new_v4);
        let exclude: Vec<_> = kept
            .iter()
            .filter_map(|k| passkey_of(&k.credential))
            .map(|p| p.cred_id().clone())
            .collect();
        let (ccr, state) = rp
            .start_passkey_registration(user, owner.as_str(), owner.as_str(), Some(exclude))
            .map_err(|_| Refused::Down)?;
        let mut options = serde_json::to_value(&ccr.public_key).map_err(|_| Refused::Down)?;
        // Discoverable, so signing in names no one: the passkey is kept
        // on the device with its user handle.
        let sel = options
            .get_mut("authenticatorSelection")
            .and_then(Value::as_object_mut)
            .ok_or(Refused::Down)?;
        sel.insert("residentKey".into(), json!("required"));
        sel.insert("requireResidentKey".into(), json!(true));
        self.passkeys.keep(
            challenge_in(&options)?,
            State::Register(state, user),
            purpose,
        )?;
        Ok(options)
    }

    /// Checks a new passkey's attestation against the ceremony it names,
    /// which must be for `purpose`: its id and what to keep.
    fn register_check(&self, attestation: &Value, purpose: &For) -> Result<Kept, Refused> {
        if !attestation.is_object() {
            return Err(Refused::Wrong);
        }
        let reg: RegisterPublicKeyCredential =
            serde_json::from_value(attestation.clone()).map_err(|_| Refused::Wrong)?;
        let challenge =
            challenge_of(reg.response.client_data_json.as_ref()).ok_or(Refused::Wrong)?;
        let waiting = self.passkeys.take(&challenge).ok_or(Refused::Wrong)?;
        let State::Register(server, user) = waiting.state else {
            return Err(Refused::Wrong);
        };
        if waiting.purpose != *purpose {
            return Err(Refused::Wrong);
        }
        let key = relying(self.passkey_origins()?)?
            .finish_passkey_registration(&reg, &server)
            .map_err(|_| Refused::Wrong)?;
        Ok(Kept {
            id: sesh_core::util::random_hex(16).map_err(|_| Refused::Down)?,
            cred_id: b64(key.cred_id().as_ref()),
            credential: json!({
                "user": b64(user.as_bytes()),
                "passkey": serde_json::to_value(&key).map_err(|_| Refused::Down)?,
            }),
        })
    }

    /// `owner`'s passkeys as kept.
    async fn passkeys_of(&self, owner: &Owner) -> Result<Vec<Kept>, Refused> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT id, cred_id, credential::text AS credential FROM signin_methods \
                 WHERE kind = 'passkey' ORDER BY added_at",
                &[],
            )
            .await?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                Some(Kept {
                    id: r.get("id"),
                    cred_id: r.get("cred_id"),
                    credential: serde_json::from_str(&r.get::<_, String>("credential")).ok()?,
                })
            })
            .collect())
    }

    /// Writes a new passkey of `owner`'s in `rows`' transaction: false if
    /// its credential is already kept, anyone's.
    async fn keep_passkey(
        &self,
        rows: &Rows<'_>,
        owner: &Owner,
        k: &Kept,
        device: &str,
        used: Option<i64>,
    ) -> Result<bool, Error> {
        let n = rows
            .execute(
                "INSERT INTO signin_methods (id, owner, kind, credential, cred_id, device, added_at, used_at) \
                 VALUES ($1, $2, 'passkey', $3::text::jsonb, $4, $5, $6, $7) \
                 ON CONFLICT (cred_id) WHERE cred_id IS NOT NULL DO NOTHING",
                &[
                    &k.id,
                    &owner.0,
                    &k.credential.to_string(),
                    &k.cred_id,
                    &super::device(device),
                    &self.now(),
                    &used,
                ],
            )
            .await?;
        Ok(n == 1)
    }

    /// `POST /api/first/passkey/begin`: creation options for the owner of
    /// the open first link `token`.
    pub async fn first_passkey_begin(&self, token: &str) -> Result<Value, Refused> {
        let owner = self.first_link_owner(token).await?;
        let link = super::token_hash(token);
        self.register_begin(&owner, For::First(owner.clone(), link))
            .await
    }

    /// `POST /api/first/passkey/finish`: keeps the passkey, spends the
    /// link and signs in, in one transaction; the sign-in's token.
    pub async fn first_passkey_finish(
        &self,
        token: &str,
        attestation: &Value,
        device: &str,
    ) -> Result<String, Refused> {
        let owner = self.first_link_owner(token).await?;
        let purpose = For::First(owner.clone(), super::token_hash(token));
        let kept = match self.register_check(attestation, &purpose) {
            Ok(k) => k,
            Err(Refused::Wrong) => {
                self.signin_refused(Some(&owner), "first-passkey", "passkey refused")
                    .await;
                return Err(Refused::Wrong);
            }
            Err(e) => return Err(e),
        };
        let now = self.now();
        let e = self.signin_row(Who::Person, Some(&owner), "first-passkey");
        let set = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
            let rows = tx.rows();
            if !self.spend_link(&rows, token).await? {
                return Ok(Err(Refused::Link));
            }
            if !self
                .keep_passkey(&rows, &owner, &kept, device, Some(now))
                .await?
            {
                return Ok(Err(Refused::Wrong));
            }
            super::links::end_all(&rows, now).await?;
            let t = self.begin_signin(&rows, &owner, device).await?;
            tx.commit().await?;
            Ok::<_, Error>(Ok(t))
        };
        self.audit
            .step(e, set, |r| match r {
                Ok(Ok(_)) => (Logged::Allowed, None),
                Ok(Err(Refused::Link)) => (Logged::Refused, Some("link spent".into())),
                Ok(Err(_)) => (Logged::Refused, Some("passkey kept already".into())),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??
    }

    /// `POST /api/methods/passkey/begin`: creation options for a passkey
    /// added in Account, with a check of the person's in the last ten
    /// minutes.
    pub async fn add_passkey_begin(&self, s: &SignedIn) -> Result<Value, Refused> {
        if !s.fresh(self.now()) {
            self.signin_refused(Some(&s.owner), "add-passkey", "not checked")
                .await;
            return Err(Refused::Fresh);
        }
        self.register_begin(&s.owner, For::Add(s.owner.clone()))
            .await
    }

    /// `POST /api/methods/passkey/finish`: keeps the new passkey.
    pub async fn add_passkey_finish(
        &self,
        s: &SignedIn,
        attestation: &Value,
        device: &str,
    ) -> Result<(), Refused> {
        if !s.fresh(self.now()) {
            self.signin_refused(Some(&s.owner), "add-passkey", "not checked")
                .await;
            return Err(Refused::Fresh);
        }
        let kept = match self.register_check(attestation, &For::Add(s.owner.clone())) {
            Ok(k) => k,
            Err(Refused::Wrong) => {
                self.signin_refused(Some(&s.owner), "add-passkey", "passkey refused")
                    .await;
                return Err(Refused::Wrong);
            }
            Err(e) => return Err(e),
        };
        let e = self.signin_row(Who::Person, Some(&s.owner), "add-passkey");
        let set = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(s.owner.as_str())?).await?;
            if !self
                .keep_passkey(&tx.rows(), &s.owner, &kept, device, None)
                .await?
            {
                return Ok(false);
            }
            tx.commit().await?;
            Ok::<_, Error>(true)
        };
        let added = self
            .audit
            .step(e, set, |r| match r {
                Ok(true) => (Logged::Allowed, None),
                Ok(false) => (Logged::Refused, Some("passkey kept already".into())),
                Err(_) => (Logged::Failed, Some("database unavailable".into())),
            })
            .await
            .map_err(|_| Refused::Down)??;
        if added { Ok(()) } else { Err(Refused::Wrong) }
    }
}

/// The key a passkey sign-in is slowed by before its owner is known:
/// the client's, as a password's is.
fn client_key(client: &str) -> String {
    format!("c:{client}")
}

/// The key of the passkey's owner, as a password's user name is.
fn owner_key(owner: &Owner) -> String {
    format!("u:{}", owner.as_str())
}
