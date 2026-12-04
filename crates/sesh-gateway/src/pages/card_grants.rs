//! What the agenda and draft cards keep beside their grants (specs/035
//! data-model.md `CardKind`). Like approval cards' grants (specs/015
//! R6) it lives in memory: a gateway restart only means the card says
//! it expired, or shows the default number of days. Only a secret's
//! hash is kept.

use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long an agenda card's days and a draft card's grant are kept:
/// the grant's own hour.
pub const HELD: Duration = Duration::from_secs(3600);

/// How a draft card ended: its Send or Discard works once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftEnd {
    Sent,
    Discarded,
    /// Sending was tried and failed; it isn't tried again from the card.
    Failed,
}

/// A draft card's grant (data-model.md `CardKind` Draft): bound to the
/// draft's owner, the agent that made it and the draft's id, which come
/// only from here, never from a request.
#[derive(Clone, Debug)]
pub struct DraftGrant {
    pub owner: String,
    pub agent: String,
    pub draft: String,
    /// When it was issued, in Unix seconds: its buttons' expiry.
    pub issued_at: u64,
    pub end: Option<DraftEnd>,
    secret_sha256: String,
    issued: Instant,
    /// A Send or Discard is under way.
    busy: bool,
}

/// Why a draft card's action can't start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// Another Send or Discard is under way.
    Busy,
    Ended(DraftEnd),
    Gone,
}

#[derive(Default)]
pub struct CardGrants {
    /// An agenda card's number of days, by its page grant's id.
    agendas: Mutex<HashMap<String, (u8, Instant)>>,
    drafts: Mutex<HashMap<String, DraftGrant>>,
}

impl CardGrants {
    /// Keeps how many days the agenda card with grant `id` shows.
    pub fn hold_days(&self, id: &str, days: u8) {
        let mut m = self.agendas.locked();
        m.retain(|_, (_, at)| at.elapsed() < HELD);
        m.insert(id.to_string(), (days, Instant::now()));
    }

    /// How many days the agenda card with grant `id` shows, if known.
    pub fn days(&self, id: &str) -> Option<u8> {
        self.agendas
            .locked()
            .get(id)
            .filter(|(_, at)| at.elapsed() < HELD)
            .map(|(d, _)| *d)
    }

    /// A draft card for `owner`'s draft `draft`, made by `agent`: its
    /// grant's id and secret.
    pub fn issue_draft(&self, owner: &str, agent: &str, draft: &str) -> (String, String) {
        let mut m = self.drafts.locked();
        m.retain(|_, g| g.issued.elapsed() < HELD);
        let (id, secret) = (crate::approvals::new_id(), crate::approvals::new_secret());
        m.insert(
            id.clone(),
            DraftGrant {
                owner: owner.into(),
                agent: agent.into(),
                draft: draft.into(),
                issued_at: crate::approvals::now(),
                end: None,
                secret_sha256: crate::approvals::sha256_hex(&secret),
                issued: Instant::now(),
                busy: false,
            },
        );
        (id, secret)
    }

    /// The draft grant `id`, if `secret` is its secret and it lasts.
    pub fn draft(&self, id: &str, secret: &str) -> Option<DraftGrant> {
        self.draft_within(id, secret, HELD)
    }

    fn draft_within(&self, id: &str, secret: &str, held: Duration) -> Option<DraftGrant> {
        let m = self.drafts.locked();
        let g = m.get(id)?;
        (g.issued.elapsed() < held
            && crate::approvals::ct_eq(&crate::approvals::sha256_hex(secret), &g.secret_sha256))
        .then(|| g.clone())
    }

    /// Starts a Send or Discard on grant `id`: at most one, and only
    /// while the card hasn't ended.
    pub fn claim_draft(&self, id: &str) -> Result<(), Taken> {
        let mut m = self.drafts.locked();
        let g = m.get_mut(id).ok_or(Taken::Gone)?;
        if let Some(e) = g.end {
            return Err(Taken::Ended(e));
        }
        if g.busy {
            return Err(Taken::Busy);
        }
        g.busy = true;
        Ok(())
    }

    /// The action claimed on grant `id` did nothing: it may be tried
    /// again.
    pub fn release_draft(&self, id: &str) {
        if let Some(g) = self.drafts.locked().get_mut(id) {
            g.busy = false;
        }
    }

    /// The action claimed on grant `id` ended the card.
    pub fn end_draft(&self, id: &str, end: DraftEnd) {
        if let Some(g) = self.drafts.locked().get_mut(id) {
            g.busy = false;
            g.end = Some(end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agendas_days_are_kept_by_its_grant() {
        let g = CardGrants::default();
        assert_eq!(g.days("g1"), None);
        g.hold_days("g1", 3);
        g.hold_days("g2", 14);
        assert_eq!((g.days("g1"), g.days("g2")), (Some(3), Some(14)));
    }

    #[test]
    fn a_draft_grant_needs_its_secret_lasts_an_hour_and_acts_once() {
        let g = CardGrants::default();
        let (id, secret) = g.issue_draft("ana", "anabot", "d-1");
        let d = g.draft(&id, &secret).unwrap();
        assert_eq!(
            (d.owner.as_str(), d.agent.as_str(), d.draft.as_str()),
            ("ana", "anabot", "d-1")
        );
        assert!(g.draft(&id, "wrong").is_none());
        assert!(g.draft("other", &secret).is_none());
        assert!(
            g.draft_within(&id, &secret, Duration::ZERO).is_none(),
            "expired"
        );
        // One action at a time; a released one may be tried again.
        g.claim_draft(&id).unwrap();
        assert_eq!(g.claim_draft(&id), Err(Taken::Busy));
        g.release_draft(&id);
        g.claim_draft(&id).unwrap();
        g.end_draft(&id, DraftEnd::Sent);
        assert_eq!(g.claim_draft(&id), Err(Taken::Ended(DraftEnd::Sent)));
        assert_eq!(g.draft(&id, &secret).unwrap().end, Some(DraftEnd::Sent));
        assert_eq!(g.claim_draft("nope"), Err(Taken::Gone));
    }
}
