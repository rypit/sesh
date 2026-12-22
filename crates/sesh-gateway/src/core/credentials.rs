//! A feature's credentials (specs/037 contract §4 `secrets`; ADR 0043 d5;
//! constitution III): `cx.secrets` reads the credentials the feature
//! declared, for the owner the kernel derived, through the secret-store
//! seam. It reads, and forgets a person's own; it never stores one:
//! storing is the core's credential card alone (a person types it), or
//! the operator's. A value is a [`SecretValue`]: never logged, audited or
//! returned in a result.
//!
//! Where a value is kept is the core's rule, [`store_key`]: the feature's
//! name and the credential's, and for a person's own a digest of whose
//! (and of which site, for a site login; a grant keeps the person's
//! client and refresh token, `core/grants.rs`). No feature can name
//! another's.

use super::cx::{Owner, Refusal};
use super::declare::{Authority, Credential, CredentialKind, Feature, Whose, Words};
use super::kernel::Kernel;
use super::seams::secrets::SecretValue;
use crate::core::cards::model::words::Host;
use serde_json::json;

/// A site's login, as the person typed it on the credential card.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub username: SecretValue,
    pub password: SecretValue,
    /// The seed of the site's one-time codes, if it uses them.
    pub totp: Option<SecretValue>,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Login(…)")
    }
}

impl Login {
    /// As the store keeps it.
    pub(in crate::core) fn to_value(&self) -> SecretValue {
        SecretValue::new(
            json!({"username": self.username.expose(), "password": self.password.expose(),
                "totp": self.totp.as_ref().map(|t| t.expose())})
            .to_string(),
        )
    }

    fn from_value(v: &SecretValue) -> Option<Login> {
        let j: serde_json::Value = serde_json::from_str(v.expose()).ok()?;
        let s = |k: &str| j[k].as_str().map(|x| SecretValue::new(x.to_string()));
        Some(Login {
            username: s("username")?,
            password: s("password")?,
            totp: s("totp"),
        })
    }
}

fn digest(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(parts.join("\0").as_bytes());
    h.iter().take(16).map(|b| format!("{b:02X}")).collect()
}

/// Where a feature's credential is kept: `FEATURE__NAME` for the
/// install's, `FEATURE__NAME__P<digest>` for a person's,
/// `FEATURE__NAME__S<digest>` for a person's login on one site.
pub fn store_key(feature: &str, c: &Credential, owner: &str, host: Option<&str>) -> String {
    let base = sesh_core::credential_key(feature, c.name);
    match (c.whose, c.kind, host) {
        (Whose::Install, _, _) => base,
        (Whose::Person, CredentialKind::Key, _) => format!("{base}__P{}", digest(&[owner])),
        (Whose::Person, CredentialKind::SiteLogin, h) => {
            format!("{base}__S{}", digest(&[owner, h.unwrap_or("")]))
        }
        (Whose::Person, CredentialKind::Grant(_), _) => {
            format!("{base}__G{}", digest(&[owner, "refresh"]))
        }
    }
}

/// Where the person's own client at an authority is kept (its id and
/// secret): once a person and an authority, whichever feature's card it
/// was typed on (specs/042). Its four parts are no feature's
/// credential's, which has at most three.
pub fn client_key(authority: &Authority, owner: &str) -> String {
    format!(
        "GRANT__CLIENT__{}__G{}",
        authority.component.to_ascii_uppercase().replace('-', "_"),
        digest(&[owner, "client"])
    )
}

/// Whether a credential's name is one the store can keep.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !n.contains("__")
}

pub(in crate::core) const STORE_DOWN: Words =
    Words::new("The credential store is unavailable; nothing was done.");
const UNDECLARED: Words = Words::new("This feature declares no such credential.");

/// A feature's handle on its own credentials, for one owner.
pub struct Secrets<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    owner: &'a Owner,
    rows: super::data::Rows<'a>,
}

/// One site a person has a login stored for (`site_logins`): never the
/// login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLogin {
    pub host: Host,
    pub saved_at: i64,
    /// Typed by the person on the credential card, or not.
    pub by_person: bool,
}

impl<'a> Secrets<'a> {
    pub(in crate::core) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        rows: super::data::Rows<'a>,
    ) -> Self {
        Secrets { k, f, owner, rows }
    }

    fn declared(&self, name: &str, kind: CredentialKind) -> Result<&'static Credential, Refusal> {
        self.f
            .credentials
            .iter()
            .find(|c| c.name == name && c.kind == kind)
            .ok_or(Refusal::Invalid(UNDECLARED))
    }

    /// The value of the key credential `name`: the person's own, or the
    /// install's. `None` when it isn't set: the feature answers "not set
    /// up yet". The store down is a refusal; nothing was done.
    pub async fn get(&self, name: &str) -> Result<Option<SecretValue>, Refusal> {
        let c = self.declared(name, CredentialKind::Key)?;
        let key = store_key(self.f.id, c, self.owner.as_str(), None);
        self.k
            .seams
            .secrets
            .get(&key)
            .await
            .map_err(|_| Refusal::Unavailable(STORE_DOWN))
    }

    /// The person's login for `host`, under the site-login credential
    /// `name`.
    pub async fn login(&self, name: &str, host: &Host) -> Result<Option<Login>, Refusal> {
        let c = self.declared(name, CredentialKind::SiteLogin)?;
        let key = store_key(self.f.id, c, self.owner.as_str(), Some(host.as_str()));
        let v = self
            .k
            .seams
            .secrets
            .get(&key)
            .await
            .map_err(|_| Refusal::Unavailable(STORE_DOWN))?;
        Ok(v.as_ref().and_then(Login::from_value))
    }

    /// The sites the person has a login stored for under the site-login
    /// credential `name`, by host: what the core recorded when the login
    /// was saved, never the login.
    pub async fn logins(&self, name: &str) -> Result<Vec<StoredLogin>, Refusal> {
        self.declared(name, CredentialKind::SiteLogin)?;
        let rows = self
            .rows
            .query(
                "SELECT host, saved_at, saved_by FROM site_logins WHERE feature = $1 \
                 ORDER BY host",
                &[&self.f.id],
            )
            .await?;
        let mut out = vec![];
        for r in rows {
            let host: String = super::data::col(&r, "host")?;
            // Only a host the core validated when it was saved is shown.
            let Some(host) = Host::new(&host) else {
                continue;
            };
            let by: String = super::data::col(&r, "saved_by")?;
            out.push(StoredLogin {
                host,
                saved_at: super::data::col(&r, "saved_at")?,
                by_person: by == "person",
            });
        }
        Ok(out)
    }

    /// Forgets the person's own credential `name` (for `host`, a site
    /// login's, and its row in `site_logins`). The install's can't be
    /// forgotten here.
    pub async fn forget(&self, name: &str, host: Option<&Host>) -> Result<(), Refusal> {
        let c = self
            .f
            .credentials
            .iter()
            .find(|c| c.name == name && c.whose == Whose::Person)
            .ok_or(Refusal::Invalid(UNDECLARED))?;
        let key = store_key(self.f.id, c, self.owner.as_str(), host.map(|h| h.as_str()));
        self.k
            .seams
            .secrets
            .delete(&key)
            .await
            .map_err(|_| Refusal::Unavailable(STORE_DOWN))?;
        if let (Some(h), CredentialKind::SiteLogin) = (host, c.kind) {
            self.rows
                .execute(
                    "DELETE FROM site_logins WHERE feature = $1 AND host = $2",
                    &[&self.f.id, &h.as_str()],
                )
                .await?;
        }
        Ok(())
    }
}

/// Where a value moved out of the person's own content is kept
/// (specs/108 FR-032, ADR 0104): `FEATURE__FOUND__F<digest>` of the owner,
/// the place it came from (a file's id) and its number there. No feature
/// names another's, and none reads one back yet.
pub fn found_key(feature: &str, owner: &str, place: &str, n: usize) -> String {
    format!(
        "{}__F{}",
        sesh_core::credential_key(feature, "FOUND"),
        digest(&[owner, place, &n.to_string()])
    )
}

impl Secrets<'_> {
    /// Keeps a value the person moved out of their own content (a key
    /// found in one of their files), as their `n`th from `place`: for an
    /// action no agent is offered (the person's card, the operator).
    /// Nothing returns it.
    pub async fn keep_found(
        &self,
        place: &str,
        n: usize,
        value: &SecretValue,
    ) -> Result<(), Refusal> {
        let key = found_key(self.f.id, self.owner.as_str(), place, n);
        self.k
            .seams
            .secrets
            .put(&key, value)
            .await
            .map_err(|_| Refusal::Unavailable(STORE_DOWN))
    }

    /// Forgets the values moved out of `place` (its first `count`), as
    /// the place itself goes.
    pub async fn forget_found(&self, place: &str, count: usize) -> Result<(), Refusal> {
        for n in 0..count {
            let key = found_key(self.f.id, self.owner.as_str(), place, n);
            self.k
                .seams
                .secrets
                .delete(&key)
                .await
                .map_err(|_| Refusal::Unavailable(STORE_DOWN))?;
        }
        Ok(())
    }
}

#[cfg(test)]
impl Secrets<'_> {
    /// Test builds: stores the person's login for `host` as the
    /// credential card does (the secret, then its site's row), for a
    /// feature's seed or test.
    pub async fn store_for_test(
        &self,
        name: &str,
        host: &Host,
        login: &Login,
        now: i64,
    ) -> Result<(), Refusal> {
        let c = self.declared(name, CredentialKind::SiteLogin)?;
        let key = store_key(self.f.id, c, self.owner.as_str(), Some(host.as_str()));
        self.k
            .seams
            .secrets
            .put(&key, &login.to_value())
            .await
            .map_err(|_| Refusal::Unavailable(STORE_DOWN))?;
        record_login(&self.rows, self.f.id, host.as_str(), now, "person").await?;
        Ok(())
    }
}

/// Records that `owner` has a login stored for `host` under `feature`'s
/// site-login credential: the host, when and by whom; never the login.
pub(in crate::core) async fn record_login(
    rows: &super::data::Rows<'_>,
    feature: &str,
    host: &str,
    at: i64,
    by: &str,
) -> Result<(), super::data::Error> {
    rows.execute(
        "INSERT INTO site_logins (feature, host, saved_at, saved_by) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (owner, feature, host) DO UPDATE SET saved_at = $3, saved_by = $4",
        &[&feature, &host, &at, &by],
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_credential_is_kept_names_its_feature_and_hides_whose() {
        let token = Credential {
            name: "TOKEN",
            whose: Whose::Install,
            kind: CredentialKind::Key,
            rotate: None,
        };
        let mine = Credential {
            name: "TOKEN",
            whose: Whose::Person,
            kind: CredentialKind::Key,
            rotate: None,
        };
        let login = Credential {
            name: "LOGIN",
            whose: Whose::Person,
            kind: CredentialKind::SiteLogin,
            rotate: None,
        };
        assert_eq!(store_key("probe", &token, "ana", None), "PROBE__TOKEN");
        let a = store_key("probe", &mine, "ana", None);
        let b = store_key("probe", &mine, "ben", None);
        assert!(a.starts_with("PROBE__TOKEN__P") && a != b);
        assert!(!a.contains("ana"));
        let s = store_key("probe", &login, "ana", Some("bank.example"));
        assert!(s.starts_with("PROBE__LOGIN__S") && !s.contains("bank"));
        assert_ne!(s, store_key("probe", &login, "ana", Some("shop.example")));
        assert_ne!(s, store_key("other", &login, "ana", Some("bank.example")));
        for ok in ["TOKEN", "API_KEY2"] {
            assert!(valid_name(ok));
        }
        for bad in ["", "token", "A__B", "1X", "A-B"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }
}
