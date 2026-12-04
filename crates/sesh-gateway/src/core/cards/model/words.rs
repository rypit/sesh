//! What a card says (specs/035, ADR 0041): the gateway's own `Words`,
//! text from outside (`Outside`), a `Line` of both, and the one escape
//! every piece of text on a card or an approval goes through.
//!
//! - `Words` are the gateway's: a `&'static str`, or a fixed template
//!   filled with numbers, times, validated host names or other `Words`.
//!   There is no way to make one from a `String`.
//! - `Outside` is anything an agent wrote or that came from outside (a
//!   memory, a schedule's name, an event's title, a mail). It is bounded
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
        )
}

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
    let address = matches!(kind, FieldKind::Address | FieldKind::Addresses);
    for c in s.chars() {
        if let Some(e) = entity(c) {
            out.push_str(e);
        } else if (c == '\n' || c == '\t') && kind == FieldKind::Text {
            out.push(c);
        } else if hidden(c) {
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
    for c in s.chars() {
        if let Some(e) = entity(c) {
            out.push_str(e);
        } else if hidden(c) && c != '\n' && c != '\t' {
            out.push_str(&format!("&#x{:X};", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// How a `Time` is shown: the card's script writes it in the person's
/// locale; until then, and for a screenshot, it reads in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeStyle {
    Date,
    DateTime,
    Relative,
    /// A day's heading on the agenda: weekday, day and month.
    Day,
    /// A time of day alone: an event's start on the agenda.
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

impl Time {
    pub fn new(at: i64, style: TimeStyle) -> Self {
        Time { at, style }
    }

    pub(crate) fn html(&self) -> String {
        let Ok(t) = jiff::Timestamp::from_second(self.at) else {
            return String::new();
        };
        let iso = t.to_string();
        let z = t.to_zoned_datetime(jiff::tz::TimeZone::UTC);
        let shown = match self.style {
            TimeStyle::Date => z.strftime("%-d %B %Y").to_string(),
            TimeStyle::Day => z.strftime("%A %-d %B").to_string(),
            TimeStyle::Clock => z.strftime("%H:%M UTC").to_string(),
            TimeStyle::DateTime | TimeStyle::Relative => {
                z.strftime("%-d %B %Y, %H:%M UTC").to_string()
            }
        };
        format!(
            "<time datetime={iso} data-at={iso} data-style={}>{shown}</time>",
            self.style.as_str()
        )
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
                        });
                    }
                    out.push_str(part);
                }
                out
            }
        }
    }

    pub(crate) fn html(&self) -> String {
        match &self.0 {
            Said::Fixed(s) => escape(s, FieldKind::Other),
            Said::Filled(t, slots) => {
                let mut out = String::new();
                let mut slots = slots.iter();
                for (i, part) in t.split("{}").enumerate() {
                    if i > 0
                        && let Some(s) = slots.next()
                    {
                        out.push_str(&match s {
                            Slot::Num(n) => n.to_string(),
                            Slot::Time(t) => t.html(),
                            Slot::Host(h) => escape(h.as_str(), FieldKind::Other),
                            Slot::Words(w) => w.html(),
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
    /// request, a mail's body); a `Quote` shows it pre-wrapped.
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
        self.0
            .iter()
            .map(|p| match p {
                Piece::Words(w) => w.html(),
                Piece::Outside(o) => o.html(),
            })
            .collect()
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
        ] {
            assert!(all.contains(c), "{:04X}", c as u32);
        }
        for o in [
            Outside::new(&all, OUTSIDE_MAX),
            Outside::lines(&all, OUTSIDE_MAX),
        ] {
            let h = o.html();
            for c in all.chars() {
                if o.kind == FieldKind::Text && (c == '\n' || c == '\t') {
                    continue;
                }
                assert!(!h.contains(c), "{:04X} reached the card raw", c as u32);
                assert!(
                    h.contains(&format!("⟦U+{:04X}⟧", c as u32)),
                    "{:04X}: no marker",
                    c as u32
                );
            }
        }
        // A value kept for editing holds none raw either.
        let v = escape_value(&all);
        assert!(
            all.chars()
                .filter(|c| *c != '\n' && *c != '\t')
                .all(|c| !v.contains(c))
        );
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
}
