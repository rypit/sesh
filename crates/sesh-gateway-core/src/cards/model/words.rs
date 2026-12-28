//! What a card says (specs/035, ADR 0041): the gateway's own `Words`,
//! text from outside (`Outside`), a `Line` of both, and the one escape
//! every piece of text on a card or an approval goes through.
//!
//! - `Words` are the gateway's: a `&'static str`, or a fixed template
//!   filled with numbers, times, validated host names or other `Words`.
//!   There is no way to make one from a `String`.
//! - `Outside` is anything an agent wrote or that came from outside (a
//!   memory, a schedule's name, a page's title, a file's name). It is bounded
//!   when it is made and drawn only by `escape`: HTML's special
//!   characters become entities, control, direction and invisible
//!   characters become a visible marker (`⟦U+202E⟧`), and it sits in its
//!   own `<bdi dir=auto>` so its direction can't flip what is around it.
//!
//! The escape was the approval page's (`approvals::render`, specs/012
//! research.md R4); it is now the only one (research.md R3).

use sesh_core::FieldKind;

/// Characters shown as a marker wherever they appear: C0 and C1 controls
/// and DEL, bidirectional controls, and invisible or format characters.
pub(crate) fn hidden(c: char) -> bool {
    let u = c as u32;
    u < 0x20
        || (0x7f..=0x9f).contains(&u)
        || matches!(
            u,
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F
                | 0x1160
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0x3164
                | 0xFEFF
                | 0xFFA0
                | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE007F
                // Format characters that draw nothing (Cf), and the line
                // and paragraph separators (Zl, Zp) (threat model F20).
                | 0x0600..=0x0605
                | 0x06DD
                | 0x070F
                | 0x0890..=0x0891
                | 0x08E2
                | 0x110BD
                | 0x110CD
                | 0x13430..=0x1343F
                | 0x1BCA0..=0x1BCA3
                | 0x1D173..=0x1D17A
                | 0x2028..=0x2029
                // Spaces of other widths, which look like a space.
                | 0x2000..=0x200A
                | 0x202F
                | 0x205F
                | 0xFFFC
                // Variation selectors, which can carry data unseen; the
                // emoji one (U+FE0F) is shown only when it repeats.
                | 0xFE00..=0xFE0E
                | 0xE0100..=0xE01EF
                // Private use: no agreed glyph.
                | 0xE000..=0xF8FF
                | 0xF0000..=0xFFFFD
                | 0x100000..=0x10FFFD
        )
}

/// The emoji variation selector: drawn as it is after anything but
/// itself; a run of them can carry data, so the second on is a marker.
const EMOJI_STYLE: char = '\u{FE0F}';

fn marker(c: char) -> String {
    format!("<span class=mk>⟦U+{:04X}⟧</span>", c as u32)
}

fn entity(c: char) -> Option<&'static str> {
    Some(match c {
        '&' => "&amp;",
        '<' => "&lt;",
        '>' => "&gt;",
        '"' => "&quot;",
        '\'' => "&#39;",
        _ => return None,
    })
}

/// The one escape: `s`, as text for a field of `kind`. Line breaks and
/// tabs stay only in free text (`FieldKind::Text`); in addresses every
/// non-ASCII character is flagged with its code point, to expose
/// look-alikes such as a Cyrillic "а".
pub fn escape(s: &str, kind: FieldKind) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    let address = kind == FieldKind::Address;
    let mut before = None;
    for c in s.chars() {
        let repeated = c == EMOJI_STYLE && before == Some(EMOJI_STYLE);
        before = Some(c);
        if let Some(e) = entity(c) {
            out.push_str(e);
        } else if (c == '\n' || c == '\t') && kind == FieldKind::Text {
            out.push(c);
        } else if hidden(c) || repeated {
            out.push_str(&marker(c));
        } else if address && !c.is_ascii() {
            out.push_str(&format!(
                "<mark class=na>{c}<sup>U+{:04X}</sup></mark>",
                c as u32
            ));
        } else {
            out.push(c);
        }
    }
    out
}

/// A value a form field holds for the person to edit (a memory being
/// changed): the same entities, and a hidden character as a character
/// reference, so the value is kept exactly and nothing is raw in the
/// page. Never used for text a person reads.
pub fn escape_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut before = None;
    for c in s.chars() {
        let repeated = c == EMOJI_STYLE && before == Some(EMOJI_STYLE);
        before = Some(c);
        if let Some(e) = entity(c) {
            out.push_str(e);
        } else if (hidden(c) || repeated) && c != '\n' && c != '\t' {
            out.push_str(&format!("&#x{:X};", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// How a `Time` is shown (see [`human`]): always in words a person
/// reads, in their own time zone and date style when the card's
/// [`Clock`] knows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeStyle {
    /// A day: "today", "tomorrow", "31 December 2026".
    Date,
    /// A day and a time of day: "today at 10:00", "Friday at 07:30".
    DateTime,
    /// How far away: "in 15 minutes", "2 hours ago" (an expiry).
    Relative,
    /// A day's heading on the agenda: "Today", "Friday 16 January".
    Day,
    /// A time of day alone: "07:30".
    Clock,
}

impl TimeStyle {
    fn as_str(self) -> &'static str {
        match self {
            TimeStyle::Date => "date",
            TimeStyle::DateTime => "datetime",
            TimeStyle::Relative => "relative",
            TimeStyle::Day => "day",
            TimeStyle::Clock => "time",
        }
    }
}

/// An instant (Unix seconds) and how to show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub at: i64,
    pub style: TimeStyle,
}

/// What a card's times are read against: now, the person's time zone and
/// how they write dates. The core sets it on every card it draws
/// (`Card::clock`) from its own clock, the household's zone and the
/// person's `dates` setting; the gallery sets a fixed one, so its pages
/// stay the same byte for byte.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub now: i64,
    /// `None`: unknown, so times are in UTC and say so.
    pub zone: Option<jiff::tz::TimeZone>,
    pub dates: sesh_core::Dates,
}

impl Clock {
    pub fn new(now: i64, zone: Option<jiff::tz::TimeZone>, dates: sesh_core::Dates) -> Self {
        Clock { now, zone, dates }
    }

    fn tz(&self) -> jiff::tz::TimeZone {
        self.zone.clone().unwrap_or(jiff::tz::TimeZone::UTC)
    }

    /// The local date and time of `at`.
    fn local(&self, at: i64) -> Option<jiff::civil::DateTime> {
        let t = jiff::Timestamp::from_second(at).ok()?;
        Some(t.to_zoned_datetime(self.tz()).datetime())
    }

    /// Today, where the person is.
    pub fn today(&self) -> jiff::civil::Date {
        self.local(self.now)
            .map(|d| d.date())
            .unwrap_or(jiff::civil::date(1970, 1, 1))
    }
}

/// The one family of functions that puts a time into words (specs/037
/// cards). Pure: everything comes in as arguments, `Clock` included.
pub mod human {
    use super::Clock;
    use jiff::civil::Date;
    use sesh_core::Dates;

    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const WEEKDAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];

    fn month(d: Date) -> &'static str {
        MONTHS[(d.month() as usize).saturating_sub(1).min(11)]
    }

    /// Monday is 0.
    pub fn weekday(d: Date) -> &'static str {
        WEEKDAYS[d.weekday().to_monday_zero_offset() as usize]
    }

    /// A time of day: "07:30", or "7:30 am" where dates are written
    /// month first.
    pub fn clock(hour: u8, minute: u8, dates: Dates) -> String {
        let (h, m) = (hour.min(23), minute.min(59));
        match dates {
            Dates::Mdy => {
                let twelve = match h % 12 {
                    0 => 12,
                    x => x,
                };
                format!("{twelve}:{m:02} {}", if h < 12 { "am" } else { "pm" })
            }
            Dates::Dmy | Dates::Ymd => format!("{h:02}:{m:02}"),
        }
    }

    /// An hour alone, in the person's style: "14", or "2 pm" where
    /// dates are written month first.
    pub fn hour(hour: u8, dates: Dates) -> String {
        let h = hour.min(23);
        match dates {
            Dates::Mdy => {
                let twelve = match h % 12 {
                    0 => 12,
                    x => x,
                };
                format!("{twelve} {}", if h < 12 { "am" } else { "pm" })
            }
            Dates::Dmy | Dates::Ymd => format!("{h:02}"),
        }
    }

    /// A whole date in the person's order: "31 December 2026",
    /// "December 31, 2026" or "2026-12-31".
    pub fn full_date(d: Date, dates: Dates) -> String {
        match dates {
            Dates::Dmy => format!("{} {} {}", d.day(), month(d), d.year()),
            Dates::Mdy => format!("{} {}, {}", month(d), d.day(), d.year()),
            Dates::Ymd => format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()),
        }
    }

    /// A date without its year when it is this year's: "16 January".
    fn short_date(d: Date, today: Date, dates: Dates) -> String {
        if d.year() != today.year() {
            return full_date(d, dates);
        }
        match dates {
            Dates::Dmy => format!("{} {}", d.day(), month(d)),
            Dates::Mdy => format!("{} {}", month(d), d.day()),
            Dates::Ymd => full_date(d, dates),
        }
    }

    /// How many days `d` is after `today` (negative: before).
    fn days_between(today: Date, d: Date) -> i64 {
        today
            .until(d)
            .map(|s| i64::from(s.get_days()))
            .unwrap_or(i64::MAX)
    }

    /// A day as part of a sentence: "today", "tomorrow", "yesterday",
    /// else the whole date: "until 31 December 2026".
    pub fn date(d: Date, today: Date, dates: Dates) -> String {
        match days_between(today, d) {
            0 => "today".into(),
            1 => "tomorrow".into(),
            -1 => "yesterday".into(),
            _ => full_date(d, dates),
        }
    }

    /// A day as the start of a moment: "today", "tomorrow", "yesterday",
    /// a weekday within the coming week ("Friday"), else the date,
    /// its year only when it isn't this year's.
    fn day_of(d: Date, today: Date, dates: Dates) -> String {
        match days_between(today, d) {
            0 => "today".into(),
            1 => "tomorrow".into(),
            -1 => "yesterday".into(),
            2..=6 => weekday(d).into(),
            _ => short_date(d, today, dates),
        }
    }

    /// A day's heading: "Today", "Tomorrow", "Friday 16 January".
    pub fn heading(d: Date, today: Date, dates: Dates) -> String {
        match days_between(today, d) {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            -1 => "Yesterday".into(),
            _ => format!("{} {}", weekday(d), short_date(d, today, dates)),
        }
    }

    /// An instant: "today at 10:00", "Friday at 07:30", "21 September at
    /// 14:13", in the person's zone; "… UTC" when it is unknown.
    pub fn moment(at: i64, c: &Clock) -> String {
        let Some(t) = c.local(at) else {
            return String::new();
        };
        let mut s = format!(
            "{} at {}",
            day_of(t.date(), c.today(), c.dates),
            clock(t.hour() as u8, t.minute() as u8, c.dates)
        );
        if c.zone.is_none() {
            s.push_str(" UTC");
        }
        s
    }

    /// A time of day alone, in the person's zone.
    pub fn time_of_day(at: i64, c: &Clock) -> String {
        let Some(t) = c.local(at) else {
            return String::new();
        };
        let mut s = clock(t.hour() as u8, t.minute() as u8, c.dates);
        if c.zone.is_none() {
            s.push_str(" UTC");
        }
        s
    }

    fn count(n: i64, one: &str, many: &str) -> String {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    }

    /// How far `at` is from `now`: "in 15 minutes", "in 2 hours", "in 3
    /// days", "5 minutes ago", "now".
    pub fn relative(at: i64, now: i64) -> String {
        let d = at - now;
        let a = d.abs();
        if a < 60 {
            return "now".into();
        }
        let span = if a < 3600 {
            count(a / 60, "minute", "minutes")
        } else if a < 2 * 86_400 {
            count((a + 1800) / 3600, "hour", "hours")
        } else {
            count((a + 43_200) / 86_400, "day", "days")
        };
        if d > 0 {
            format!("in {span}")
        } else {
            format!("{span} ago")
        }
    }

    /// A size in bytes: "312 bytes", "182 KB", "1.4 MB".
    pub fn bytes(n: i64) -> String {
        let n = n.max(0);
        if n < 1000 {
            return count(n, "byte", "bytes");
        }
        let (v, unit) = if n < 1_000_000 {
            (n as f64 / 1e3, "KB")
        } else if n < 1_000_000_000 {
            (n as f64 / 1e6, "MB")
        } else {
            (n as f64 / 1e9, "GB")
        };
        if v < 10.0 {
            format!("{:.1} {unit}", (v * 10.0).round() / 10.0)
        } else {
            format!("{} {unit}", v.round() as i64)
        }
    }
}

impl Time {
    pub fn new(at: i64, style: TimeStyle) -> Self {
        Time { at, style }
    }

    /// The time in words, against `c`; with no clock, in UTC, whole.
    pub fn words(&self, c: Option<&Clock>) -> String {
        let utc;
        let c = match c {
            Some(c) => c,
            None => {
                // No clock: the instant itself, in UTC, in full.
                utc = Clock::new(self.at, None, sesh_core::Dates::Dmy);
                let Some(t) = utc.local(self.at) else {
                    return String::new();
                };
                let date = human::full_date(t.date(), utc.dates);
                return match self.style {
                    TimeStyle::Date => date,
                    TimeStyle::Day => format!("{} {}", human::weekday(t.date()), date),
                    TimeStyle::Clock => human::time_of_day(self.at, &utc),
                    TimeStyle::DateTime | TimeStyle::Relative => {
                        format!("{date} at {}", human::time_of_day(self.at, &utc))
                    }
                };
            }
        };
        let Some(t) = c.local(self.at) else {
            return String::new();
        };
        match self.style {
            TimeStyle::Date => human::date(t.date(), c.today(), c.dates),
            TimeStyle::Day => human::heading(t.date(), c.today(), c.dates),
            TimeStyle::Clock => human::time_of_day(self.at, c),
            TimeStyle::DateTime => human::moment(self.at, c),
            TimeStyle::Relative => human::relative(self.at, c.now),
        }
    }

    /// As HTML: a `<time>` with its instant, which the card's script
    /// says again in the browser's own zone and clock style (specs/123
    /// research R12). The gateway's own words inside it, there for a
    /// page that runs no script, are in UTC: never in a zone of the
    /// gateway's.
    ///
    /// With the person's zone known, `datetime` is the moment with its
    /// offset there and `data-zone` names the zone (specs/124 T013); with
    /// none, UTC's, as before. `data-at` is always the moment in UTC.
    pub(crate) fn html_at(&self, c: Option<&Clock>) -> String {
        let Ok(t) = jiff::Timestamp::from_second(self.at) else {
            return String::new();
        };
        let iso = t.to_string();
        let utc = c.map(|c| Clock::new(c.now, None, c.dates));
        let shown = escape(&self.words(utc.as_ref()), FieldKind::Other);
        let zoned = c.and_then(|c| c.zone.clone()).and_then(|tz| {
            let name = tz.iana_name()?.to_string();
            let local = t
                .to_zoned_datetime(tz)
                .strftime("%Y-%m-%dT%H:%M:%S%:z")
                .to_string();
            Some((local, name))
        });
        match zoned {
            Some((local, name)) => format!(
                "<time datetime={local} data-at={iso} data-zone={} data-style={}>{shown}</time>",
                escape_value(&name),
                self.style.as_str()
            ),
            None => format!(
                "<time datetime={iso} data-at={iso} data-style={}>{shown}</time>",
                self.style.as_str()
            ),
        }
    }
}

/// A host name that passed [`valid_host`]: lower-case letters, digits,
/// hyphens and dots, nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host(String);

impl Host {
    pub fn new(s: &str) -> Option<Self> {
        valid_host(s).then(|| Host(s.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `s` is a host name as sesh keeps one: dotted labels of
/// lower-case letters, digits and inner hyphens, at most 253 characters.
pub fn valid_host(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// What fills a template's `{}`.
#[derive(Clone, Debug)]
pub enum Slot {
    Num(i64),
    Time(Time),
    Host(Host),
    Words(Words),
    /// A time of day: "07:30" (or "7:30 am", by the person's style).
    Clock(u8, u8),
    /// An hour alone, as a forecast's hours are headed: "14" (or "2 pm").
    Hour(u8),
    /// A calendar day, read against the card's clock: "tomorrow",
    /// "31 December 2026".
    Date(jiff::civil::Date),
    /// A size in bytes: "182 KB".
    Bytes(i64),
    /// How many boxes of this name are ticked (a list's, specs/100):
    /// drawn as the number now, which `card.js` keeps as the boxes change.
    Ticked(&'static str, i64),
}

#[derive(Clone, Debug)]
enum Said {
    Fixed(&'static str),
    Filled(&'static str, Vec<Slot>),
}

/// The gateway's own words. Made only from a `&'static str` or a fixed
/// template: there is no `From<String>`, and no constructor takes one.
#[derive(Clone, Debug)]
pub struct Words(Said);

impl From<&'static str> for Words {
    fn from(s: &'static str) -> Self {
        Words(Said::Fixed(s))
    }
}

impl Words {
    pub const fn new(s: &'static str) -> Self {
        Words(Said::Fixed(s))
    }

    /// `template` with each `{}` filled, in order, by `slots`. A slot
    /// with no `{}` left is dropped; a `{}` with no slot stays empty.
    pub fn fill(template: &'static str, slots: Vec<Slot>) -> Self {
        Words(Said::Filled(template, slots))
    }

    /// The words as plain text, for an agent's result or the audit log
    /// (never for a page: that is `html`).
    pub fn text(&self) -> String {
        match &self.0 {
            Said::Fixed(s) => s.to_string(),
            Said::Filled(t, slots) => {
                let mut out = String::new();
                let mut slots = slots.iter();
                for (i, part) in t.split("{}").enumerate() {
                    if i > 0
                        && let Some(s) = slots.next()
                    {
                        out.push_str(&match s {
                            Slot::Num(n) => n.to_string(),
                            Slot::Time(t) => jiff::Timestamp::from_second(t.at)
                                .map(|t| t.to_string())
                                .unwrap_or_default(),
                            Slot::Host(h) => h.as_str().to_string(),
                            Slot::Words(w) => w.text(),
                            Slot::Clock(h, m) => human::clock(*h, *m, sesh_core::Dates::Dmy),
                            Slot::Hour(h) => human::hour(*h, sesh_core::Dates::Dmy),
                            Slot::Date(d) => d.to_string(),
                            Slot::Bytes(n) => human::bytes(*n),
                            Slot::Ticked(_, n) => n.to_string(),
                        });
                    }
                    out.push_str(part);
                }
                out
            }
        }
    }

    pub(crate) fn html(&self) -> String {
        self.html_at(None)
    }

    /// The words as HTML, their times and days read against `c`.
    pub(crate) fn html_at(&self, c: Option<&Clock>) -> String {
        match &self.0 {
            Said::Fixed(s) => escape(s, FieldKind::Other),
            Said::Filled(t, slots) => {
                let mut out = String::new();
                let mut slots = slots.iter();
                for (i, part) in t.split("{}").enumerate() {
                    if i > 0
                        && let Some(s) = slots.next()
                    {
                        let dates = c.map(|c| c.dates).unwrap_or_default();
                        out.push_str(&match s {
                            Slot::Num(n) => n.to_string(),
                            Slot::Time(t) => t.html_at(c),
                            Slot::Host(h) => escape(h.as_str(), FieldKind::Other),
                            Slot::Words(w) => w.html_at(c),
                            Slot::Clock(h, m) => human::clock(*h, *m, dates),
                            Slot::Hour(h) => human::hour(*h, dates),
                            Slot::Date(d) => escape(
                                &match c {
                                    Some(c) => human::date(*d, c.today(), dates),
                                    None => human::full_date(*d, dates),
                                },
                                FieldKind::Other,
                            ),
                            Slot::Bytes(n) => human::bytes(*n),
                            Slot::Ticked(name, n) => {
                                format!("<span data-ticked={}>{n}</span>", escape_value(name))
                            }
                        });
                    }
                    out.push_str(&escape(part, FieldKind::Other));
                }
                out
            }
        }
    }

    /// The words for an attribute (a button's question): as `html`,
    /// without a time's element.
    pub(crate) fn attr(&self) -> String {
        match &self.0 {
            Said::Fixed(s) => escape_value(s),
            Said::Filled(t, slots) => {
                let mut out = String::new();
                let mut slots = slots.iter();
                for (i, part) in t.split("{}").enumerate() {
                    if i > 0
                        && let Some(s) = slots.next()
                    {
                        out.push_str(&match s {
                            Slot::Num(n) => n.to_string(),
                            Slot::Time(t) => escape_value(
                                &jiff::Timestamp::from_second(t.at)
                                    .map(|t| t.to_string())
                                    .unwrap_or_default(),
                            ),
                            Slot::Host(h) => escape_value(h.as_str()),
                            Slot::Words(w) => w.attr(),
                            Slot::Clock(h, m) => human::clock(*h, *m, sesh_core::Dates::Dmy),
                            Slot::Hour(h) => human::hour(*h, sesh_core::Dates::Dmy),
                            Slot::Date(d) => human::full_date(*d, sesh_core::Dates::Dmy),
                            Slot::Bytes(n) => human::bytes(*n),
                            Slot::Ticked(_, n) => n.to_string(),
                        });
                    }
                    out.push_str(&escape_value(part));
                }
                out
            }
        }
    }
}

/// The most characters any `Outside` may hold, whatever its maker asks.
pub const OUTSIDE_MAX: usize = 20_000;

/// Text from outside the gateway: bounded when made, drawn only by
/// `escape`, in its own `<bdi dir=auto>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    text: String,
    kind: FieldKind,
}

impl Outside {
    /// One line of outside text, at most `max` characters (an ellipsis
    /// ends a cut one). A line break in it is shown as its marker.
    pub fn new(text: &str, max: usize) -> Self {
        Outside {
            text: bound(text, max),
            kind: FieldKind::Other,
        }
    }

    /// Outside text whose line breaks and tabs are kept (a memory, a
    /// request, a note's text); a `Quote` shows it pre-wrapped.
    pub fn lines(text: &str, max: usize) -> Self {
        Outside {
            text: bound(text, max),
            kind: FieldKind::Text,
        }
    }

    /// An address: every non-ASCII character flagged.
    pub fn address(text: &str, max: usize) -> Self {
        Outside {
            text: bound(text, max),
            kind: FieldKind::Address,
        }
    }

    /// An approval's value, never cut, as a field of `kind` shows it:
    /// what the person reads is what runs (specs/012 FR-003). Only the
    /// approval's stored call uses it.
    pub fn whole(text: &str, kind: FieldKind) -> Self {
        Outside {
            text: text.to_string(),
            kind,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn html(&self) -> String {
        format!("<bdi dir=auto>{}</bdi>", escape(&self.text, self.kind))
    }
}

fn bound(text: &str, max: usize) -> String {
    let max = max.clamp(1, OUTSIDE_MAX);
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut s: String = text.chars().take(max - 1).collect();
    s.push('…');
    s
}

/// A piece of a `Line`.
#[derive(Clone, Debug)]
pub enum Piece {
    Words(Words),
    Outside(Outside),
}

/// The gateway's words and outside text, in order: a note, a heading, a
/// row's title.
#[derive(Clone, Debug, Default)]
pub struct Line(Vec<Piece>);

impl Line {
    pub fn new() -> Self {
        Line(Vec::new())
    }

    /// The line as plain text, to measure it (never for a page).
    pub fn text(&self) -> String {
        self.0
            .iter()
            .map(|p| match p {
                Piece::Words(w) => w.text(),
                Piece::Outside(o) => o.text().to_string(),
            })
            .collect()
    }

    pub fn then(mut self, p: impl Into<Piece>) -> Self {
        self.0.push(p.into());
        self
    }

    /// This line, then all of `other`.
    pub fn and(mut self, other: Line) -> Self {
        self.0.extend(other.0);
        self
    }

    pub(crate) fn html(&self) -> String {
        self.html_at(None)
    }

    pub(crate) fn html_at(&self, c: Option<&Clock>) -> String {
        self.0
            .iter()
            .map(|p| match p {
                Piece::Words(w) => w.html_at(c),
                Piece::Outside(o) => o.html(),
            })
            .collect()
    }

    /// Whether the line holds nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every outside text in the line.
    pub(crate) fn outsides(&self) -> impl Iterator<Item = &Outside> {
        self.0.iter().filter_map(|p| match p {
            Piece::Outside(o) => Some(o),
            Piece::Words(_) => None,
        })
    }
}

impl From<Words> for Piece {
    fn from(w: Words) -> Self {
        Piece::Words(w)
    }
}

impl From<&'static str> for Piece {
    fn from(w: &'static str) -> Self {
        Piece::Words(Words::new(w))
    }
}

impl From<Outside> for Piece {
    fn from(o: Outside) -> Self {
        Piece::Outside(o)
    }
}

impl<T: Into<Piece>> From<T> for Line {
    fn from(p: T) -> Self {
        Line(vec![p.into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::marker::PhantomData;

    /// Whether `T: From<String>`, decided at compile time: an inherent
    /// constant wins when its bound holds, else the trait's default.
    struct Probe<T>(PhantomData<T>);
    trait No {
        const FROM_STRING: bool = false;
    }
    impl<T> No for Probe<T> {}
    impl<T: From<String>> Probe<T> {
        #[allow(dead_code)]
        const FROM_STRING: bool = true;
    }

    #[test]
    fn words_cant_be_made_from_a_string() {
        // The probe itself works: a type that can is seen to.
        const { assert!(Probe::<String>::FROM_STRING) };
        const { assert!(Probe::<Box<str>>::FROM_STRING) };
        const { assert!(!Probe::<Words>::FROM_STRING) };
        const { assert!(!Probe::<Piece>::FROM_STRING) };
        const { assert!(!Probe::<Line>::FROM_STRING) };
        const { assert!(!Probe::<Slot>::FROM_STRING) };
    }

    #[test]
    fn words_are_escaped_and_filled_only_with_what_a_slot_may_hold() {
        assert_eq!(Words::new("Don't <b>").html(), "Don&#39;t &lt;b&gt;");
        let w = Words::fill(
            "{} logins on {}, {}",
            vec![
                Slot::Num(3),
                Slot::Host(Host::new("shop.example").unwrap()),
                Slot::Words(Words::new("kept")),
            ],
        );
        assert_eq!(w.html(), "3 logins on shop.example, kept");
        assert!(Host::new("Shop.example").is_none());
        assert!(Host::new("<b>.example").is_none());
        assert!(Host::new("a.example/x").is_none());
        let t = Words::fill(
            "Saved {}",
            vec![Slot::Time(Time::new(1_768_467_600, TimeStyle::Date))],
        );
        assert_eq!(
            t.html(),
            "Saved <time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=date>15 January 2026</time>"
        );
        assert_eq!(
            Words::new("Forget \"it\"?").attr(),
            "Forget &quot;it&quot;?"
        );
    }

    #[test]
    fn outside_is_bounded_to_its_maximum() {
        let o = Outside::new("abcdefgh", 4);
        assert_eq!(o.text(), "abc…");
        assert_eq!(o.text().chars().count(), 4);
        // Characters, not bytes: a cut never splits one.
        let o = Outside::lines("ééééé", 3);
        assert_eq!(o.text(), "éé…");
        assert_eq!(Outside::new("short", 10).text(), "short");
        assert_eq!(Outside::new("x", 0).text(), "x");
        let huge = "y".repeat(OUTSIDE_MAX + 10);
        assert_eq!(
            Outside::new(&huge, usize::MAX).text().chars().count(),
            OUTSIDE_MAX
        );
    }

    #[test]
    fn outside_is_escaped_and_isolated() {
        assert_eq!(
            Outside::new("a & <b> \"c\" 'd'", 100).html(),
            "<bdi dir=auto>a &amp; &lt;b&gt; &quot;c&quot; &#39;d&#39;</bdi>"
        );
        // A line break is kept only where lines are.
        assert_eq!(
            Outside::lines("a\nb", 10).html(),
            "<bdi dir=auto>a\nb</bdi>"
        );
        assert_eq!(
            Outside::new("a\nb", 10).html(),
            "<bdi dir=auto>a<span class=mk>⟦U+000A⟧</span>b</bdi>"
        );
        assert!(
            Outside::address("p\u{0430}ypal.example", 100)
                .html()
                .contains("<mark class=na>\u{0430}<sup>U+0430</sup></mark>")
        );
    }

    #[test]
    fn an_emoji_keeps_its_style_and_a_run_of_selectors_is_shown() {
        let one = Outside::new("I \u{2764}\u{FE0F} it", OUTSIDE_MAX).html();
        assert!(
            one.contains("\u{2764}\u{FE0F}") && !one.contains("⟦"),
            "{one}"
        );
        let run = Outside::new("a\u{FE0F}\u{FE0F}\u{FE0F}", OUTSIDE_MAX).html();
        assert_eq!(run.matches("⟦U+FE0F⟧").count(), 2, "{run}");
        assert!(!escape_value("a\u{FE0F}\u{FE0F}").contains("\u{FE0F}\u{FE0F}"));
    }

    #[test]
    fn every_hidden_and_direction_character_is_shown_as_its_marker() {
        let all: String = (0u32..=0x10FFFF)
            .filter_map(char::from_u32)
            .filter(|c| hidden(*c))
            .collect();
        // The list holds what matters most.
        for c in [
            '\u{202E}',
            '\u{200B}',
            '\u{2066}',
            '\u{FEFF}',
            '\u{E0041}',
            '\u{0}',
            // F20: separators, odd spaces, variation selectors, private use.
            '\u{2028}',
            '\u{2029}',
            '\u{2009}',
            '\u{FE01}',
            '\u{E0100}',
            '\u{E000}',
            '\u{0600}',
        ] {
            assert!(all.contains(c), "{:04X}", c as u32);
        }
        // Private use alone is far past one field's limit, so check in
        // pieces that fit.
        let chars: Vec<char> = all.chars().collect();
        for piece in chars.chunks(2_000) {
            let piece: String = piece.iter().collect();
            for o in [
                Outside::new(&piece, OUTSIDE_MAX),
                Outside::lines(&piece, OUTSIDE_MAX),
            ] {
                let h = o.html();
                // Read the markers back in order: one per character, in
                // the same order, and none of the characters raw.
                let shown: Vec<u32> = h
                    .split("⟦U+")
                    .skip(1)
                    .map(|m| u32::from_str_radix(&m[..m.find('⟧').unwrap()], 16).unwrap())
                    .collect();
                let want: Vec<u32> = piece
                    .chars()
                    .filter(|c| !(o.kind == FieldKind::Text && (*c == '\n' || *c == '\t')))
                    .map(|c| c as u32)
                    .collect();
                assert_eq!(shown, want, "every character gets its marker");
                assert!(
                    !h.chars().any(|c| hidden(c) && c != '\n' && c != '\t'),
                    "a hidden character reached the card raw"
                );
            }
        }
        // A value kept for editing holds none raw either.
        let v = escape_value(&all);
        assert!(!v.chars().any(|c| hidden(c) && c != '\n' && c != '\t'));
    }

    #[test]
    fn a_line_mixes_the_gateways_words_and_outside_text() {
        let l = Line::from("Asked of ")
            .then(Outside::new("<img src=x onerror=alert(1)>", 100))
            .then(Words::new(" today"));
        assert_eq!(
            l.html(),
            "Asked of <bdi dir=auto>&lt;img src=x onerror=alert(1)&gt;</bdi> today"
        );
        assert_eq!(Line::new().html(), "");
        assert_eq!(
            Line::from("A ")
                .and(Line::from(Outside::new("b", 9)).then("."))
                .html(),
            "A <bdi dir=auto>b</bdi>."
        );
    }

    /// Thursday 15 January 2026, 10:00 in Oslo (09:00 UTC).
    const NOW: i64 = 1_768_467_600;

    fn oslo(dates: sesh_core::Dates) -> Clock {
        Clock::new(NOW, jiff::tz::TimeZone::get("Europe/Oslo").ok(), dates)
    }

    fn at(s: &str) -> i64 {
        s.parse::<jiff::Timestamp>().unwrap().as_second()
    }

    #[test]
    fn a_moment_is_said_as_a_person_says_it_in_their_own_zone() {
        use sesh_core::Dates::*;
        let c = oslo(Dmy);
        let m = |s: &str| human::moment(at(s), &c);
        assert_eq!(m("2026-01-15T09:00:00Z"), "today at 10:00");
        assert_eq!(m("2026-01-16T06:30:00Z"), "tomorrow at 07:30");
        assert_eq!(m("2026-01-14T13:13:00Z"), "yesterday at 14:13");
        assert_eq!(m("2026-01-17T06:30:00Z"), "Saturday at 07:30");
        assert_eq!(m("2026-01-21T06:30:00Z"), "Wednesday at 07:30");
        assert_eq!(m("2026-01-22T06:30:00Z"), "22 January at 07:30");
        assert_eq!(m("2026-01-10T06:30:00Z"), "10 January at 07:30");
        assert_eq!(m("2027-02-01T11:00:00Z"), "1 February 2027 at 12:00");
        // Midnight in Oslo is still yesterday in UTC: the person's day.
        assert_eq!(m("2026-01-15T23:30:00Z"), "tomorrow at 00:30");
        // Their own order and clock.
        let us = oslo(Mdy);
        assert_eq!(
            human::moment(at("2026-01-22T13:05:00Z"), &us),
            "January 22 at 2:05 pm"
        );
        assert_eq!(
            human::moment(at("2026-01-15T23:00:00Z"), &us),
            "tomorrow at 12:00 am"
        );
        let iso = oslo(Ymd);
        assert_eq!(
            human::moment(at("2026-03-01T08:00:00Z"), &iso),
            "2026-03-01 at 09:00"
        );
        // An unknown zone says it is UTC.
        let utc = Clock::new(NOW, None, Dmy);
        assert_eq!(
            human::moment(at("2026-01-15T09:00:00Z"), &utc),
            "today at 09:00 UTC"
        );
    }

    #[test]
    fn days_dates_clocks_spans_and_sizes_read_as_words() {
        use jiff::civil::date;
        use sesh_core::Dates::*;
        let today = date(2026, 1, 15);
        assert_eq!(
            human::date(date(2026, 12, 31), today, Dmy),
            "31 December 2026"
        );
        assert_eq!(
            human::date(date(2026, 12, 31), today, Mdy),
            "December 31, 2026"
        );
        assert_eq!(human::date(date(2026, 12, 31), today, Ymd), "2026-12-31");
        assert_eq!(human::date(date(2026, 1, 16), today, Dmy), "tomorrow");
        assert_eq!(human::date(today, today, Dmy), "today");
        assert_eq!(human::heading(today, today, Dmy), "Today");
        assert_eq!(
            human::heading(date(2026, 1, 23), today, Dmy),
            "Friday 23 January"
        );
        assert_eq!(human::clock(7, 30, Dmy), "07:30");
        assert_eq!(human::clock(7, 30, Mdy), "7:30 am");
        assert_eq!(human::clock(12, 0, Mdy), "12:00 pm");
        assert_eq!(human::clock(99, 99, Dmy), "23:59");
        // A forecast's hours (specs/097).
        assert_eq!(human::hour(7, Dmy), "07");
        assert_eq!(human::hour(14, Mdy), "2 pm");
        assert_eq!(human::hour(0, Mdy), "12 am");
        assert_eq!(human::hour(99, Ymd), "23");
        for (d, said) in [
            (0, "now"),
            (30, "now"),
            (60, "in 1 minute"),
            (15 * 60, "in 15 minutes"),
            (3600, "in 1 hour"),
            (5400, "in 2 hours"),
            (3 * 86_400, "in 3 days"),
            (-5 * 60, "5 minutes ago"),
        ] {
            assert_eq!(human::relative(NOW + d, NOW), said, "{d}");
        }
        for (n, said) in [
            (1, "1 byte"),
            (312, "312 bytes"),
            (182_400, "182 KB"),
            (1_400_000, "1.4 MB"),
            (2_000_000_000, "2.0 GB"),
        ] {
            assert_eq!(human::bytes(n), said);
        }
    }

    #[test]
    fn a_time_on_a_card_is_drawn_in_words_against_its_clock() {
        let c = oslo(sesh_core::Dates::Dmy);
        let t = |s: &str, style| Time::new(at(s), style).html_at(Some(&c));
        // Every moment is the browser's to say (specs/123 research R12):
        // the gateway's words are UTC's, never the person's zone. With
        // the person's zone known, the moment carries its offset there
        // and names the zone (specs/124 T013).
        let zoned = |local: &str, iso: &str, style: &str, words: &str| {
            format!(
                "<time datetime={local} data-at={iso} data-zone=Europe/Oslo data-style={style}>{words}</time>"
            )
        };
        let slot = |iso: &str, style: &str, words: &str| {
            format!("<time datetime={iso} data-at={iso} data-style={style}>{words}</time>")
        };
        assert_eq!(
            t("2026-01-15T10:00:00Z", TimeStyle::Relative),
            zoned(
                "2026-01-15T11:00:00+01:00",
                "2026-01-15T10:00:00Z",
                "relative",
                "in 1 hour"
            )
        );
        let tomorrow = t("2026-01-16T06:30:00Z", TimeStyle::DateTime);
        assert_eq!(
            tomorrow,
            zoned(
                "2026-01-16T07:30:00+01:00",
                "2026-01-16T06:30:00Z",
                "datetime",
                "tomorrow at 06:30 UTC"
            )
        );
        let words = |h: &str| h.split('>').nth(1).unwrap_or("").to_string();
        assert!(
            !words(&tomorrow).contains("07:30"),
            "Oslo's clock is not written"
        );
        assert!(!words(&t("2026-01-16T06:30:00Z", TimeStyle::Clock)).contains("07:30"));
        let utc = Clock::new(NOW, None, sesh_core::Dates::Dmy);
        assert_eq!(
            Time::new(NOW, TimeStyle::DateTime).html_at(Some(&utc)),
            slot("2026-01-15T09:00:00Z", "datetime", "today at 09:00 UTC")
        );
        // Slots: a day, a time of day and a size.
        let w = Words::fill(
            "{} at {}, until {} ({})",
            vec![
                Slot::Words(Words::new("Fridays")),
                Slot::Clock(7, 30),
                Slot::Date(jiff::civil::date(2026, 12, 31)),
                Slot::Bytes(182_400),
            ],
        );
        assert_eq!(
            w.html_at(Some(&c)),
            "Fridays at 07:30, until 31 December 2026 (182 KB)"
        );
        // Never a raw weekday, ISO date or "UTC" with a known zone.
        let html = w.html_at(Some(&c));
        assert!(!html.contains("fri") && !html.contains("2026-12") && !html.contains("UTC"));
    }
}
