//! What the gateway writes into a chat reply with each kind of card
//! (specs/034 FR-019, FR-020): nothing. The card says what it is; the
//! model, told so
//! ([`SHOWN`]), adds at most a short reply. This is the one table, code
//! and not configuration, so a new kind of card can't quietly add text
//! to a reply.
//!
//! Open WebUI draws a message's cards above its text, so no line says a
//! card is "below" or "under" anything.

/// Each kind of card a chat turn can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// An approval card (`/card/`).
    Approval,
    /// The note on a reply in which memories changed (`/note/`).
    MemoryNote,
    /// The memory card, from `memory.show()` (`/memory-card/`).
    MemoryCard,
    /// "Your logins", from `browser.logins()` (`/logins-card/`).
    Logins,
    /// The schedules card, from `schedule.show()` or a task started in
    /// the turn (`/schedules-card/`).
    Schedules,
    /// The live browser window (`/live/`).
    Live,
    /// A card asking for a site login (`/credential-card/`).
    SiteLogin,
}

/// The line of each kind of card, after "sesh: ", or none: the card
/// says it all. Every kind has exactly one row
/// (`every_kind_of_card_has_one_row`), and none has a line
/// (`no_card_has_a_line`; specs/036: the one that had, Google's consent
/// link, went with Google).
pub const LINES: &[(Card, Option<&str>)] = &[
    (Card::Approval, None),
    (Card::MemoryNote, None),
    (Card::MemoryCard, None),
    (Card::Logins, None),
    (Card::Schedules, None),
    (Card::Live, None),
    (Card::SiteLogin, None),
];

/// What `memory.show()`, `schedule.show()` and `browser.logins()` tell
/// the agent beside `"shown": true` and the summary of what the card
/// shows (specs/035 FR-002, contracts/methods.md).
pub const SHOWN: &str = "The card on your reply shows your owner this; you have it below to answer and act on. Don't describe, list, link to or repeat it: a short reply is enough. Answer anything else they asked.";

/// The path that tells a card's kind.
const PATHS: &[(&str, Card)] = &[
    ("/card/", Card::Approval),
    ("/note/", Card::MemoryNote),
    ("/memory-card/", Card::MemoryCard),
    ("/logins-card/", Card::Logins),
    ("/schedules-card/", Card::Schedules),
    ("/live/", Card::Live),
    ("/credential-card/", Card::SiteLogin),
];

impl Card {
    /// The kind of the card at `address`, one of the gateway's own.
    pub fn of(address: &str) -> Option<Card> {
        let path = address.split(['?', '#']).next().unwrap_or("");
        PATHS
            .iter()
            .find(|(p, _)| path.contains(p))
            .map(|(_, c)| *c)
    }
}

/// The text the relay adds to a reply for a card of `kind`: the
/// gateway's italic line, set apart, or `None`. It takes nothing from
/// the card's address.
pub fn line(kind: Card) -> Option<String> {
    let words = LINES.iter().find(|(k, _)| *k == kind)?.1?;
    Some(format!("\n\n*sesh: {words}*\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Card; 7] = [
        Card::Approval,
        Card::MemoryNote,
        Card::MemoryCard,
        Card::Logins,
        Card::Schedules,
        Card::Live,
        Card::SiteLogin,
    ];

    #[test]
    fn every_kind_of_card_has_one_row() {
        // A new kind fails to build here until it is listed.
        for c in ALL {
            match c {
                Card::Approval
                | Card::MemoryNote
                | Card::MemoryCard
                | Card::Logins
                | Card::Schedules
                | Card::Live
                | Card::SiteLogin => {}
            }
            assert_eq!(
                LINES.iter().filter(|(k, _)| *k == c).count(),
                1,
                "{c:?} has one row"
            );
        }
        assert_eq!(LINES.len(), ALL.len());
    }

    #[test]
    fn no_card_has_a_line() {
        // specs/034 FR-019: the card says it all; the gateway writes no
        // text with it.
        for c in ALL {
            assert_eq!(line(c), None, "{c:?}");
            assert_eq!(LINES.iter().find(|(k, _)| *k == c).unwrap().1, None);
        }
    }

    #[test]
    fn a_cards_kind_comes_from_its_path() {
        let b = "http://sesh.test:7002";
        for (path, kind) in PATHS {
            assert_eq!(Card::of(&format!("{b}{path}g1?x=1#s")), Some(*kind));
        }
        assert_eq!(
            Card::of(&format!("{b}/schedules-card/g1?s=x#s")),
            Some(Card::Schedules)
        );
        assert_eq!(Card::of(&format!("{b}/task-login/g/t#s")), None);
        // The fragment and query say nothing of the kind.
        assert_eq!(Card::of(&format!("{b}/live/g1#/card/")), Some(Card::Live));
        assert_eq!(Card::of(&format!("{b}/other/g1?n=/card/#s")), None);
    }

    #[test]
    fn the_agent_is_told_the_card_speaks_for_itself() {
        // specs/034 FR-020, amended by specs/035 FR-002: the agent is
        // given what the card shows, to answer and act on, and told not
        // to describe, list, link to or repeat it.
        for must in [
            "card on your reply",
            "to answer and act on",
            "Don't describe, list, link to or repeat it",
            "a short reply is enough",
            "Answer anything else",
        ] {
            assert!(SHOWN.contains(must), "{must}");
        }
        for never in [
            "nothing of what is on it comes to you",
            "card below",
            "card is below",
            "under",
            "own words",
        ] {
            assert!(!SHOWN.contains(never), "{never}");
        }
    }
}
