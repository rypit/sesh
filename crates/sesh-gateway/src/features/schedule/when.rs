//! When a schedule runs (specs/108 FR-043, FR-048, FR-049; research R8):
//! a systemd calendar line, such as `Mon..Fri 07:00`, read in the time
//! zone its file names. This is the one module that reaches the
//! `oncalendar` crate (the component map); it adds what a schedule needs
//! of a line: its next times, whether they come too close together, and
//! the words a card says for the common shapes.
//!
//! Times are seconds since 1970. A line names clock times, and the clock
//! is the zone's: a time that doesn't exist on a day the clocks go
//! forward doesn't run that day, and one that comes twice runs once, as
//! systemd does it.

use crate::core::cards::model::words::Slot;
use crate::core::declare::Words;
use jiff::tz::TimeZone;
use oncalendar::CalendarEvent;

/// The longest line taken.
pub const MAX_LINE: usize = 120;

/// How many of a line's next times the shortest gap is checked on.
const GAP_CHECKED: usize = 8;

const NOT_A_LINE: Words = Words::new(
    "when must be a systemd calendar line, like Mon..Fri 07:00, *:0/30 or 2026-12-24 09:00; nothing was changed.",
);
const NAMES_A_ZONE: Words = Words::new(
    "when names no time zone of its own: times are in your owner's; nothing was changed.",
);
pub const NEVER: Words =
    Words::new("when names no time still to come; nothing was changed.");

fn too_often(min: u32) -> Words {
    Words::fill(
        "when comes more often than every {} minutes, the shortest a schedule may run; nothing was changed.",
        vec![Slot::Num(i64::from(min))],
    )
}

/// A calendar line, read.
#[derive(Debug, Clone, PartialEq)]
pub struct When {
    event: CalendarEvent,
}

impl When {
    /// Reads a line. One that isn't a calendar line, or that names a
    /// time zone of its own, is refused in fixed words (never the line).
    pub fn parse(line: &str) -> Result<When, Words> {
        let line = line.trim();
        if line.is_empty() || line.len() > MAX_LINE || line.contains(['\n', '\r']) {
            return Err(NOT_A_LINE);
        }
        let event: CalendarEvent = line.parse().map_err(|_| NOT_A_LINE)?;
        let w = When { event };
        // The normalised form ends with the zone, if the line named one:
        // the only part after the first that starts with a letter.
        if w.line()
            .split(' ')
            .skip(1)
            .any(|p| p.starts_with(|c: char| c.is_ascii_alphabetic()))
        {
            return Err(NAMES_A_ZONE);
        }
        Ok(w)
    }

    /// The line as systemd writes it: `Mon..Fri *-*-* 07:00:00`.
    pub fn line(&self) -> String {
        self.event.to_string()
    }

    /// Up to `n` times strictly after `from`, in `tz`.
    pub fn upcoming(&self, from: i64, tz: &TimeZone, n: usize) -> Vec<i64> {
        let Ok(after) = jiff::Timestamp::from_second(from) else {
            return vec![];
        };
        match self.event.upcoming(after, tz) {
            Ok(it) => it.take(n).map(|t| t.as_second()).collect(),
            Err(_) => vec![],
        }
    }

    /// The first time strictly after `from`, if there is one.
    pub fn next_after(&self, from: i64, tz: &TimeZone) -> Option<i64> {
        self.upcoming(from, tz, 1).first().copied()
    }

    /// Checked as a schedule's: it has a time still to come, and its
    /// next times are at least `min_minutes` apart.
    pub fn checked(&self, from: i64, tz: &TimeZone, min_minutes: u32) -> Result<(), Words> {
        let next = self.upcoming(from, tz, GAP_CHECKED);
        if next.is_empty() {
            return Err(NEVER);
        }
        let min = i64::from(min_minutes.max(1)) * 60;
        if next.windows(2).any(|w| w[1] - w[0] < min) {
            return Err(too_often(min_minutes.max(1)));
        }
        Ok(())
    }

    /// The line in words, for the common shapes ("Every weekday at
    /// 07:00", "Every 30 minutes"); any other is the line as systemd
    /// writes it. Made of the line's own parts and sesh's words: no text
    /// of anyone else's.
    pub fn words(&self) -> String {
        let line = self.line();
        said(&line).unwrap_or(line)
    }
}

const DAY_NAMES: [(&str, &str); 7] = [
    ("Mon", "Monday"),
    ("Tue", "Tuesday"),
    ("Wed", "Wednesday"),
    ("Thu", "Thursday"),
    ("Fri", "Friday"),
    ("Sat", "Saturday"),
    ("Sun", "Sunday"),
];

/// A whole number of at most two digits.
fn two(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// The days part in words: "Every day", "Every weekday", "Every Monday,
/// Wednesday".
fn days_said(days: Option<&str>) -> Option<String> {
    let Some(days) = days else {
        return Some("Every day".into());
    };
    let mut picked = [false; 7];
    for part in days.split(',') {
        let (a, b) = part.split_once("..").unwrap_or((part, part));
        let i = DAY_NAMES.iter().position(|d| d.0 == a)?;
        let j = DAY_NAMES.iter().position(|d| d.0 == b)?;
        if i > j {
            return None;
        }
        for p in &mut picked[i..=j] {
            *p = true;
        }
    }
    Some(match picked {
        [true, true, true, true, true, true, true] => "Every day".into(),
        [true, true, true, true, true, false, false] => "Every weekday".into(),
        _ => format!(
            "Every {}",
            DAY_NAMES
                .iter()
                .zip(picked)
                .filter(|(_, p)| *p)
                .map(|(d, _)| d.1)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    })
}

/// The words for a normalised line of a common shape.
fn said(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.split(' ').collect();
    let (days, date, time) = match parts.as_slice() {
        [date, time] => (None, *date, *time),
        [days, date, time] => (Some(*days), *date, *time),
        _ => return None,
    };
    let t: Vec<&str> = time.split(':').collect();
    let [h, m, "00"] = t.as_slice() else {
        return None;
    };
    // A date and a time, once.
    if days.is_none()
        && let Ok(d) = date.parse::<jiff::civil::Date>()
        && let (Some(h), Some(m)) = (two(h), two(m))
    {
        return Some(format!(
            "Once, on {} at {h:02}:{m:02}",
            d.strftime("%-d %B %Y")
        ));
    }
    if date != "*-*-*" {
        return None;
    }
    // A time of day, on some days.
    if let (Some(h), Some(m)) = (two(h), two(m)) {
        return Some(format!("{} at {h:02}:{m:02}", days_said(days)?));
    }
    if days.is_some() {
        return None;
    }
    // Every so many minutes, or hours.
    if *h == "*"
        && let Some(("00", n)) = m.split_once('/')
        && let Some(n) = two(n)
    {
        return Some(format!("Every {n} minutes"));
    }
    if *h == "*" && *m == "00" {
        return Some("Every hour".into());
    }
    if let Some(("00", n)) = h.split_once('/')
        && let Some(n) = two(n)
        && *m == "00"
    {
        return Some(format!("Every {n} hours"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    #[test]
    fn oncalendar_answers_as_systemd_analyze_does() {
        // T070, research R8: every recorded case, time for time, with
        // `-` where systemd says there is no further one.
        let fixtures = include_str!("when_fixtures.tsv");
        let mut cases = 0;
        for l in fixtures.lines().filter(|l| !l.starts_with('#')) {
            let cols: Vec<&str> = l.split('\t').collect();
            let (line, zone, base) = (cols[0], tz(cols[1]), cols[2].parse::<i64>().unwrap());
            let want = &cols[3..];
            let w = When::parse(line).unwrap_or_else(|_| panic!("{line} doesn't read"));
            let got = w.upcoming(base, &zone, want.len());
            let got: Vec<String> = (0..want.len())
                .map(|i| got.get(i).map_or("-".to_string(), |t| t.to_string()))
                .collect();
            assert_eq!(got, want, "{line} in {} after {base}", cols[1]);
            cases += 1;
        }
        assert!(cases >= 20, "{cases} cases");
    }

    #[test]
    fn today_s_triggers_have_calendar_lines() {
        // T070a, FR-043: what a schedule could say before (every so
        // many minutes, a time on some days) is a calendar line.
        let ny = tz("America/New_York");
        // 2026-12-22 18:10 in New York.
        let from = 1_797_981_000;
        for (line, gap, words) in [
            ("*:0/30", 1800, "Every 30 minutes"),
            ("hourly", 3600, "Every hour"),
            ("0/4:00", 4 * 3600, "Every 4 hours"),
            ("daily", 86_400, "Every day at 00:00"),
        ] {
            let w = When::parse(line).unwrap();
            let next = w.upcoming(from, &ny, 3);
            assert_eq!(next[1] - next[0], gap, "{line}");
            assert_eq!(next[2] - next[1], gap, "{line}");
            assert_eq!(w.words(), words, "{line}");
        }
        for (line, words) in [
            ("Mon..Fri 07:00", "Every weekday at 07:00"),
            ("mon,tue,wed,thu,fri 7:00", "Every weekday at 07:00"),
            ("Fri 07:30", "Every Friday at 07:30"),
            ("Sat,Sun 10:00", "Every Saturday, Sunday at 10:00"),
            ("*-*-* 21:30", "Every day at 21:30"),
            ("2026-12-24 09:00", "Once, on 24 December 2026 at 09:00"),
            // A shape with no words of its own is said as systemd
            // writes it.
            ("Mon *-*-1..7 09:00", "Mon *-*-01..07 09:00:00"),
            ("9..17/2:00", "*-*-* 09..17/2:00:00"),
        ] {
            assert_eq!(When::parse(line).unwrap().words(), words, "{line}");
        }
        // Weekdays at 07:00 are at 07:00 on both sides of a
        // daylight-saving change, once a day.
        let w = When::parse("Mon..Fri 07:00").unwrap();
        let local = |t: i64| {
            jiff::Timestamp::from_second(t)
                .unwrap()
                .to_zoned_datetime(ny.clone())
                .strftime("%a %H:%M")
                .to_string()
        };
        // From Friday 2026-03-06 12:00: Monday is after the change.
        let next = w.upcoming(1_772_816_400, &ny, 2);
        assert_eq!(local(next[0]), "Mon 07:00");
        assert_eq!(local(next[1]), "Tue 07:00");
    }

    #[test]
    fn a_line_that_doesnt_parse_is_refused_when_written() {
        // T070a, FR-043, FR-048: fixed words, never the line.
        for bad in [
            "",
            "every morning",
            "25:00",
            "Mon..Fri 07:00\nrun: skill x",
            "*/5 * * * *",
            &"1,".repeat(100),
        ] {
            let e = When::parse(bad).unwrap_err();
            assert_eq!(e.text(), NOT_A_LINE.text(), "{bad:?}");
        }
        // The time zone is the file's own line.
        for zoned in ["Mon..Fri 07:00 UTC", "daily Europe/Berlin"] {
            assert_eq!(
                When::parse(zoned).unwrap_err().text(),
                NAMES_A_ZONE.text(),
                "{zoned}"
            );
        }
        let ny = tz("America/New_York");
        let from = 1_797_981_000;
        // A time that never comes again, and times too close together.
        let past = When::parse("2020-01-01 09:00").unwrap();
        let checked = |w: &When, min| w.checked(from, &ny, min).map_err(|e| e.text());
        assert_eq!(checked(&past, 30), Err(NEVER.text()));
        for often in ["*:0/10", "minutely", "*:*:0/30", "*:0,5"] {
            let w = When::parse(often).unwrap();
            assert_eq!(checked(&w, 30), Err(too_often(30).text()), "{often}");
        }
        for fine in ["*:0/30", "hourly", "Mon..Fri 07:00", "2026-12-24 09:00"] {
            assert_eq!(checked(&When::parse(fine).unwrap(), 30), Ok(()), "{fine}");
        }
        // The operator's shorter interval lets a closer one through.
        assert_eq!(checked(&When::parse("*:0/10").unwrap(), 10), Ok(()));
    }

    #[test]
    fn a_one_off_has_one_time_and_then_none() {
        // US7: a reminder names a date and a time.
        let ny = tz("America/New_York");
        let w = When::parse("2026-12-24 09:00").unwrap();
        let next = w.upcoming(1_797_981_000, &ny, 3);
        assert_eq!(next.len(), 1);
        assert_eq!(w.next_after(next[0], &ny), None);
    }
}
