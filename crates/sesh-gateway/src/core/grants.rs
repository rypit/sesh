//! A person's grant at an authority (specs/039 contracts/grant.md;
//! ADR 0045 d6, d7; constitution III): the core obtains it, keeps it and
//! hands a feature's seam a short-lived access token.
//!
//! - A feature declares one (`CredentialKind::Grant`). The person gives
//!   the client their operator made for them, and their consent, on the
//!   core's connect card (`core/cards/connect.rs`).
//! - The secret store keeps the person's client (its id and secret)
//!   once for an authority, and a refresh token for each feature they
//!   connected, each under a digest of whose (specs/042). The client
//!   says who sesh is to the authority; what a feature may reach is its
//!   own grant. Only the gateway reads them. An access token is
//!   kept in memory until a minute before it lapses.
//! - The consent is an authorization code with PKCE. Its state and the
//!   one-use address of its window live in memory for [`CONSENT_SECS`]:
//!   a restart forgets them, and the person presses Connect again.
//! - A state that is unknown, used, lapsed or of a person since removed
//!   stores nothing. Nor does a consent that grants fewer scopes than
//!   the feature declares, or no refresh token.
//! - A consent is bound to the browser that opened its window (threat
//!   model F31): the window's first address sets a one-use cookie, and
//!   the authority's answer counts only with it, so a code sent back in
//!   another browser stores nothing. And it is bound to the person: the
//!   account that consented must have the verified address sesh holds
//!   for them (`users.toml`); a person with none can't connect.
//! - Two calls needing a new access token at once make one request. A
//!   rotated refresh token replaces the old one. An authority that says
//!   the grant is gone has it forgotten here: the next call asks the
//!   person to connect again.
//! - No token, client secret, code or state is logged, audited, returned
//!   to an agent or drawn on a card.

use super::audit::{Entry, Outcome as Logged, Who};
use super::credentials::{STORE_DOWN, client_key, store_key};
use super::cx::{Owner, Refusal};
use super::declare::{Credential, Feature, Grant, Words};
use super::kernel::Kernel;
use super::seams::oauth::{self, Client, Failed};
use super::seams::secrets::SecretValue;
use crate::core::cards::model::words::Slot;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// How long a consent may take, from Connect to the authority's answer.
pub const CONSENT_SECS: i64 = 600;
/// How long the consent window's first address is good for.
const GO_SECS: i64 = 120;
/// Where the consent window starts and where the authority sends it back.
pub const GO: &str = "/grant/go/";
pub const BACK: &str = "/grant/back";

const AUDIT_DOWN: Words = Words::new("The audit log is unavailable; nothing more was done.");
const UNREACHED: &str = "{} could not be reached for your sign-in; nothing was done.";
const CLIENT_REFUSED: &str =
    "{} refused the client sesh holds for this person; their operator checks its id and secret.";

type Key = (String, String);

struct Consent {
    owner: Owner,
    feature: &'static str,
    agent: Option<String>,
    verifier: String,
    expires: i64,
    /// The hash of the cookie its window's first address set, once set.
    binder: Option<String>,
}

/// The cookie a consent window carries back from the authority.
pub const BINDER: &str = "sesh_grant";

/// Where a consent window goes from its first address, and the cookie
/// it is given there.
pub struct Went {
    pub to: String,
    pub binder: String,
}

/// The grants' state in memory: access tokens, consents under way.
#[derive(Default)]
pub struct Grants {
    access: Mutex<HashMap<Key, (SecretValue, i64)>>,
    consents: Mutex<HashMap<String, Consent>>,
    /// A consent window's first address: its nonce, the state, until when.
    goes: Mutex<HashMap<String, (String, i64)>>,
    /// One refresh at a time for a person and a feature.
    refreshing: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Where a person's grant for a feature stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// The person's client is stored.
    pub client: bool,
    /// A refresh token is stored.
    pub connected: bool,
}

/// What came of the authority sending the person back.
pub enum Back {
    Connected(Words),
    /// Nothing was stored; why, in the core's words.
    Not(&'static str),
}

fn down() -> Refusal {
    Refusal::Unavailable(STORE_DOWN)
}

impl Kernel {
    fn grant_keys(f: &Feature, c: &Credential, g: &Grant, owner: &Owner) -> (String, String) {
        (
            client_key(g.authority, owner.as_str()),
            store_key(f.id, c, owner.as_str(), None),
        )
    }

    async fn grant_client(&self, key: &str) -> Result<Option<Client>, Refusal> {
        let v = self.seams.secrets.get(key).await.map_err(|_| down())?;
        Ok(v.and_then(|v| {
            let j: serde_json::Value = serde_json::from_str(v.expose()).ok()?;
            Some(Client {
                id: j["id"].as_str()?.to_string(),
                secret: SecretValue::new(j["secret"].as_str()?.to_string()),
            })
        }))
    }

    /// Where `owner`'s grant for `f` stands: the store's answer.
    pub(in crate::core) async fn grant_status(
        &self,
        f: &'static Feature,
        owner: &Owner,
    ) -> Result<Status, Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NeedGrant)?;
        let (client, refresh) = Self::grant_keys(f, c, g, owner);
        let get = |k: String| async move { self.seams.secrets.get(&k).await.map_err(|_| down()) };
        Ok(Status {
            client: get(client).await?.is_some(),
            connected: get(refresh).await?.is_some(),
        })
    }

    /// An access token for `owner`'s grant to `f`: the one in memory, or
    /// a new one for the stored refresh token. `Refusal::NeedGrant` when
    /// there is no grant (any more).
    pub(in crate::core) async fn grant_token(
        &self,
        f: &'static Feature,
        owner: &Owner,
    ) -> Result<SecretValue, Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NeedGrant)?;
        let key: Key = (owner.0.clone(), f.id.to_string());
        let fresh = |k: &Kernel| {
            lock(&k.grants.access)
                .get(&key)
                .filter(|(_, until)| *until > k.now() + 60)
                .map(|(t, _)| t.clone())
        };
        if let Some(t) = fresh(self) {
            return Ok(t);
        }
        let one = lock(&self.grants.refreshing)
            .entry(key.clone())
            .or_default()
            .clone();
        let _held = one.lock().await;
        // Another call refreshed it while this one waited.
        if let Some(t) = fresh(self) {
            return Ok(t);
        }
        let (client_at, refresh_at) = Self::grant_keys(f, c, g, owner);
        let Some(refresh) = self
            .seams
            .secrets
            .get(&refresh_at)
            .await
            .map_err(|_| down())?
        else {
            return Err(Refusal::NeedGrant);
        };
        let Some(client) = self.grant_client(&client_at).await? else {
            return Err(Refusal::NeedGrant);
        };
        let service = || vec![Slot::Words(g.service.clone())];
        match oauth::refresh(g.authority, &self.settings.outside, &client, &refresh).await {
            Ok(t) => {
                if let Some(new) = &t.refresh
                    && new.expose() != refresh.expose()
                {
                    // A rotated refresh token replaces the old one; if it
                    // can't be kept, this access token is not used either.
                    self.seams
                        .secrets
                        .put(&refresh_at, new)
                        .await
                        .map_err(|_| down())?;
                }
                lock(&self.grants.access).insert(key, (t.access.clone(), self.now() + t.lasts));
                Ok(t.access)
            }
            Err(Failed::Gone) => {
                // The person took it back, or it lapsed: forgotten here.
                self.seams
                    .secrets
                    .delete(&refresh_at)
                    .await
                    .map_err(|_| down())?;
                lock(&self.grants.access).remove(&key);
                let mut e = Entry::new(Who::Core, Logged::Allowed);
                e.owner = Some(owner.0.clone());
                e.feature = Some(f.id.into());
                e.action = Some("connect".into());
                e.reason = Some("grant: gone at the authority; forgotten".into());
                let _ = self.audit.write(&e).await;
                Err(Refusal::NeedGrant)
            }
            Err(Failed::Down) => Err(Refusal::Outside(Words::fill(UNREACHED, service()))),
            Err(Failed::Refused) => Err(Refusal::Outside(Words::fill(CLIENT_REFUSED, service()))),
        }
    }

    /// The access token in memory is no longer used (the service refused
    /// it): the next call gets a new one.
    pub(in crate::core) fn grant_stale(&self, f: &Feature, owner: &Owner) {
        lock(&self.grants.access).remove(&(owner.0.clone(), f.id.to_string()));
    }

    /// Stores `owner`'s client for `f`.
    pub(in crate::core) async fn grant_save_client(
        &self,
        f: &'static Feature,
        owner: &Owner,
        id: &str,
        secret: &str,
    ) -> Result<(), Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NotFound)?;
        let (client_at, _) = Self::grant_keys(f, c, g, owner);
        let v = SecretValue::new(json!({"id": id, "secret": secret}).to_string());
        self.seams
            .secrets
            .put(&client_at, &v)
            .await
            .map_err(|_| down())
    }

    /// Starts a consent for `owner`'s grant to `f`: the path of its
    /// window's first address, good once. `agent` is told how it ended.
    pub(in crate::core) async fn grant_begin(
        &self,
        f: &'static Feature,
        owner: &Owner,
        agent: Option<&str>,
    ) -> Result<String, Refusal> {
        f.grant().ok_or(Refusal::NotFound)?;
        let hex = |n| sesh_core::util::random_hex(n).map_err(|_| down());
        let (state, nonce, verifier) = (hex(24)?, hex(24)?, hex(32)?);
        let now = self.now();
        let mut consents = lock(&self.grants.consents);
        consents.retain(|_, c| c.expires > now);
        consents.insert(
            state.clone(),
            Consent {
                owner: owner.clone(),
                feature: f.id,
                agent: agent.map(str::to_string),
                verifier,
                expires: now + CONSENT_SECS,
                binder: None,
            },
        );
        drop(consents);
        let mut goes = lock(&self.grants.goes);
        goes.retain(|_, (_, until)| *until > now);
        goes.insert(nonce.clone(), (state, now + GO_SECS));
        Ok(format!("{GO}{nonce}"))
    }

    fn grant_redirect(&self) -> String {
        format!("{}{BACK}", self.settings.cards_base.trim_end_matches('/'))
    }

    /// `GET /grant/go/<nonce>`: where the consent window goes next, the
    /// authority's consent page for the consent this nonce began, and
    /// the cookie that binds the consent to this browser. Once.
    pub async fn grant_go(&self, nonce: &str) -> Option<Went> {
        let now = self.now();
        let (state, until) = lock(&self.grants.goes).remove(nonce)?;
        if until <= now {
            return None;
        }
        let binder = sesh_core::util::random_hex(24).ok()?;
        let (owner, feature, verifier) = {
            let mut consents = lock(&self.grants.consents);
            let c = consents.get_mut(&state).filter(|c| c.expires > now)?;
            c.binder = Some(super::asks::sha256_hex(&binder));
            (c.owner.clone(), c.feature, c.verifier.clone())
        };
        let hint = self.directory.user(owner.as_str()).and_then(|u| u.email);
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let (c, g) = f.grant()?;
        let (client_at, _) = Self::grant_keys(f, c, g, &owner);
        let client = self.grant_client(&client_at).await.ok()??;
        oauth::consent_address(
            g.authority,
            &self.settings.outside,
            &client.id,
            &self.grant_redirect(),
            g.scopes,
            &state,
            &verifier,
            hint.as_deref(),
        )
        .map(|to| Went { to, binder })
    }

    /// `GET /grant/back`: the authority sent the person back with `state`
    /// and a `code` (or without one: they said no), in the browser that
    /// carries `binder`, the cookie its window was given. The state is
    /// used up whatever comes of it.
    pub async fn grant_back(&self, state: &str, code: Option<&str>, binder: Option<&str>) -> Back {
        const LAPSED: &str =
            "This sign-in has lapsed or was already used. Press Connect on the card again.";
        const ELSEWHERE: &str = "This sign-in was started in another browser; nothing was connected. Press Connect on the card again, and finish in the window it opens.";
        let Some(consent) = lock(&self.grants.consents).remove(state) else {
            return Back::Not(LAPSED);
        };
        if consent.expires <= self.now() || self.directory.user(consent.owner.as_str()).is_none() {
            return Back::Not(LAPSED);
        }
        let bound = match (&consent.binder, binder) {
            (Some(want), Some(got)) => *want == super::asks::sha256_hex(got),
            _ => false,
        };
        if !bound {
            let mut e = Entry::new(Who::Person, Logged::Refused);
            e.owner = Some(consent.owner.0.clone());
            e.feature = Some(consent.feature.into());
            e.action = Some("connect".into());
            e.reason = Some("grant: answered in another browser".into());
            let _ = self.audit.write(&e).await;
            return Back::Not(ELSEWHERE);
        }
        let owner = consent.owner.clone();
        let found = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == consent.feature)
            .and_then(|f| f.grant().map(|(c, g)| (f, c, g)));
        let Some((f, c, g)) = found else {
            return Back::Not(LAPSED);
        };
        let mut e = Entry::new(Who::Person, Logged::Attempted);
        e.owner = Some(owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some("connect".into());
        e.reason = Some("grant: the authority answered".into());
        if self.audit.write(&e).await.is_err() {
            return Back::Not("The audit log is unavailable; nothing was saved.");
        }
        let stored = self.grant_take(f, c, g, &consent, code).await;
        e.outcome = match stored {
            Ok(()) => Logged::Allowed,
            Err(_) => Logged::Refused,
        };
        e.reason = Some(match stored {
            Ok(()) => "grant: connected".into(),
            Err(why) => format!("grant: not connected: {}", why.0),
        });
        let _ = self.audit.write(&e).await;
        let said = |template| Words::fill(template, vec![Slot::Words(g.service.clone())]);
        match stored {
            Ok(()) => {
                if let Some(a) = &consent.agent {
                    self.sessions.say(
                        a,
                        said("Your owner connected {}. Make the call that needed it again."),
                    );
                }
                Back::Connected(g.service.clone())
            }
            Err(why) => {
                if let Some(a) = &consent.agent {
                    self.sessions.say(
                        a,
                        said("Your owner did not connect {}; don't ask again in this run."),
                    );
                }
                Back::Not(why.1)
            }
        }
    }

    /// Exchanges the code and stores the refresh token. An error is its
    /// reason for the audit log and its words for the person.
    async fn grant_take(
        &self,
        f: &'static Feature,
        c: &Credential,
        g: &Grant,
        consent: &Consent,
        code: Option<&str>,
    ) -> Result<(), (&'static str, &'static str)> {
        const STORE: (&str, &str) = (
            "the secret store is unavailable",
            "sesh's secret store is unavailable; nothing was saved. Try again later.",
        );
        let Some(code) = code.filter(|c| !c.is_empty() && c.len() <= 2048) else {
            return Err((
                "no code came back",
                "Nothing was connected: the sign-in was not finished.",
            ));
        };
        let (client_at, refresh_at) = Self::grant_keys(f, c, g, &consent.owner);
        let client = match self.grant_client(&client_at).await {
            Ok(Some(c)) => c,
            Ok(None) => {
                return Err((
                    "no client is stored",
                    "Nothing was connected: sesh holds no client for you any more.",
                ));
            }
            Err(_) => return Err(STORE),
        };
        let tokens = oauth::exchange(
            g.authority,
            &self.settings.outside,
            &client,
            code,
            &consent.verifier,
            &self.grant_redirect(),
        )
        .await
        .map_err(|why| match why {
            Failed::Down => (
                "the authority could not be reached",
                "Nothing was connected: the service could not be reached. Try again later.",
            ),
            Failed::Gone | Failed::Refused => (
                "the authority refused the code or the client",
                "Nothing was connected: the service refused sesh's client. Your operator checks its id, its secret and its redirect address.",
            ),
        })?;
        // The account that consented is the person's own (threat model
        // F31): its verified address is the one sesh holds for them.
        let theirs = self
            .directory
            .user(consent.owner.as_str())
            .and_then(|u| u.email)
            .and_then(|e| sesh_core::normalize_email(&e));
        let Some(theirs) = theirs else {
            return Err((
                "the person has no address in sesh",
                "Nothing was connected: sesh has no email address for you. Your operator adds it first.",
            ));
        };
        if tokens.email.as_deref() != Some(theirs.as_str()) {
            return Err((
                "another account consented",
                "Nothing was connected: you signed in with an account other than your own address in sesh. Press Connect again and choose that account.",
            ));
        }
        // Every scope the feature declares, or nothing: a grant that
        // would fail later is not kept.
        if let Some(granted) = &tokens.scopes
            && !g.scopes.iter().all(|s| granted.iter().any(|x| x == s))
        {
            return Err((
                "fewer scopes were granted than declared",
                "Nothing was connected: not everything asked for was allowed. Press Connect again and allow all of it.",
            ));
        }
        let Some(refresh) = &tokens.refresh else {
            return Err((
                "no refresh token was issued",
                "Nothing was connected: the service gave no lasting grant.",
            ));
        };
        self.seams
            .secrets
            .put(&refresh_at, refresh)
            .await
            .map_err(|_| STORE)?;
        lock(&self.grants.access).insert(
            (consent.owner.0.clone(), f.id.to_string()),
            (tokens.access.clone(), self.now() + tokens.lasts),
        );
        Ok(())
    }

    /// Forgets `owner`'s grant for `f`, revoked at the authority first if
    /// it answers (a grant it can't reach is forgotten here all the
    /// same). The person's client stays.
    pub(in crate::core) async fn grant_forget(
        &self,
        f: &'static Feature,
        owner: &Owner,
    ) -> Result<(), Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NotFound)?;
        let (_, refresh_at) = Self::grant_keys(f, c, g, owner);
        let secrets = &self.seams.secrets;
        if let Some(t) = secrets.get(&refresh_at).await.map_err(|_| down())? {
            let _ = oauth::revoke(g.authority, &self.settings.outside, &t).await;
            secrets.delete(&refresh_at).await.map_err(|_| down())?;
        }
        self.grant_stale(f, owner);
        Ok(())
    }

    /// Forgets `owner`'s client at `f`'s authority, and first every
    /// grant made with it: each feature of the registry at that
    /// authority, audited before it is done by owner and feature (`f`'s
    /// own is the caller's to audit). The client is deleted last, so a
    /// failure part-way leaves it and the card that forgets it.
    pub(in crate::core) async fn grant_forget_client(
        &self,
        f: &'static Feature,
        owner: &Owner,
    ) -> Result<(), Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NotFound)?;
        let (client_at, _) = Self::grant_keys(f, c, g, owner);
        let fellows = self.registry.iter().copied().filter(|o| {
            o.id != f.id
                && o.grant()
                    .is_some_and(|(_, og)| og.authority.component == g.authority.component)
        });
        for other in fellows {
            let mut e = Entry::new(Who::Person, Logged::Attempted);
            e.owner = Some(owner.0.clone());
            e.feature = Some(other.id.into());
            e.action = Some("connect".into());
            e.reason = Some("grant: forget, with the client".into());
            self.audit
                .write(&e)
                .await
                .map_err(|_| Refusal::Unavailable(AUDIT_DOWN))?;
            let done = self.grant_forget(other, owner).await;
            e.outcome = if done.is_ok() {
                Logged::Allowed
            } else {
                Logged::Failed
            };
            e.reason = Some("grant: forget, with the client: done".into());
            let _ = self.audit.write(&e).await;
            done?;
        }
        self.grant_forget(f, owner).await?;
        self.seams
            .secrets
            .delete(&client_at)
            .await
            .map_err(|_| down())
    }
}

/// A feature's handle on its own grant, for one owner (`cx.grant()`).
pub struct GrantOf<'a> {
    pub(in crate::core) k: &'a Kernel,
    pub(in crate::core) f: &'static Feature,
    pub(in crate::core) owner: &'a Owner,
    pub(in crate::core) rows: super::data::Rows<'a>,
}

impl GrantOf<'_> {
    /// An access token, refreshed if need be. `Refusal::NeedGrant` when
    /// the person hasn't connected: the kernel then asks them to. The
    /// core's alone (`cx.mcp`, `cx.rest`): a feature never holds one.
    pub(in crate::core) async fn token(&self) -> Result<SecretValue, Refusal> {
        super::cx::not_holding(&self.rows, "a grant's token");
        self.k.grant_token(self.f, self.owner).await
    }

    /// Whether the person's client is stored, and whether they connected.
    pub async fn status(&self) -> Result<Status, Refusal> {
        self.k.grant_status(self.f, self.owner).await
    }
}

#[cfg(test)]
mod tests;
