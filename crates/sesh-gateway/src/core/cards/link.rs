//! An outside link's page (specs/090 FR-008, ADR 0086 d4): where a link
//! in a reply leads when sesh didn't see its address this turn. It shows
//! the site and the whole address as outside text, never as a link, and
//! the reasons in the core's own words; "Open it" opens the address only
//! after the person presses it, audited with no address.

use super::model::icon::Icon;
use super::model::words::{Line, Words};
use super::model::{Action, Block, Card, Fact, SiteView, Style, Target, Value};
use super::{Acted, CORE, LINK, Opened, bad};
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::cx::{AgentId, Owner};
use crate::core::kernel::{Kernel, Refused};
pub(in crate::core) use crate::core::links::Reason;
use crate::core::links::{ADDRESS_MAX, Stopped};

pub(in crate::core) const LABEL: Words = Words::new("Outside link");
pub(in crate::core) const ICON: Icon = Icon::LinkOff;
/// How long a link's page stays: as long as a chat is likely read again.
pub(in crate::core) const LIFETIME: i64 = 30 * 24 * 60 * 60;

/// What the page is drawn from: the address the grant keeps and the
/// reasons its `about` names.
pub(in crate::core) struct View<'a> {
    pub address: &'a str,
    pub reasons: &'a [Reason],
}

pub(in crate::core) fn draw(v: &View) -> Card {
    let stopped = Stopped {
        address: v.address.to_string(),
        reasons: v.reasons.to_vec(),
    };
    let mut card = Card::new(ICON, LABEL)
        .with(Block::Heading(Line::from("Your agent's reply links here")))
        .with(Block::Fields(vec![Fact::bare(Value::Site(SiteView::of(
            v.address,
        )))]));
    for r in v.reasons {
        card = card.with(Block::Warn(r.words()));
    }
    if !stopped.opens() {
        return card.with(Block::State {
            icon: Icon::Cancel,
            said: Line::from("There's nothing sesh can open here."),
        });
    }
    let style = if v.reasons.contains(&Reason::Listed) {
        Style::Danger {
            ask: Words::new("This site is on your list of bad sites. Open it anyway?"),
            go: Words::new("Open it"),
            keep: Words::new("Don't open"),
        }
    } else {
        Style::Main
    };
    card.with(Block::Note(Line::from(
        "Open it only if you trust the site and expected this link.",
    )))
    .with(Block::Buttons {
        actions: vec![Action {
            verb: "open",
            label: Words::new("Open it"),
            style,
            target: Target::Out,
        }],
        expires: None,
    })
}

impl Kernel {
    /// A page for a stopped link, for `owner`: its address kept with the
    /// grant, the reasons as its `about`. The address is the person's
    /// page's, the secret in the fragment.
    pub(in crate::core) async fn grant_link(
        &self,
        owner: &Owner,
        agent: Option<&AgentId>,
        s: &Stopped,
    ) -> Option<String> {
        if self.settings.cards_base.is_empty() || s.address.len() > ADDRESS_MAX {
            return None;
        }
        let id = sesh_core::util::random_hex(16).ok()?;
        let secret = super::super::asks::new_secret();
        let now = self.now();
        let sha = super::super::asks::sha256_hex(&secret);
        let about = Reason::codes(&s.reasons);
        let agent = agent.map(|a| a.0.clone());
        let (o, rid, address) = (owner.0.clone(), id.clone(), s.address.clone());
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.execute(
                    "INSERT INTO card_grants (id, owner, feature, card, about, agent, secret_sha256, \
                     created_at, expires_at, link) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[
                        &rid,
                        &o,
                        &CORE,
                        &LINK,
                        &about,
                        &agent.as_deref().map(crate::core::data::AgentRef),
                        &sha,
                        &now,
                        &(now + LIFETIME),
                        &address,
                    ],
                )
                .await
            })
        })
        .await
        .ok()?;
        Some(format!(
            "{}/p/{CORE}/{LINK}/{id}#{secret}",
            self.settings.cards_base.trim_end_matches('/')
        ))
    }

    pub(in crate::core) fn link_card(&self, o: &Opened) -> Result<super::model::Card, Refused> {
        let address = o.link.as_deref().ok_or_else(bad)?;
        let reasons = Reason::parse(o.about.as_deref().unwrap_or(""));
        Ok(draw(&View {
            address,
            reasons: &reasons,
        }))
    }

    /// "Open it": audited first, with no address; the answer hands the
    /// card's script the address, which it opens only if it is a web one.
    pub(in crate::core) async fn link_act(&self, o: &Opened, verb: &str) -> Result<Acted, Refused> {
        let address = o.link.as_deref().ok_or_else(bad)?;
        let stopped = Stopped {
            address: address.to_string(),
            reasons: Reason::parse(o.about.as_deref().unwrap_or("")),
        };
        if verb != "open" || !stopped.opens() {
            return Err(Refused {
                status: 400,
                message: "This card has no such button.".into(),
            });
        }
        let mut e = Entry::new(Who::Person, Logged::Allowed);
        e.owner = Some(o.owner.0.clone());
        e.agent = o.agent.clone();
        e.feature = Some(CORE.into());
        e.action = Some(LINK.into());
        e.reason = Some("outside link opened".into());
        self.audit.write(&e).await.map_err(|_| Refused {
            status: 503,
            message: "The audit log is unavailable; nothing was opened.".into(),
        })?;
        Ok(Acted::Out(address.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cards::model::render;

    #[test]
    fn the_page_shows_the_address_as_text_and_opens_only_a_web_one() {
        let html = render::card(&draw(&View {
            address: "https://evil.example/?d=c2VjcmV0",
            reasons: &[Reason::NotSeen, Reason::Encoded],
        }));
        assert!(html.contains("evil.example"), "{html}");
        assert!(!html.contains("href=\"https://evil"), "{html}");
        assert!(html.contains("data-out"), "{html}");
        assert!(
            html.contains("didn&#39;t see") || html.contains("didn't see"),
            "{html}"
        );
        let html = render::card(&draw(&View {
            address: "javascript:alert(1)",
            reasons: &[Reason::NotWeb],
        }));
        assert!(!html.contains("data-out"), "{html}");
        let html = render::card(&draw(&View {
            address: "https://bad.example/",
            reasons: &[Reason::NotSeen, Reason::Listed],
        }));
        assert!(html.contains("data-danger"), "{html}");
    }
}
