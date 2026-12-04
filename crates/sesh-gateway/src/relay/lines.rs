//! What the gateway writes into a chat reply with each kind of card
//! (specs/034 FR-019, FR-020): nothing, except Google's consent link,
//! which a card can't open (a tab opened from a card is sandboxed,
//! specs/033 FR-017). The card says what it is; the model, told so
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
    /// A card asking to connect Google (`/google-card/`).
    Google,
    /// The agenda card, from `calendar.show()` (`/agenda-card/`).
    Agenda,
    /// The draft card, from `mail.draft` (`/draft-card/`).
    Draft,
}

/// What stands in Google's line for the consent link: the gateway's own
/// address, made from the card's (specs/033 FR-017).
const LINK: &str = "{link}";

/// The line of each kind of card, after "sesh: ", or none: the card
/// says it all. Every kind has exactly one row
/// (`every_kind_of_card_has_one_row`), and only Google's has a line
/// (`only_googles_card_has_a_line`).
pub const LINES: &[(Card, Option<&str>)] = &[
    (Card::Approval, None),
    (Card::MemoryNote, None),
    (Card::MemoryCard, None),
    (Card::Logins, None),
    (Card::Schedules, None),
    (Card::Live, None),
    (Card::SiteLogin, None),
    (Card::Agenda, None),
    (Card::Draft, None),
    // An ordinary link: a tab opened from a card is sandboxed, and
    // Google's page doesn't work in one (specs/033 FR-017).
    (
        Card::Google,
        Some("[Connect Google]({link}) opens Google's own page in a new tab."),
    ),
];

/// What `memory.show()`, `schedule.show()` and `browser.logins()` tell
/// the agent beside `"shown": true` and the summary of what the card
/// shows (specs/035 FR-002, contracts/methods.md).
pub const SHOWN: &str = "The card on your reply shows your owner this; you have it below to answer and act on. Don't describe, list, link to or repeat it: a short reply is enough. Answer anything else they asked.";

/// What `mail.draft` tells the agent when its draft card is on the reply
/// (specs/035 contracts/methods.md).
pub const SHOWN_DRAFT: &str = "The card on your reply shows your owner the draft; they can send or discard it there. Don't repeat the draft: a short reply is enough.";

/// The path that tells a card's kind.
const PATHS: &[(&str, Card)] = &[
    ("/card/", Card::Approval),
    ("/note/", Card::MemoryNote),
    ("/memory-card/", Card::MemoryCard),
    ("/logins-card/", Card::Logins),
    ("/schedules-card/", Card::Schedules),
    ("/live/", Card::Live),
    ("/credential-card/", Card::SiteLogin),
    ("/google-card/", Card::Google),
    ("/agenda-card/", Card::Agenda),
    ("/draft-card/", Card::Draft),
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

/// The text the relay adds to a reply for a card of `kind` at `address`:
/// the gateway's italic line, set apart, or `None`. Only Google's line
/// takes anything from the address: the consent link the card is the
/// face of.
pub fn line(kind: Card, address: &str) -> Option<String> {
    let words = LINES.iter().find(|(k, _)| *k == kind)?.1?;
    let words = if words.contains(LINK) {
        if !address.contains("/google-card/") {
            return None;
        }
        words.replace(
            LINK,
            &address.replacen("/google-card/", crate::relay::CONSENT_PATH, 1),
        )
    } else {
        words.to_string()
    };
    Some(format!("\n\n*sesh: {words}*\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Card; 10] = [
        Card::Approval,
        Card::MemoryNote,
        Card::MemoryCard,
        Card::Logins,
        Card::Schedules,
        Card::Live,
        Card::SiteLogin,
        Card::Google,
        Card::Agenda,
        Card::Draft,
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
                | Card::SiteLogin
                | Card::Google
                | Card::Agenda
                | Card::Draft => {}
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
    fn only_googles_card_has_a_line() {
        // specs/034 FR-019: the card says it all; the gateway writes no
        // text with it, whatever the address holds.
        let b = "http://h:7002";
        for c in ALL {
            let (path, _) = PATHS.iter().find(|(_, k)| *k == c).unwrap();
            let address = format!("{b}{path}abc?by=<b>evil</b>#s3cret");
            let got = line(c, &address);
            if c != Card::Google {
                assert_eq!(got, None, "{c:?}");
                assert_eq!(LINES.iter().find(|(k, _)| *k == c).unwrap().1, None);
                continue;
            }
            // Google's: the gateway's words and the consent link alone.
            let words = LINES.iter().find(|(k, _)| *k == c).unwrap().1.unwrap();
            let lower = words.to_lowercase();
            for never in ["below", "under", "beneath", "http", "<", "`"] {
                assert!(!lower.contains(never), "{words}");
            }
            let got = got.unwrap();
            assert_eq!(got.matches("](").count(), 1, "one link: {got}");
            assert!(got.contains("](http://h:7002/google/start/"), "{got}");
        }
        // No line without the Google card's own address.
        assert_eq!(line(Card::Google, "http://h:7002/x/abc#s"), None);
    }

    #[test]
    fn googles_line_is_the_consent_link_its_card_is_the_face_of() {
        assert_eq!(
            line(Card::Google, "http://h:7002/google-card/abc#s").as_deref(),
            Some(
                "\n\n*sesh: [Connect Google](http://h:7002/google/start/abc#s) opens Google's own page in a new tab.*\n\n"
            )
        );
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
    fn the_agent_is_told_its_draft_is_on_a_card_the_person_acts_on() {
        // specs/035 contracts/methods.md: the person sends or discards it
        // there; the agent doesn't repeat it, and nothing says "below".
        for must in [
            "card on your reply",
            "send or discard it there",
            "Don't repeat the draft",
        ] {
            assert!(SHOWN_DRAFT.contains(must), "{must}");
        }
        for never in ["below", "under", "http", "approve"] {
            assert!(!SHOWN_DRAFT.contains(never), "{never}");
        }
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
