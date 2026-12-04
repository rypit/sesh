//! A card's icon (specs/035 FR-031 to FR-033, data-model.md `Icon`):
//! one of a closed set of Material Symbols, each drawn by the card style
//! from its codepoint in the font sesh ships (`assets/card-icons.woff2`,
//! made by `scripts/subset-icons.py`). The HTML names an icon only by a
//! fixed class; nothing from outside, an argument or an agent chooses
//! one: a card's kind does, and an approval's the connector that asks.

/// An icon a card can show. A new one is a variant here, its name in
/// `scripts/subset-icons.py`'s list, the font made again, and a rule in
/// `style.css`; the tests below fail until all four agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Mail,
    CalendarMonth,
    Language,
    EventRepeat,
    RssFeed,
    VerifiedUser,
    Psychology,
    Key,
    Password,
    LockOpen,
    AddLink,
    EditNote,
    Warning,
    // For later row states (data-model.md).
    Schedule,
    CheckCircle,
    Cancel,
    PauseCircle,
}

/// An icon's slot with nothing in it, the same size as an icon: the
/// approval card's shell, which can't know whose request it is before its
/// secret is proved (specs/035 FR-031), shows this rather than a wrong icon.
pub const BLANK: &str = "<span class=ico aria-hidden=true></span>";

impl Icon {
    pub const ALL: [Icon; 17] = [
        Icon::Mail,
        Icon::CalendarMonth,
        Icon::Language,
        Icon::EventRepeat,
        Icon::RssFeed,
        Icon::VerifiedUser,
        Icon::Psychology,
        Icon::Key,
        Icon::Password,
        Icon::LockOpen,
        Icon::AddLink,
        Icon::EditNote,
        Icon::Warning,
        Icon::Schedule,
        Icon::CheckCircle,
        Icon::Cancel,
        Icon::PauseCircle,
    ];

    /// Its Material Symbols name, which is also its class (`ico-NAME`).
    pub fn name(self) -> &'static str {
        self.entry().0
    }

    /// Its codepoint in the font (from the upstream codepoints file, as
    /// `card-icons.SOURCE` lists it).
    pub fn codepoint(self) -> u32 {
        self.entry().1
    }

    fn entry(self) -> (&'static str, u32) {
        match self {
            Icon::Mail => ("mail", 0xe159),
            Icon::CalendarMonth => ("calendar_month", 0xebcc),
            Icon::Language => ("language", 0xea07),
            Icon::EventRepeat => ("event_repeat", 0xeb7b),
            Icon::RssFeed => ("rss_feed", 0xe0e5),
            Icon::VerifiedUser => ("verified_user", 0xf013),
            Icon::Psychology => ("psychology", 0xea4a),
            Icon::Key => ("key", 0xe73c),
            Icon::Password => ("password", 0xf042),
            Icon::LockOpen => ("lock_open", 0xe898),
            Icon::AddLink => ("add_link", 0xe178),
            Icon::EditNote => ("edit_note", 0xe745),
            Icon::Warning => ("warning", 0xf083),
            Icon::Schedule => ("schedule", 0xefd6),
            Icon::CheckCircle => ("check_circle", 0xf0be),
            Icon::Cancel => ("cancel", 0xe888),
            Icon::PauseCircle => ("pause_circle", 0xe1a2),
        }
    }

    /// An approval card's icon, by the connector that asks (FR-031):
    /// the connector's own name as the gateway stored it, matched against
    /// fixed names; anything else is the approval's own.
    pub fn of_connector(connector: &str) -> Icon {
        match connector {
            "mail" => Icon::Mail,
            "calendar" => Icon::CalendarMonth,
            "browser" => Icon::Language,
            "schedule" => Icon::EventRepeat,
            "feeds" => Icon::RssFeed,
            _ => Icon::VerifiedUser,
        }
    }

    /// The icon as the card draws it: a fixed class, hidden from screen
    /// readers, no text.
    pub fn html(self) -> String {
        format!(
            "<span class=\"ico ico-{}\" aria-hidden=true></span>",
            self.name()
        )
    }
}

/// The font the icons are drawn from, compiled in and served at
/// `/card-icons.woff2` (contracts/card-page.md).
pub const FONT: &[u8] = include_bytes!("../../../assets/card-icons.woff2");

#[cfg(test)]
mod tests {
    use super::super::STYLE;
    use super::super::model::CardKind;
    use super::*;
    use sha2::{Digest, Sha256};

    const SOURCE: &str = include_str!("../../../assets/card-icons.SOURCE");

    /// `card-icons.SOURCE`'s list of the codepoints the font keeps.
    fn kept() -> Vec<(String, u32)> {
        SOURCE
            .split_once("Codepoints:\n")
            .expect("a Codepoints: list")
            .1
            .lines()
            .map(|l| {
                let (name, code) = l.split_once(' ').expect("name code");
                (name.to_string(), u32::from_str_radix(code, 16).unwrap())
            })
            .collect()
    }

    #[test]
    fn every_icon_is_in_the_font_the_source_describes() {
        // SOURCE describes the committed font, byte for byte.
        let sum: String = Sha256::digest(FONT)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(
            SOURCE.contains(&format!("Output SHA-256: {sum}\n")),
            "card-icons.SOURCE doesn't describe card-icons.woff2 ({sum}): run scripts/subset-icons.py"
        );
        assert!(FONT.starts_with(b"wOF2"), "not a WOFF2 font");
        let kept = kept();
        for i in Icon::ALL {
            assert!(
                kept.contains(&(i.name().to_string(), i.codepoint())),
                "{i:?} ({} {:04x}) isn't in the font: add it to scripts/subset-icons.py and run it",
                i.name(),
                i.codepoint()
            );
        }
        // And nothing more: the font holds only the icons in use (FR-032).
        assert_eq!(kept.len(), Icon::ALL.len(), "{kept:?}");
        for f in [
            "Commit: ",
            "SHA-256: ",
            "Axes: FILL 0, wght 400, GRAD 0, opsz 20",
        ] {
            assert!(SOURCE.contains(f), "{f}");
        }
    }

    #[test]
    fn names_and_codepoints_are_unique() {
        for (n, a) in Icon::ALL.iter().enumerate() {
            for b in &Icon::ALL[n + 1..] {
                assert!(a.name() != b.name() && a.codepoint() != b.codepoint());
            }
            // A class needs no escaping.
            assert!(
                a.name()
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c == b'_')
            );
        }
    }

    #[test]
    fn the_style_draws_every_icon_from_the_shipped_font() {
        assert!(
            STYLE.contains("@font-face{font-family:sesh-icons;src:url(/card-icons.woff2)"),
            "{STYLE}"
        );
        assert!(STYLE.contains(".ico{font-family:sesh-icons"));
        for i in Icon::ALL {
            let rule = format!(
                ".ico-{}::before{{content:\"\\{:x}\"}}",
                i.name(),
                i.codepoint()
            );
            assert!(STYLE.contains(&rule), "no {rule}");
        }
        // No icon or font from anywhere else (FR-032).
        assert_eq!(STYLE.matches("url(").count(), 1, "{STYLE}");
        assert_eq!(STYLE.matches("@font-face").count(), 1);
    }

    #[test]
    fn an_icon_is_a_fixed_class_and_nothing_a_person_reads() {
        assert_eq!(
            Icon::Mail.html(),
            "<span class=\"ico ico-mail\" aria-hidden=true></span>"
        );
    }

    #[test]
    fn each_kind_of_card_has_its_icon() {
        let want = [
            (CardKind::Approval, Icon::VerifiedUser),
            (CardKind::Note, Icon::Psychology),
            (CardKind::Memory, Icon::Psychology),
            (CardKind::Schedules, Icon::EventRepeat),
            (CardKind::Logins, Icon::Key),
            (CardKind::SiteLogin, Icon::Password),
            (CardKind::TaskLogin, Icon::LockOpen),
            (CardKind::Google, Icon::AddLink),
            (CardKind::Live, Icon::Language),
            (CardKind::Agenda, Icon::CalendarMonth),
            (CardKind::Draft, Icon::EditNote),
        ];
        assert_eq!(want.len(), CardKind::ALL.len());
        for (k, i) in want {
            assert_eq!(k.icon(), i, "{k:?}");
        }
    }

    #[test]
    fn an_approval_shows_the_icon_of_the_connector_that_asks() {
        for (c, i) in [
            ("mail", Icon::Mail),
            ("calendar", Icon::CalendarMonth),
            ("browser", Icon::Language),
            ("schedule", Icon::EventRepeat),
            ("feeds", Icon::RssFeed),
            ("docs", Icon::VerifiedUser),
            ("testgate", Icon::VerifiedUser),
            // Only the exact name: nothing else picks an icon.
            ("Mail", Icon::VerifiedUser),
            ("mail ", Icon::VerifiedUser),
            ("<b>mail", Icon::VerifiedUser),
            ("", Icon::VerifiedUser),
        ] {
            assert_eq!(Icon::of_connector(c), i, "{c:?}");
        }
    }
}
