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
//!   another browser stores nothing. Which account the person signs in
//!   with at the authority is theirs to choose: they typed the client
//!   and pressed Connect themselves.
//! - Two calls needing a new access token at once make one request. A
//!   rotated refresh token replaces the old one. An authority that says
//!   the grant is gone has it forgotten here: the next call asks the
//!   person to connect again.
//! - No token, client secret, code or state is logged, audited, returned
//!   to an agent or drawn on a card.

use super::audit::{Entry, Outcome as Logged, Who};
use super::credentials::{STORE_DOWN, client_key, store_key};
use super::cx::{Cx, Outcome, Owner, Refusal};
use super::declare::{Action, Credential, Does, Feature, Grant, Outside, Print, Surfaces, Words};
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
const SECRET_REFUSED: &str = "{} refused the client's id or secret that sesh holds for this person. They press Forget the client on their connect card and type both again.";
/// After a refused call's words, for a grant whose authority says how
/// it is set up: where the fix is told (specs/096 FR-010).
const CHECK: &str = "{} If it has refused everything since they connected, their connect page for {} says what to check at {}; whoever runs sesh prints its link with `sesh card {} connect <person>`.";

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
    /// Nothing was stored; why, in the core's words or the ones the
    /// authority's setup declares.
    Not(Words),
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

    /// The lock a person's grant for a feature is refreshed and forgotten
    /// under: one of the two at a time.
    fn grant_lock(&self, key: &Key) -> Arc<tokio::sync::Mutex<()>> {
        lock(&self.grants.refreshing)
            .entry(key.clone())
            .or_default()
            .clone()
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
        let one = self.grant_lock(&key);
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
                // The person took it back, or it lapsed: forgotten here,
                // and not without its row first (ADR 0107 d4). Left in
                // place, the next call finds it gone again.
                let mut e = Entry::new(Who::Core, Logged::Attempted);
                e.owner = Some(owner.0.clone());
                e.feature = Some(f.id.into());
                e.action = Some("connect".into());
                e.reason = Some("grant: gone at the authority".into());
                self.audit
                    .step(e, self.seams.secrets.delete(&refresh_at), |gone| {
                        if gone.is_ok() {
                            (
                                Logged::Allowed,
                                Some("grant: gone at the authority; forgotten".into()),
                            )
                        } else {
                            (
                                Logged::Failed,
                                Some("grant: gone at the authority; not forgotten".into()),
                            )
                        }
                    })
                    .await
                    .map_err(|_| Refusal::Unavailable(AUDIT_DOWN))?
                    .map_err(|_| down())?;
                lock(&self.grants.access).remove(&key);
                Err(Refusal::NeedGrant)
            }
            Err(Failed::Down) => Err(Refusal::Outside(Words::fill(UNREACHED, service()))),
            Err(Failed::Client) => Err(Refusal::Outside(Words::fill(SECRET_REFUSED, service()))),
            Err(Failed::Refused | Failed::Redirect) => {
                Err(Refusal::Outside(Words::fill(CLIENT_REFUSED, service())))
            }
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

    /// The redirect address every consent sends and a person's client
    /// must list: this install's own. `None` when the gateway doesn't
    /// know its address.
    pub(in crate::core) fn grant_redirect(&self) -> Option<String> {
        let base = self.settings.cards_base.trim_end_matches('/');
        (!base.is_empty()).then(|| format!("{base}{BACK}"))
    }

    /// `refused`, a 401's or a 403's words from a service reached with
    /// `f`'s grant, followed by where the fix is told when the grant's
    /// authority declares a setup (specs/096 FR-010).
    pub(in crate::core) fn grant_refused(&self, f: &Feature, refused: Words) -> Words {
        match f
            .grant()
            .and_then(|(_, g)| g.authority.setup.map(|s| (g, s)))
        {
            Some((g, s)) => Words::fill(
                CHECK,
                vec![
                    Slot::Words(refused),
                    Slot::Words(g.service.clone()),
                    Slot::Words(s.name.clone()),
                    Slot::Words(Words::new(f.id)),
                ],
            ),
            None => refused,
        }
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
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let (c, g) = f.grant()?;
        let (client_at, _) = Self::grant_keys(f, c, g, &owner);
        let client = self.grant_client(&client_at).await.ok()??;
        oauth::consent_address(
            g.authority,
            &self.settings.outside,
            &client.id,
            &self.grant_redirect()?,
            g.scopes,
            &state,
            &verifier,
        )
        .map(|to| Went { to, binder })
    }

    /// `GET /grant/back`: the authority sent the person back with `state`
    /// and a `code`, or without one and with its `error` (they said no,
    /// or it refused), in the browser that carries `binder`, the cookie
    /// its window was given. The state is used up whatever comes of it.
    /// `error` is only matched against what the authority's setup
    /// declares: it is never shown, logged or audited.
    pub async fn grant_back(
        &self,
        state: &str,
        code: Option<&str>,
        error: Option<&str>,
        binder: Option<&str>,
    ) -> Back {
        const LAPSED: Words = Words::new(
            "This sign-in has lapsed or was already used. Press Connect on the card again.",
        );
        const ELSEWHERE: Words = Words::new(
            "This sign-in was started in another browser; nothing was connected. Press Connect on the card again, and finish in the window it opens.",
        );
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
            self.audit.note(&e).await;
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
        // Its attempt, the answer taken, its outcome: nothing is saved
        // without the first (ADR 0107 d4).
        let stored = self
            .audit
            .step(
                e,
                self.grant_take(f, c, g, &consent, code, error),
                |stored| match stored {
                    Ok(()) => (Logged::Allowed, Some("grant: connected".into())),
                    Err(why) => (
                        Logged::Refused,
                        Some(format!("grant: not connected: {}", why.0)),
                    ),
                },
            )
            .await;
        let Ok(stored) = stored else {
            return Back::Not(Words::new(
                "The audit log is unavailable; nothing was saved.",
            ));
        };
        let stored = stored.map_err(|why| why.1);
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
                Back::Not(why)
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
        error: Option<&str>,
    ) -> Result<(), (&'static str, Words)> {
        let said = |reason: &'static str, words: &'static str| (reason, Words::new(words));
        let named = |reason: &'static str, template: &'static str| {
            (
                reason,
                Words::fill(template, vec![Slot::Words(g.service.clone())]),
            )
        };
        let store = || {
            said(
                "the secret store is unavailable",
                "sesh's secret store is unavailable; nothing was saved. Try again later.",
            )
        };
        let Some(code) = code.filter(|c| !c.is_empty() && c.len() <= 2048) else {
            // What the authority sent in place of a code picks the words
            // its setup declares for it; the value itself goes nowhere.
            let declared = error.and_then(|e| {
                g.authority
                    .setup?
                    .denials
                    .iter()
                    .find(|(name, _)| *name == e)
            });
            return Err(match declared {
                Some((_, words)) => said("the authority said why no code came back", words),
                None => said(
                    "no code came back",
                    "Nothing was connected: the sign-in was not finished. Press Connect on the card again.",
                ),
            });
        };
        let (client_at, refresh_at) = Self::grant_keys(f, c, g, &consent.owner);
        let client = match self.grant_client(&client_at).await {
            Ok(Some(c)) => c,
            Ok(None) => {
                return Err(said(
                    "no client is stored",
                    "Nothing was connected: sesh holds no client for you any more.",
                ));
            }
            Err(_) => return Err(store()),
        };
        let Some(redirect) = self.grant_redirect() else {
            return Err(said(
                "the gateway doesn't know its address",
                "Nothing was connected: sesh doesn't know its own address.",
            ));
        };
        let tokens = oauth::exchange(
            g.authority,
            &self.settings.outside,
            &client,
            code,
            &consent.verifier,
            &redirect,
        )
        .await
        .map_err(|why| match why {
            Failed::Down => named(
                "the authority could not be reached",
                "Nothing was connected: {} could not be reached for your sign-in. Press Connect on the card again in a while.",
            ),
            Failed::Client => named(
                "the authority refused the client's id or secret",
                "Nothing was connected: {} was signed in to, but the client's id or secret that sesh holds was refused. On the card, press Forget the client, then type both again. A secret is shown only once where the client was made; if it is lost, add a new one to the client there.",
            ),
            Failed::Redirect => named(
                "the authority refused the redirect address",
                "Nothing was connected: the client doesn't list this install's address. The card shows the address to add to the client; a change there can take a while to apply.",
            ),
            Failed::Gone => named(
                "the authority refused the code",
                "Nothing was connected: the sign-in's code was refused, as one used twice or left too long is. Press Connect on the card again.",
            ),
            Failed::Refused => named(
                "the authority refused the request",
                "Nothing was connected: {} refused sesh's request. Check the client on the card: its id, its secret and the address it must list.",
            ),
        })?;
        // Every scope the feature declares, or nothing: a grant that
        // would fail later is not kept.
        if let Some(granted) = &tokens.scopes
            && !g.scopes.iter().all(|s| granted.iter().any(|x| x == s))
        {
            return Err(said(
                "fewer scopes were granted than declared",
                "Nothing was connected: not everything asked for was allowed. Press Connect on the card again and allow all of it: tick every box the sign-in lists.",
            ));
        }
        let Some(refresh) = &tokens.refresh else {
            return Err(said(
                "no refresh token was issued",
                "Nothing was connected: the service gave no lasting grant.",
            ));
        };
        self.seams
            .secrets
            .put(&refresh_at, refresh)
            .await
            .map_err(|_| store())?;
        lock(&self.grants.access).insert(
            (consent.owner.0.clone(), f.id.to_string()),
            (tokens.access.clone(), self.now() + tokens.lasts),
        );
        Ok(())
    }

    /// Forgets `owner`'s grant for `f`, revoked at the authority first if
    /// it answers (a grant it can't reach is forgotten here all the
    /// same). The person's client stays. It waits for a refresh under
    /// way, under the lock `grant_token` refreshes under: a refresh that
    /// ended after this did would store its access token, or a rotated
    /// refresh token, for a grant the person had taken back (#253). What
    /// is revoked and deleted is then what that refresh left.
    pub(in crate::core) async fn grant_forget(
        &self,
        f: &'static Feature,
        owner: &Owner,
    ) -> Result<(), Refusal> {
        let (c, g) = f.grant().ok_or(Refusal::NotFound)?;
        let (_, refresh_at) = Self::grant_keys(f, c, g, owner);
        let one = self.grant_lock(&(owner.0.clone(), f.id.to_string()));
        let _held = one.lock().await;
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
                .step(e, self.grant_forget(other, owner), |done| {
                    let how = if done.is_ok() {
                        Logged::Allowed
                    } else {
                        Logged::Failed
                    };
                    (how, Some("grant: forget, with the client: done".into()))
                })
                .await
                .map_err(|_| Refusal::Unavailable(AUDIT_DOWN))??;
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

/// `status`, the one action that says where a feature's grant stands
/// (specs/113, ADR 0108): a feature that declares a grant lists it among
/// its actions, and the operator runs it as `sesh <feature> status
/// <owner>`. It answers whether the person's client is stored and
/// whether they connected this feature; and, where the feature declares
/// tools (`Outside::tools`), `server` (every declared tool server could
/// be asked for its list, which needs no grant) and `missing` (the
/// declared tools no list had, in declared order; empty when a server
/// couldn't be asked).
pub const STATUS: Action = Action {
    id: "status",
    about: Words::new(
        "Whether the person's client is stored, whether they connected this feature, and \
which of the tools it declares its servers lack.",
    ),
    does: Does::Read,
    surfaces: Surfaces {
        tool: None,
        command: Some(Print::Json),
    },
    run: crate::typed!(status),
};

fn status<'a>(
    cx: &'a mut Cx<'_>,
    _: super::input::NoArgs,
) -> futures_util::future::BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.grant().status().await?;
        let mut said = serde_json::json!({"client": s.client, "connected": s.connected});
        let servers: Vec<&Outside> = cx
            .feature()
            .reaches
            .outside
            .iter()
            .filter(|o| !o.tools.is_empty())
            .collect();
        if !servers.is_empty() {
            // A server lists its tools to anyone; when one can't be
            // asked, the rest is still said.
            let (mut listed, mut missing) = (true, vec![]);
            for o in servers {
                match cx.mcp_tools(o.component).await {
                    Ok(has) => missing.extend(
                        o.tools
                            .iter()
                            .copied()
                            .filter(|t| !has.iter().any(|l| l == t)),
                    ),
                    Err(_) => {
                        listed = false;
                        missing.clear();
                        break;
                    }
                }
            }
            said["server"] = serde_json::json!(listed);
            said["missing"] = serde_json::json!(missing);
        }
        Ok(Outcome::result(said))
    })
}

#[cfg(test)]
mod tests;
