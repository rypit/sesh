//! The credential card (specs/037 contract §8; ADR 0039, ADR 0043 d11;
//! constitution III): the face of a one-time form where the person types
//! a site's login for a feature that asked for it (`NeedCredential`).
//!
//! - It is opened by a one-use grant bound to its owner, the feature and
//!   the host, lasting `Settings::login_card_secs`; its secret is in the
//!   address's fragment only.
//! - Every word on it is the core's, but the validated host name.
//! - Saving needs a password (and a code's seed that is one, if given),
//!   is audited first with the host and never a value, and stores once,
//!   through the secret-store seam, under the feature's site-login
//!   credential for that owner and host. A second answer is refused.
//!   Nothing typed is echoed: not in the reply, a later state, a notice,
//!   a run's record or the audit log.
//! - Declining is audited first, stores nothing, and ends the card.
//! - When a login is stored already (the site refused it, or the person
//!   asked to replace it), the card also forgets it: a second tap, audited
//!   first, removing the login and its site's row (`site_logins`), ending
//!   the card; the waiting agent is told the person declined.
//! - Saving records the site in `site_logins` (the host, when, by the
//!   person): what a feature lists, never the login.
//! - The agent whose call asked is told in its next result that the login
//!   was provided or declined, in the core's words.

use super::model::icon::Icon;
use super::model::words::{Host, Line, Slot, Words};
use super::model::{Action, Block, Card, Field, Input, Style, Target};
use super::{Opened, USED, bad};
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::credentials::{Login, STORE_DOWN, store_key};
use crate::core::declare::{Credential, CredentialKind, Feature, Whose};
use crate::core::kernel::{Kernel, Refused};
use crate::core::seams::secrets::SecretValue;
use serde_json::{Value, json};

const LABEL: Words = Words::new("Login needed");

/// On a card for a site with no login saved: the agent chose the site.
pub(in crate::core) const NEW_SITE: &str = "You haven't saved a login for this site before, and your agent chose it. Check the address is one you use: a look-alike would get your password. If you aren't sure, choose Not now.";

/// On a card whose address is written in another alphabet (`xn--`).
pub(in crate::core) const OTHER_ALPHABET: &str = "This address uses letters from another alphabet, shown as xn--. Sites that copy a known name do this.";

/// The site-login credential a feature declares for its people: where a
/// login typed on its card is kept. None: it can't ask for one.
pub(in crate::core) fn credential_of(f: &Feature) -> Option<&'static Credential> {
    f.reaches
        .credentials
        .iter()
        .find(|c| c.kind == CredentialKind::SiteLogin && c.whose == Whose::Person)
}

/// A one-time code's seed: base32, 16 to 128 letters once spaces and
/// padding are gone.
fn seed(s: &str) -> Option<String> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .collect::<String>()
        .to_ascii_uppercase();
    ((16..=128).contains(&t.len())
        && t.chars()
            .all(|c| c.is_ascii_uppercase() || ('2'..='7').contains(&c)))
    .then_some(t)
}

/// Where a credential card stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core) enum Stands {
    /// No login is stored for the site.
    Missing,
    /// One is: typing another replaces it.
    Stored,
    /// The card was answered.
    Used,
}

/// The credential card for `host`, drawn from where it stands alone (and
/// so from a fixture). Every word is the core's but the host.
pub(in crate::core) fn draw(host: Host, stands: Stands) -> Card {
    let card = Card::new(Icon::Password, LABEL);
    if stands == Stands::Used {
        return card
            .with(Block::Heading(Line::from(Words::fill(
                "Your login for {}",
                vec![Slot::Host(host)],
            ))))
            .with(Block::Note(Line::from(USED)));
    }
    let heading = if stands == Stands::Stored {
        "Replace your login for {}"
    } else {
        "Your agent needs a login for {}"
    };
    let punycode = host.as_str().split('.').any(|l| l.starts_with("xn--"));
    let mut card = card.with(Block::Heading(Line::from(Words::fill(
        heading,
        vec![Slot::Host(host)],
    ))));
    // F3 (specs/061): the agent chose this site and no login was ever saved
    // for it, so the card says so; a look-alike address is how a login is
    // phished.
    if stands == Stands::Missing {
        card = card.with(Block::Warn(Words::new(NEW_SITE)));
    }
    if punycode {
        card = card.with(Block::Warn(Words::new(OTHER_ALPHABET)));
    }
    card.with(Block::Note(Line::from(
        "It goes to sesh's secret store. Your agent can use it on this site only, and never sees it.",
    )))
    .with(Block::Form(vec![
        Field {
            id: "username",
            label: Words::new("User name"),
            input: Input::Text {
                value: None,
                max: 200,
            },
        },
        Field {
            id: "password",
            label: Words::new("Password"),
            input: Input::Password { max: 500 },
        },
        Field {
            id: "totp",
            label: Words::new("Code key, if the site uses one"),
            input: Input::Password { max: 200 },
        },
    ]))
    .with(Block::Buttons {
        actions: {
            let mut a = vec![
                Action {
                    verb: "save",
                    label: Words::new("Save"),
                    style: Style::Main,
                    target: Target::Post {
                        path: "act",
                        collect: &["username", "password", "totp"],
                    },
                },
                Action {
                    verb: "decline",
                    label: Words::new("Not now"),
                    style: Style::Alt,
                    target: Target::Post {
                        path: "act",
                        collect: &[],
                    },
                },
            ];
            if stands == Stands::Stored {
                a.push(Action {
                    verb: "forget",
                    label: Words::new("Forget it"),
                    style: Style::Danger {
                        ask: Words::new(
                            "Forget this login? Your agent can't log in there until you add one again.",
                        ),
                        go: Words::new("Forget it"),
                        keep: Words::new("Keep"),
                    },
                    target: Target::Post {
                        path: "act",
                        collect: &[],
                    },
                });
            }
            a
        },
        expires: None,
    })
}

impl Kernel {
    /// The feature and host a credential card is for.
    fn login_of(
        &self,
        o: &Opened,
    ) -> Result<(&'static Feature, &'static Credential, Host), Refused> {
        let about = o.about.as_deref().ok_or_else(bad)?;
        let (feature, host) = about.split_once('/').ok_or_else(bad)?;
        let f = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == feature)
            .ok_or_else(bad)?;
        let c = credential_of(f).ok_or_else(bad)?;
        let host = Host::new(host).ok_or_else(bad)?;
        Ok((f, c, host))
    }

    pub(in crate::core) async fn login_card(&self, o: &Opened) -> Result<Card, Refused> {
        let (f, c, host) = self.login_of(o)?;
        if o.used {
            return Ok(draw(host, Stands::Used));
        }
        let key = store_key(f.id, c, o.owner.as_str(), Some(host.as_str()));
        // Whether this replaces a login is the store's answer, never the
        // card's.
        let stored = self
            .seams
            .secrets
            .get(&key)
            .await
            .map_err(|_| Refused {
                status: 503,
                message: STORE_DOWN.text(),
            })?
            .is_some();
        Ok(draw(
            host,
            if stored {
                Stands::Stored
            } else {
                Stands::Missing
            },
        ))
    }

    pub(in crate::core) async fn login_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &Value,
    ) -> Result<String, Refused> {
        let (f, c, host) = self.login_of(o)?;
        let refused = |status, m: &str| Refused {
            status,
            message: m.into(),
        };
        if o.used {
            return Err(refused(409, USED));
        }
        let login = match verb {
            "save" => {
                let text = |k: &str| sent[k].as_str().unwrap_or("").to_string();
                let password = text("password");
                if password.is_empty() || password.chars().count() > 500 {
                    return Err(refused(400, "A password is needed. Nothing was saved."));
                }
                let username = text("username");
                if username.chars().count() > 200 {
                    return Err(refused(
                        400,
                        "That user name is too long. Nothing was saved.",
                    ));
                }
                let totp = match text("totp").trim() {
                    "" => None,
                    t => Some(seed(t).ok_or_else(|| {
                        refused(400, "That isn't a code key. Nothing was saved.")
                    })?),
                };
                Some(Login {
                    username: SecretValue::new(username),
                    password: SecretValue::new(password),
                    totp: totp.map(SecretValue::new),
                })
            }
            "decline" | "forget" => None,
            _ => return Err(refused(400, "This card has no such button.")),
        };
        let key = store_key(f.id, c, o.owner.as_str(), Some(host.as_str()));
        // Only a stored login can be forgotten: the store says, never the
        // card.
        if verb == "forget" {
            match self.seams.secrets.get(&key).await {
                Ok(Some(_)) => {}
                Ok(None) => return Err(refused(404, "No login is stored for this site.")),
                Err(_) => return Err(refused(503, &STORE_DOWN.text())),
            }
        }
        // Only one answer wins, and it stands only once its row is written.
        match self.use_grant(o).await {
            Ok(true) => {}
            Ok(false) => return Err(refused(409, USED)),
            Err(_) => return Err(refused(503, "Cards are unavailable.")),
        }
        let mut e = Entry::new(Who::Person, Logged::Attempted);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some("login".into());
        e.args = json!({"site": host.as_str()});
        e.reason = Some(match (verb, login.is_some()) {
            ("forget", _) => "credential card: forgetting".into(),
            (_, true) => "credential card: saving".into(),
            _ => "credential card: declined".into(),
        });
        let unuse = || async {
            {
                let id = o.grant.clone();
                let _ = self
                    .in_tx(&o.owner, |rows| {
                        Box::pin(async move {
                            rows.execute(
                                "UPDATE card_grants SET used_at = NULL WHERE id = $1",
                                &[&id],
                            )
                            .await
                        })
                    })
                    .await;
            }
        };
        let audit_down = || refused(503, "The audit log is unavailable; nothing was saved.");
        let agent = o.agent.clone();
        // A forget and a save are each their attempt, the step and its
        // outcome, and neither happens without the first (ADR 0107 d4); a
        // decline changes nothing and is the one row.
        if verb == "forget" {
            let (fid, h) = (f.id.to_string(), host.as_str().to_string());
            let forget = async {
                let gone = self.seams.secrets.delete(&key).await.is_ok();
                let row = self
                    .in_tx(&o.owner, |rows| {
                        Box::pin(async move {
                            rows.execute(
                                "DELETE FROM site_logins WHERE feature = $1 AND host = $2",
                                &[&fid, &h],
                            )
                            .await
                        })
                    })
                    .await
                    .is_ok();
                Ok::<_, std::convert::Infallible>((gone, row))
            };
            let forgot = self
                .audit
                .step(e.clone(), forget, |r| {
                    let how = if matches!(r, Ok((true, true))) {
                        Logged::Allowed
                    } else {
                        Logged::Failed
                    };
                    (how, Some("credential card: forgotten".into()))
                })
                .await;
            let Ok(Ok((gone, _))) = forgot else {
                unuse().await;
                return Err(audit_down());
            };
            if !gone {
                return Err(refused(503, &STORE_DOWN.text()));
            }
        } else if login.is_none() && self.audit.write(&e).await.is_err() {
            unuse().await;
            return Err(audit_down());
        }
        let Some(login) = login else {
            if let Some(a) = &agent {
                // A run that ended waiting on it gets no follow-up.
                self.login_answered(&o.owner, a, f.id, host.as_str(), false)
                    .await;
                self.sessions.say(
                    a,
                    Words::fill(
                        "Your owner declined to give a login for {}; don't ask again in this run.",
                        vec![Slot::Host(host)],
                    ),
                );
            }
            return Ok(if verb == "forget" {
                "Forgotten.".into()
            } else {
                "Nothing was saved.".into()
            });
        };
        let saved = self
            .audit
            .step(e, self.seams.secrets.put(&key, &login.to_value()), |r| {
                let how = if r.is_ok() {
                    Logged::Allowed
                } else {
                    Logged::Failed
                };
                (how, Some("credential card: saved".into()))
            })
            .await;
        let Ok(stored) = saved else {
            unuse().await;
            return Err(audit_down());
        };
        if stored.is_err() {
            unuse().await;
            return Err(refused(503, &STORE_DOWN.text()));
        }
        // Which sites have a login: the host, when, by the person.
        let (fid, h, at) = (f.id.to_string(), host.as_str().to_string(), self.now());
        let _ = self
            .in_tx(&o.owner, |rows| {
                Box::pin(async move {
                    crate::core::credentials::record_login(&rows, &fid, &h, at, "person").await
                })
            })
            .await;
        if let Some(a) = &agent {
            self.sessions.say(
                a,
                Words::fill(
                    "Your owner provided the login for {}.",
                    vec![Slot::Host(host.clone())],
                ),
            );
            // A run that ended waiting on it carries on (d19).
            self.login_answered(&o.owner, a, f.id, host.as_str(), true)
                .await;
        }
        Ok("Saved.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::render;
    use super::*;

    #[test]
    fn a_site_with_no_login_saved_carries_a_warning() {
        let host = |h| Host::new(h).expect("a host");
        let new = render::card(&draw(host("shop.example"), Stands::Missing));
        assert!(
            new.contains("You haven&#39;t saved a login")
                || new.contains("You haven't saved a login"),
            "{new}"
        );
        assert!(new.contains("class=warn"));
        let saved = render::card(&draw(host("shop.example"), Stands::Stored));
        assert!(!saved.contains("class=warn"), "{saved}");
        let other = render::card(&draw(host("xn--shp-qla.example"), Stands::Stored));
        assert!(other.contains("another alphabet"), "{other}");
        let used = render::card(&draw(host("xn--shp-qla.example"), Stands::Used));
        assert!(!used.contains("class=warn"), "{used}");
    }
}
