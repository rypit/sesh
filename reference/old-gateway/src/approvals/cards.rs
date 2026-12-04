//! Approval cards (specs/015 research.md R6): a request asked during a
//! chat reply is shown in that reply as a card, through a grant bound to
//! the Open WebUI user chatting (the agent's owner), the agent and the
//! request. Like the live view's grants they live in memory: a gateway
//! restart only means the card says it expired, and the request still
//! waits on the person's phone. The secret is in the URL fragment; only
//! its hash is kept.

use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Card {
    pub id: String,
    pub request: String,
    pub agent: String,
    pub webui_user: String,
    secret_sha256: String,
    issued: Instant,
    /// A card posted with a scheduled run's result lasts as long as its
    /// request (specs/022 R5); a chat reply's card, as long as the caller
    /// says.
    own_ttl: Option<Duration>,
}

#[derive(Default)]
pub struct Cards {
    map: Mutex<HashMap<String, Card>>,
}

impl Cards {
    /// A card for `webui_user` to decide `request`; returns (id, secret).
    pub fn issue(
        &self,
        request: &str,
        agent: &str,
        webui_user: &str,
        ttl: Duration,
    ) -> (String, String) {
        self.issue_with(request, agent, webui_user, ttl, None)
    }

    /// A card that lasts `lasts`, whatever limit it is later checked with.
    pub fn issue_lasting(
        &self,
        request: &str,
        agent: &str,
        webui_user: &str,
        lasts: Duration,
    ) -> (String, String) {
        self.issue_with(request, agent, webui_user, lasts, Some(lasts))
    }

    fn issue_with(
        &self,
        request: &str,
        agent: &str,
        webui_user: &str,
        ttl: Duration,
        own_ttl: Option<Duration>,
    ) -> (String, String) {
        let mut m = self.map.locked();
        m.retain(|_, c| c.issued.elapsed() < c.own_ttl.unwrap_or(ttl));
        let id = super::new_id();
        let secret = super::new_secret();
        m.insert(
            id.clone(),
            Card {
                id: id.clone(),
                request: request.into(),
                agent: agent.into(),
                webui_user: webui_user.into(),
                secret_sha256: super::sha256_hex(&secret),
                issued: Instant::now(),
                own_ttl,
            },
        );
        (id, secret)
    }

    /// The card, if `secret` matches and it hasn't expired.
    pub fn check(&self, id: &str, secret: &str, ttl: Duration) -> Option<Card> {
        let mut m = self.map.locked();
        let c = m.get(id)?;
        if c.issued.elapsed() >= c.own_ttl.unwrap_or(ttl) {
            m.remove(id);
            return None;
        }
        super::ct_eq(&super::sha256_hex(secret), &c.secret_sha256).then(|| c.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_needs_its_secret_and_expires() {
        let cards = Cards::default();
        let ttl = Duration::from_secs(60);
        let (id, secret) = cards.issue("req1", "anabot", "id-ana", ttl);
        let c = cards.check(&id, &secret, ttl).unwrap();
        assert_eq!(
            (c.request.as_str(), c.agent.as_str(), c.webui_user.as_str()),
            ("req1", "anabot", "id-ana")
        );
        assert!(cards.check(&id, "wrong", ttl).is_none());
        assert!(cards.check("other", &secret, ttl).is_none());
        assert!(
            cards.check(&id, &secret, Duration::ZERO).is_none(),
            "expired"
        );
        assert!(cards.check(&id, &secret, ttl).is_none(), "and gone");
    }

    #[test]
    fn a_lasting_card_keeps_its_own_lifetime() {
        // specs/022 R5: posted with a run's result, read much later.
        let cards = Cards::default();
        let (id, secret) =
            cards.issue_lasting("req1", "anabot", "id-ana", Duration::from_secs(900));
        // A short limit at the check doesn't end it early.
        assert!(cards.check(&id, &secret, Duration::ZERO).is_some());
        assert!(cards.check(&id, "wrong", Duration::ZERO).is_none());
        // Issuing another card doesn't sweep it away either.
        cards.issue("req2", "anabot", "id-ana", Duration::ZERO);
        assert!(cards.check(&id, &secret, Duration::ZERO).is_some());
        let (gone, s2) = cards.issue_lasting("req3", "anabot", "id-ana", Duration::ZERO);
        assert!(
            cards.check(&gone, &s2, Duration::from_secs(900)).is_none(),
            "its own limit"
        );
    }
}
