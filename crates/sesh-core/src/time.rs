//! A time and the zone it was made in (specs/124, ADR 0118).
//!
//! sesh keeps a moment as whole seconds where it is only compared; where
//! a time is written for someone to read (a file in the person's folder,
//! a card, a line to the agent, an `/api` answer) it is an [`At`]: the
//! moment, the offset from UTC it had then, and the zone's IANA name.
//! Its text form is RFC 9557, `2026-12-27T14:11:00-05:00[America/New_York]`.
//! The offset is kept as it was made, never worked out again from a
//! newer tz database, so the wall-clock time it was written with stays
//! exact.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};

/// The name a time made in UTC carries.
pub const UTC: &str = "UTC";

/// A moment, its offset then, and the zone it was made in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    secs: i64,
    offset: i32,
    zone: String,
}

/// A wall-clock time that came from outside with no zone (a camera that
/// wrote none, a feed's date-time with no offset). It is never a moment
/// and never compared with one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Floating(pub DateTime);

/// Whether `name` is a zone this build's tz database knows.
pub fn known_zone(name: &str) -> bool {
    !name.is_empty() && TimeZone::get(name).is_ok()
}

fn stamp(secs: i64) -> Timestamp {
    Timestamp::from_second(secs).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// `±HH:MM` for an offset in seconds.
pub fn offset_text(offset: i32) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let a = offset.unsigned_abs();
    format!("{sign}{:02}:{:02}", a / 3600, (a % 3600) / 60)
}

/// The seconds of `±HH:MM`, or `Z`.
fn read_offset(text: &str) -> Option<i32> {
    if text == "Z" {
        return Some(0);
    }
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    let (h, m) = rest.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    let h: i32 = h.parse().ok()?;
    let m: i32 = m.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(sign * (h * 3600 + m * 60))
}

impl At {
    /// `secs` in UTC: the core's and the operator's own times.
    pub fn utc(secs: i64) -> At {
        At {
            secs,
            offset: 0,
            zone: UTC.into(),
        }
    }

    /// `secs` in `zone`, with the offset `zone` has then; UTC for a name
    /// the tz database doesn't know.
    pub fn in_zone(secs: i64, zone: &str) -> At {
        match TimeZone::get(zone) {
            Ok(tz) if zone != UTC => At {
                secs,
                offset: tz.to_offset(stamp(secs)).seconds(),
                zone: zone.into(),
            },
            _ => At::utc(secs),
        }
    }

    /// A time from its column pair: the moment and the rest of its RFC
    /// 9557 form (`-05:00[America/New_York]`). None for a zone column
    /// that can't be read.
    pub fn of(secs: i64, zone_col: &str) -> Option<At> {
        let (off, rest) = zone_col.split_once('[')?;
        let name = rest.strip_suffix(']')?;
        if name.is_empty() || name.contains(['[', ']']) {
            return None;
        }
        Some(At {
            secs,
            offset: read_offset(off)?,
            zone: name.into(),
        })
    }

    /// A time from its RFC 9557 text.
    pub fn parse(text: &str) -> Option<At> {
        let text = text.trim();
        let open = text.find('[')?;
        let (stamp_text, zone_part) = text.split_at(open);
        let ts: Timestamp = stamp_text.parse().ok()?;
        // The offset is the last `±HH:MM` (or `Z`) of the stamp.
        let off = if let Some(stripped) = stamp_text.strip_suffix('Z') {
            let _ = stripped;
            "Z"
        } else {
            stamp_text.get(stamp_text.len().checked_sub(6)?..)?
        };
        At::of(ts.as_second(), &format!("{off}{zone_part}"))
    }

    /// A one-time wall-clock time given in `zone` (a reminder at 02:30).
    /// In the hour a clock goes back it is the first of the two; in the
    /// hour a clock skips it moves to the first moment after the gap, and
    /// the second value says it moved (specs/124 FR-041).
    pub fn from_wall(wall: DateTime, zone: &str) -> Option<(At, bool)> {
        let tz = TimeZone::get(zone).ok()?;
        let amb = tz.to_ambiguous_timestamp(wall);
        match amb.offset() {
            AmbiguousOffset::Unambiguous { offset }
            | AmbiguousOffset::Fold { before: offset, .. } => {
                let ts = offset.to_timestamp(wall).ok()?;
                Some((At::in_zone(ts.as_second(), zone), false))
            }
            AmbiguousOffset::Gap { before, .. } => {
                let past = before.to_timestamp(wall).ok()?;
                let start = tz.preceding(past).next()?.timestamp();
                Some((At::in_zone(start.as_second(), zone), true))
            }
        }
    }

    /// The moment, in whole seconds.
    pub fn secs(&self) -> i64 {
        self.secs
    }

    /// The offset from UTC it had when made, in seconds.
    pub fn offset(&self) -> i32 {
        self.offset
    }

    /// The zone's IANA name, or `UTC`.
    pub fn zone(&self) -> &str {
        &self.zone
    }

    fn off(&self) -> Offset {
        Offset::from_seconds(self.offset).unwrap_or(Offset::UTC)
    }

    /// The wall-clock time it was made with.
    pub fn wall(&self) -> DateTime {
        self.off().to_datetime(stamp(self.secs))
    }

    /// The day it belongs to: its day where it was made.
    pub fn day(&self) -> Date {
        self.wall().date()
    }

    /// The rest of its RFC 9557 form, as kept beside the moment:
    /// `-05:00[America/New_York]`.
    pub fn zone_col(&self) -> String {
        format!("{}[{}]", offset_text(self.offset), self.zone)
    }

    /// RFC 3339 with its own offset: `2026-12-27T14:11:00-05:00`.
    pub fn rfc3339(&self) -> String {
        format!(
            "{}{}",
            self.wall().strftime("%Y-%m-%dT%H:%M:%S"),
            offset_text(self.offset)
        )
    }

    /// RFC 9557: `2026-12-27T14:11:00-05:00[America/New_York]`.
    pub fn rfc9557(&self) -> String {
        format!("{}[{}]", self.rfc3339(), self.zone)
    }

    /// How a line in the person's folder writes it (contracts/folder-times.md):
    /// `2026-12-27 14:11 -05:00`, with the zone's name after it when it
    /// isn't `file_zone`.
    pub fn line(&self, file_zone: &str) -> String {
        let mut s = format!(
            "{} {}",
            self.wall().strftime("%Y-%m-%d %H:%M"),
            offset_text(self.offset)
        );
        if self.zone != file_zone {
            s.push(' ');
            s.push_str(&self.zone);
        }
        s
    }

    /// [`At::line`] with no date, for a file of one day: `14:11 -05:00`.
    pub fn clock_line(&self, file_zone: &str) -> String {
        let mut s = format!(
            "{} {}",
            self.wall().strftime("%H:%M"),
            offset_text(self.offset)
        );
        if self.zone != file_zone {
            s.push(' ');
            s.push_str(&self.zone);
        }
        s
    }

    /// Reads [`At::line`] back, by its own offset alone; `day` gives the
    /// date to a [`At::clock_line`]. The zone's name is the line's, else
    /// `file_zone`.
    pub fn read_line(text: &str, file_zone: &str, day: Option<Date>) -> Option<At> {
        let mut parts = text.split_whitespace();
        let first = parts.next()?;
        let (date, clock) = if first.contains('-') {
            (first.parse::<Date>().ok()?, parts.next()?)
        } else {
            (day?, first)
        };
        let off = read_offset(parts.next()?)?;
        let zone = parts.next().unwrap_or(file_zone);
        let (h, m) = clock.split_once(':')?;
        let (h, m): (i8, i8) = (h.parse().ok()?, m.parse().ok()?);
        let wall = date.at(h, m, 0, 0);
        let ts = Offset::from_seconds(off).ok()?.to_timestamp(wall).ok()?;
        Some(At {
            secs: ts.as_second(),
            offset: off,
            zone: zone.into(),
        })
    }
}

impl PartialOrd for At {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Two times compare by their moments alone.
impl Ord for At {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.secs.cmp(&other.secs)
    }
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.rfc9557())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    // 2026-12-27 19:11:00 UTC.
    const T: i64 = 1_798_398_660;

    #[test]
    fn a_time_prints_and_reads_back_as_rfc_9557() {
        let at = At::in_zone(T, "America/New_York");
        assert_eq!(at.rfc9557(), "2026-12-27T14:11:00-05:00[America/New_York]");
        assert_eq!(At::parse(&at.rfc9557()), Some(at.clone()));
        assert_eq!(at.zone_col(), "-05:00[America/New_York]");
        assert_eq!(At::of(T, &at.zone_col()), Some(at));
        assert_eq!(At::utc(T).rfc9557(), "2026-12-27T19:11:00+00:00[UTC]");
        assert_eq!(At::parse("2026-12-27T19:11:00Z[UTC]"), Some(At::utc(T)));
    }

    #[test]
    fn the_offset_is_kept_as_made() {
        // A zone column that says +01:00 is read as +01:00, whatever the
        // tz database says of that zone now.
        let at = At::of(T, "+01:00[America/New_York]").unwrap();
        assert_eq!(at.offset(), 3600);
        assert_eq!(at.wall().to_string(), "2026-12-27T20:11:00");
    }

    #[test]
    fn times_compare_by_their_moment_alone() {
        let a = At::in_zone(T, "Europe/Lisbon");
        let b = At::in_zone(T + 1, "Pacific/Auckland");
        assert!(a < b);
        assert_eq!(
            At::in_zone(T, "Asia/Tokyo").cmp(&a),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn an_unknown_zone_is_refused_or_utc() {
        assert!(!known_zone("Mars/Olympus"));
        assert!(known_zone("Europe/Lisbon"));
        assert_eq!(At::in_zone(T, "Mars/Olympus"), At::utc(T));
        assert_eq!(At::of(T, "-05:00"), None);
        assert_eq!(At::of(T, "nope[UTC]"), None);
        assert_eq!(At::parse("2026-12-27 14:11"), None);
    }

    #[test]
    fn lines_carry_their_offset_and_read_back_by_it() {
        let at = At::in_zone(T, "America/New_York");
        assert_eq!(at.line("America/New_York"), "2026-12-27 14:11 -05:00");
        assert_eq!(at.clock_line("America/New_York"), "14:11 -05:00");
        let lisbon = At::in_zone(T, "Europe/Lisbon");
        assert_eq!(
            lisbon.line("America/New_York"),
            "2026-12-27 19:11 +00:00 Europe/Lisbon"
        );
        assert_eq!(
            At::read_line(
                "2026-12-27 19:11 +00:00 Europe/Lisbon",
                "America/New_York",
                None
            ),
            Some(lisbon)
        );
        assert_eq!(
            At::read_line("14:11 -05:00", "America/New_York", Some(date(2026, 12, 27))),
            Some(at)
        );
        assert_eq!(
            At::read_line("14:11", "America/New_York", Some(date(2026, 12, 27))),
            None
        );
    }

    #[test]
    fn the_hour_a_clock_goes_back_keeps_two_moments_apart() {
        // 2026-11-01 01:30 happens twice in New York.
        let first = At::read_line("2026-11-01 01:30 -04:00", "America/New_York", None).unwrap();
        let second = At::read_line("2026-11-01 01:30 -05:00", "America/New_York", None).unwrap();
        assert_eq!(second.secs() - first.secs(), 3600);
        assert!(first < second);
    }

    #[test]
    fn a_time_in_the_skipped_hour_moves_to_just_after_it() {
        // 2027-03-14 02:30 doesn't happen in New York; 03:00 EDT does.
        let (at, moved) =
            At::from_wall(date(2027, 3, 14).at(2, 30, 0, 0), "America/New_York").unwrap();
        assert!(moved);
        assert_eq!(at.rfc9557(), "2027-03-14T03:00:00-04:00[America/New_York]");
        let (plain, moved) =
            At::from_wall(date(2027, 3, 14).at(9, 0, 0, 0), "America/New_York").unwrap();
        assert!(!moved);
        assert_eq!(
            plain.rfc9557(),
            "2027-03-14T09:00:00-04:00[America/New_York]"
        );
    }

    #[test]
    fn a_floating_time_is_not_a_moment() {
        let f = Floating(date(2026, 12, 27).at(14, 11, 0, 0));
        assert_eq!(f.0.to_string(), "2026-12-27T14:11:00");
    }

    #[test]
    fn the_day_is_the_day_where_it_was_made() {
        // 2026-12-28 01:00 in Tokyo is still the 27th in New York.
        let t = 1_798_387_200; // 2026-12-27 16:00 UTC
        assert_eq!(At::in_zone(t, "Asia/Tokyo").day(), date(2026, 12, 28));
        assert_eq!(At::in_zone(t, "America/New_York").day(), date(2026, 12, 27));
    }
}
