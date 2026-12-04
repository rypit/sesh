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

#[derive(Default)]
pub struct CardGrants {
    /// An agenda card's number of days, by its page grant's id.
    agendas: Mutex<HashMap<String, (u8, Instant)>>,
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
}
