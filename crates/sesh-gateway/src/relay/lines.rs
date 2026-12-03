//! The gateway's own line with each kind of card a chat reply carries
//! (specs/034 FR-019, FR-020): fixed words, code and not configuration,
//! never a value an agent wrote. The relay writes a card's line into the
//! reply when it adds the card ([`super::Frames`]); the agent is told the
//! person has been told ([`SHOWN`]), so the text with a card is the
//! gateway's, whatever the model writes about the rest.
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
    /// The schedules card, from `schedule.show()` (`/schedules-card/`).
    Schedules,
    /// The schedules card on a reply in which one task started.
    Started,
    /// The schedules card on a reply in which several tasks started.
    StartedSeveral,
    /// The live browser window (`/live/`).
    Live,
    /// A card asking for a site login (`/credential-card/`).
    SiteLogin,
    /// A card asking to connect Google (`/google-card/`).
    Google,
}

/// What stands in Google's line for the consent link: the gateway's own
/// address, made from the card's (specs/033 FR-017).
const LINK: &str = "{link}";

/// The line of each kind of card, after "sesh: ", or none where the card
/// already says it all. Every kind has exactly one row
/// (`every_kind_of_card_has_one_row`).
pub const LINES: &[(Card, Option<&str>)] = &[
    (
        Card::Approval,
        Some("nothing is done until you answer on the card."),
    ),
    // The card says who saved how many.
    (Card::MemoryNote, None),
    (
        Card::MemoryCard,
        Some(
            "your memories are on the card. What you change or forget there counts from your next message.",
        ),
    ),
    (
        Card::Logins,
        Some(
            "the sites sesh keeps a login for are on the card; no password is ever shown, to you or to your agent.",
        ),
    ),
    (
        Card::Schedules,
        Some("your schedules and tasks are on the card; pause, extend or cancel them there."),
    ),
    (
        Card::Started,
        Some(
            "started in the background. Its result will be posted in the chat; follow or cancel it on the card.",
        ),
    ),
    (
        Card::StartedSeveral,
        Some(
            "started in the background. Each result will be posted in the chat; follow or cancel them on the card.",
        ),
    ),
    // The card says to open it to watch or take over.
    (Card::Live, None),
    (
        Card::SiteLogin,
        Some(
            "once it is saved, your agent carries on; if its reply has ended by then, ask it again.",
        ),
    ),
    // An ordinary link: a tab opened from a card is sandboxed, and
    // Google's page doesn't work in one (specs/033 FR-017).
    (
        Card::Google,
        Some("[Connect Google]({link}) opens Google's own page in a new tab."),
    ),
];

/// What `memory.show()`, `schedule.show()` and `browser.logins()` tell
/// the agent beside `"shown": true`: nothing of what the card holds.
pub const SHOWN: &str = "The gateway has put the card on your reply and told your owner what it is in its own words. Don't describe, list, link to or repeat what is on it; answer anything else they asked.";

/// The path that tells a card's kind, for the cards a turn notes
/// (`Turns::show_card`, `Turns::note_card`).
const PATHS: &[(&str, Card)] = &[
    ("/card/", Card::Approval),
    ("/note/", Card::MemoryNote),
    ("/memory-card/", Card::MemoryCard),
    ("/logins-card/", Card::Logins),
    ("/schedules-card/", Card::Schedules),
    ("/live/", Card::Live),
    ("/credential-card/", Card::SiteLogin),
    ("/google-card/", Card::Google),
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

    /// The schedules card's kind on a reply in which `n` tasks started.
    pub fn started(n: usize) -> Card {
        if n > 1 {
            Card::StartedSeveral
        } else {
            Card::Started
        }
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
        Card::Started,
        Card::StartedSeveral,
        Card::Live,
        Card::SiteLogin,
        Card::Google,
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
                | Card::Started
                | Card::StartedSeveral
                | Card::Live
                | Card::SiteLogin
                | Card::Google => {}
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
    fn no_line_holds_an_agents_words_says_below_or_links_but_googles() {
        let address = "http://h:7002/x/abc?by=<b>evil</b>#s3cret";
        for c in ALL {
            let Some(words) = LINES.iter().find(|(k, _)| *k == c).unwrap().1 else {
                assert_eq!(line(c, address), None);
                continue;
            };
            let lower = words.to_lowercase();
            for never in ["below", "under", "beneath", "http", "<", "`"] {
                assert!(!lower.contains(never), "{c:?}: {words}");
            }
            if c == Card::Google {
                // No line without the Google card's own address.
                assert_eq!(line(c, address), None);
                continue;
            }
            assert!(!words.contains("]("), "{c:?}: {words}");
            assert!(
                words.contains("on the card") || c == Card::SiteLogin,
                "{c:?}"
            );
            let l = line(c, address).unwrap();
            assert_eq!(l, format!("\n\n*sesh: {words}*\n\n"));
            assert!(!l.contains("evil") && !l.contains("s3cret"), "{l}");
        }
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
        assert_eq!(Card::started(1), Card::Started);
        assert_eq!(Card::started(3), Card::StartedSeveral);
    }

    #[test]
    fn the_agent_is_told_the_person_was_told_and_nothing_of_the_card() {
        for must in ["Don't describe", "link to", "repeat"] {
            assert!(SHOWN.contains(must), "{must}");
        }
        assert!(!SHOWN.contains("below") && !SHOWN.contains("under"));
    }
}
