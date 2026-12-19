//! A card's icon (specs/035 FR-031 to FR-033, data-model.md `Icon`):
//! one of a closed set of Material Symbols, each drawn by the card style
//! from its codepoint in the font sesh ships (`assets/card-icons.woff2`,
//! made by `scripts/subset-icons.py`). The HTML names an icon only by a
//! fixed class; nothing from outside, an argument or an agent chooses
//! one: a card's kind does, and an approval's the feature that asks.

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
    // Kept in the font for later (data-model.md): row states, and
    // `Mail`, `CalendarMonth`, `AddLink` and `EditNote`, whose cards
    // went with Google (specs/036).
    Schedule,
    CheckCircle,
    Cancel,
    PauseCircle,
    // What a card shows a thing as (a file by its type, a time, a
    // disclosure).
    Draft,
    Description,
    PictureAsPdf,
    Image,
    Table,
    FolderZip,
    Event,
    ExpandMore,
    // Who has the live view's browser, by its status line's state: the
    // agent, a person, or nobody any more.
    SmartToy,
    TouchApp,
    LinkOff,
    // The weather (specs/097): the card's own, then a forecast's, whose
    // rules are in the forecast's stylesheet (`in_forecast`).
    PartlyCloudyDay,
    ClearDay,
    ClearNight,
    PartlyCloudyNight,
    Cloud,
    Foggy,
    Rainy,
    WeatherSnowy,
    Thunderstorm,
    // Directions (specs/098): the card's own, then a route's, whose rules
    // are in the route's stylesheet (`in_route`).
    Directions,
    DirectionsCar,
    DirectionsWalk,
    Straight,
    TurnLeft,
    TurnRight,
    TurnSlightLeft,
    TurnSlightRight,
    TurnSharpLeft,
    TurnSharpRight,
    UTurnLeft,
    RoundaboutRight,
    Merge,
    ForkLeft,
    ForkRight,
    Flag,
}

/// An icon's slot with nothing in it, the same size as an icon: the
/// approval card's shell, which can't know whose request it is before its
/// secret is proved (specs/035 FR-031), shows this rather than a wrong icon.
pub const BLANK: &str = "<span class=ico aria-hidden=true></span>";

impl Icon {
    pub const ALL: [Icon; 53] = [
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
        Icon::Draft,
        Icon::Description,
        Icon::PictureAsPdf,
        Icon::Image,
        Icon::Table,
        Icon::FolderZip,
        Icon::Event,
        Icon::ExpandMore,
        Icon::SmartToy,
        Icon::TouchApp,
        Icon::LinkOff,
        Icon::PartlyCloudyDay,
        Icon::ClearDay,
        Icon::ClearNight,
        Icon::PartlyCloudyNight,
        Icon::Cloud,
        Icon::Foggy,
        Icon::Rainy,
        Icon::WeatherSnowy,
        Icon::Thunderstorm,
        Icon::Directions,
        Icon::DirectionsCar,
        Icon::DirectionsWalk,
        Icon::Straight,
        Icon::TurnLeft,
        Icon::TurnRight,
        Icon::TurnSlightLeft,
        Icon::TurnSlightRight,
        Icon::TurnSharpLeft,
        Icon::TurnSharpRight,
        Icon::UTurnLeft,
        Icon::RoundaboutRight,
        Icon::Merge,
        Icon::ForkLeft,
        Icon::ForkRight,
        Icon::Flag,
    ];

    /// Drawn only in a forecast (`Block::Forecast`): its rule is in the
    /// forecast's own stylesheet, which only a card that draws one
    /// carries.
    pub fn in_forecast(self) -> bool {
        matches!(
            self,
            Icon::ClearDay
                | Icon::ClearNight
                | Icon::PartlyCloudyNight
                | Icon::Cloud
                | Icon::Foggy
                | Icon::Rainy
                | Icon::WeatherSnowy
                | Icon::Thunderstorm
        )
    }

    /// Drawn only in a route (`Block::Route`): its rule is in the route's
    /// own stylesheet, which only a card that draws a map carries.
    pub fn in_route(self) -> bool {
        matches!(
            self,
            Icon::DirectionsCar
                | Icon::DirectionsWalk
                | Icon::Straight
                | Icon::TurnLeft
                | Icon::TurnRight
                | Icon::TurnSlightLeft
                | Icon::TurnSlightRight
                | Icon::TurnSharpLeft
                | Icon::TurnSharpRight
                | Icon::UTurnLeft
                | Icon::RoundaboutRight
                | Icon::Merge
                | Icon::ForkLeft
                | Icon::ForkRight
                | Icon::Flag
        )
    }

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
            Icon::Draft => ("draft", 0xe66d),
            Icon::Description => ("description", 0xe873),
            Icon::PictureAsPdf => ("picture_as_pdf", 0xe415),
            Icon::Image => ("image", 0xe3f4),
            Icon::Table => ("table", 0xf191),
            Icon::FolderZip => ("folder_zip", 0xeb2c),
            Icon::Event => ("event", 0xe878),
            Icon::ExpandMore => ("expand_more", 0xe5cf),
            Icon::SmartToy => ("smart_toy", 0xf06c),
            Icon::TouchApp => ("touch_app", 0xe913),
            Icon::LinkOff => ("link_off", 0xe16f),
            Icon::PartlyCloudyDay => ("partly_cloudy_day", 0xf172),
            Icon::ClearDay => ("clear_day", 0xf157),
            Icon::ClearNight => ("clear_night", 0xf159),
            Icon::PartlyCloudyNight => ("partly_cloudy_night", 0xf174),
            Icon::Cloud => ("cloud", 0xf15c),
            Icon::Foggy => ("foggy", 0xe818),
            Icon::Rainy => ("rainy", 0xf176),
            Icon::WeatherSnowy => ("weather_snowy", 0xe2cd),
            Icon::Thunderstorm => ("thunderstorm", 0xebdb),
            Icon::Directions => ("directions", 0xe52e),
            Icon::DirectionsCar => ("directions_car", 0xeff7),
            Icon::DirectionsWalk => ("directions_walk", 0xe536),
            Icon::Straight => ("straight", 0xeb95),
            Icon::TurnLeft => ("turn_left", 0xeba6),
            Icon::TurnRight => ("turn_right", 0xebab),
            Icon::TurnSlightLeft => ("turn_slight_left", 0xeba4),
            Icon::TurnSlightRight => ("turn_slight_right", 0xeb9a),
            Icon::TurnSharpLeft => ("turn_sharp_left", 0xeba7),
            Icon::TurnSharpRight => ("turn_sharp_right", 0xebaa),
            Icon::UTurnLeft => ("u_turn_left", 0xeba1),
            Icon::RoundaboutRight => ("roundabout_right", 0xeba3),
            Icon::Merge => ("merge", 0xeb98),
            Icon::ForkLeft => ("fork_left", 0xeba0),
            Icon::ForkRight => ("fork_right", 0xebac),
            Icon::Flag => ("flag", 0xf0c6),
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
pub const FONT: &[u8] = include_bytes!("../../../../assets/card-icons.woff2");

#[cfg(test)]
mod tests {
    use super::super::{FORECAST_STYLE, ROUTE_STYLE, STYLE};
    use super::*;
    use sha2::{Digest, Sha256};

    const SOURCE: &str = include_str!("../../../../assets/card-icons.SOURCE");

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
            // A forecast's icons are in its sheet, and only there
            // (specs/097 D4); every other icon is in the shared one.
            // A route's are in its own (specs/098 D10).
            let sheets = [STYLE, FORECAST_STYLE, ROUTE_STYLE];
            let owns = if i.in_forecast() {
                FORECAST_STYLE
            } else if i.in_route() {
                ROUTE_STYLE
            } else {
                STYLE
            };
            assert!(owns.contains(&rule), "no {rule}");
            for other in sheets.iter().filter(|s| **s != owns) {
                assert!(!other.contains(&rule), "{rule} twice");
            }
        }
        // No icon or font from anywhere else (FR-032).
        assert_eq!(STYLE.matches("url(").count(), 1, "{STYLE}");
        assert!(!FORECAST_STYLE.contains("url(") && !FORECAST_STYLE.contains("@font-face"));
        assert!(!ROUTE_STYLE.contains("url(") && !ROUTE_STYLE.contains("@font-face"));
        assert_eq!(STYLE.matches("@font-face").count(), 1);
    }

    #[test]
    fn an_icon_is_a_fixed_class_and_nothing_a_person_reads() {
        assert_eq!(
            Icon::Mail.html(),
            "<span class=\"ico ico-mail\" aria-hidden=true></span>"
        );
    }
}
