//! When a schedule runs (specs/119 FR-022, research R9): one to six
//! systemd calendar lines, such as `Mon..Fri 07:00`, each its own
//! `when:` in the schedule's file, read in the time zone the file names.
//! This is the one module that reaches the `oncalendar` crate (the
//! component map); it adds what a schedule needs of its lines: their next
//! times taken together (a time two lines both name comes once), whether
//! those come too close together, and the words a card says for the
//! common shapes.
//!
//! Times are seconds since 1970. A line names clock times, and the clock
//! is the zone's: a time that doesn't exist on a day the clocks go
//! forward doesn't run that day, and one that comes twice runs once, as
//! systemd does it.

use jiff::tz::TimeZone;
use oncalendar::CalendarEvent;
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::declare::Words;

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
pub const NEVER: Words = Words::new("when names no time still to come; nothing was changed.");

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
        let found: Vec<i64> = match self.event.upcoming(after, tz) {
            Ok(it) => it.take(n).map(|t| t.as_second()).collect(),
            Err(_) => vec![],
        };
        if !found.is_empty() {
            return found;
        }
        // A one-off whose clock time the zone skips that day runs at the
        // first moment after the gap (specs/124 FR-041); a repeating line
        // keeps systemd's rule and skips it.
        match self.moved(tz) {
            Some(t) if t > from => vec![t],
            _ => vec![],
        }
    }

    /// A one-off's time when its clock time never happens in `tz` (the
    /// hour skipped when clocks go forward): the first moment after the
    /// gap. `None` for a repeating line, or one whose time happens.
    pub fn moved(&self, tz: &TimeZone) -> Option<i64> {
        let line = self.line();
        let mut parts = line.split(' ');
        let (date, time) = (parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let date = date.parse::<jiff::civil::Date>().ok()?;
        let time = time.parse::<jiff::civil::Time>().ok()?;
        let (at, moved) = sesh_core::time::At::from_wall(date.to_datetime(time), tz.iana_name()?)?;
        moved.then_some(at.secs())
    }

    /// The first time strictly after `from`, if there is one.
    #[cfg(test)]
    pub fn next_after(&self, from: i64, tz: &TimeZone) -> Option<i64> {
        self.upcoming(from, tz, 1).first().copied()
    }

    /// Checked as a schedule's: it has a time still to come, and its
    /// next times are at least `min_minutes` apart.
    #[cfg(test)]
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

/// The most `when:` lines a schedule has.
pub const MAX_LINES: usize = 6;

const LINES: Words =
    Words::new("when takes one to six lines, each a calendar line; nothing was changed.");

/// A schedule's lines, read: one to [`MAX_LINES`].
#[derive(Debug, Clone, PartialEq)]
pub struct Whens {
    lines: Vec<When>,
}

impl Whens {
    /// Reads each line; any that doesn't read, or the wrong number of
    /// them, is refused in fixed words.
    pub fn parse<S: AsRef<str>>(lines: &[S]) -> Result<Whens, Words> {
        if lines.is_empty() || lines.len() > MAX_LINES {
            return Err(LINES);
        }
        let lines = lines
            .iter()
            .map(|l| When::parse(l.as_ref()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Whens { lines })
    }

    /// Each line as systemd writes it.
    #[cfg(test)]
    pub fn lines(&self) -> Vec<String> {
        self.lines.iter().map(When::line).collect()
    }

    /// Up to `n` times strictly after `from`, over all the lines, in
    /// order; a time two lines name comes once.
    pub fn upcoming(&self, from: i64, tz: &TimeZone, n: usize) -> Vec<i64> {
        let mut all: Vec<i64> = self
            .lines
            .iter()
            .flat_map(|w| w.upcoming(from, tz, n))
            .collect();
        all.sort_unstable();
        all.dedup();
        all.truncate(n);
        all
    }

    /// The first time strictly after `from`, if any line has one.
    pub fn next_after(&self, from: i64, tz: &TimeZone) -> Option<i64> {
        self.upcoming(from, tz, 1).first().copied()
    }

    /// Checked as a schedule's: some line has a time still to come, and
    /// the times of all the lines together are at least `min_minutes`
    /// apart.
    pub fn checked(&self, from: i64, tz: &TimeZone, min_minutes: u32) -> Result<(), Words> {
        let each: Vec<Vec<i64>> = self
            .lines
            .iter()
            .map(|w| w.upcoming(from, tz, GAP_CHECKED))
            .collect();
        if each.iter().all(Vec::is_empty) {
            return Err(NEVER);
        }
        // Up to the earliest last time a full line gave, every time of
        // every line is known: no gap there is missed.
        let known = each
            .iter()
            .filter(|t| t.len() == GAP_CHECKED)
            .filter_map(|t| t.last().copied())
            .min()
            .unwrap_or(i64::MAX);
        let mut all: Vec<i64> = each.into_iter().flatten().filter(|t| *t <= known).collect();
        all.sort_unstable();
        let min = i64::from(min_minutes.max(1)) * 60;
        // Two lines naming one time is one time, not a gap of nothing.
        all.dedup();
        if all.windows(2).any(|w| w[1] - w[0] < min) {
            return Err(too_often(min_minutes.max(1)));
        }
        Ok(())
    }

    /// The lines in words, one after another.
    pub fn words(&self) -> String {
        let mut out = String::new();
        for (i, w) in self.lines.iter().enumerate() {
            let said = w.words();
            if i == 0 {
                out.push_str(&said);
            } else {
                out.push_str("; ");
                let mut c = said.chars();
                if let Some(f) = c.next() {
                    out.extend(f.to_lowercase());
                    out.push_str(c.as_str());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    #[test]
    fn oncalendar_answers_as_systemd_analyze_does() {
        // T038, research R9: every recorded case, time for time, with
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
        // T038, FR-043: what a schedule could say before (every so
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
        // T038, FR-043, FR-048: fixed words, never the line.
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
    fn a_one_off_in_the_skipped_hour_runs_after_it_and_a_daily_one_skips() {
        // specs/124 FR-041: 8 March 2026, 02:30 never happens in New York.
        let ny = tz("America/New_York");
        let w = When::parse("2026-03-08 02:30").unwrap();
        let from = 1_772_900_000; // 7 March 2026
        let next = w.upcoming(from, &ny, 3);
        assert_eq!(next.len(), 1);
        let at = sesh_core::time::At::in_zone(next[0], "America/New_York");
        assert_eq!(
            at.wall().strftime("%Y-%m-%d %H:%M").to_string(),
            "2026-03-08 03:00"
        );
        assert_eq!(w.moved(&ny), Some(next[0]));
        // An ordinary one-off isn't moved; a daily line skips that day.
        assert_eq!(When::parse("2026-03-08 04:30").unwrap().moved(&ny), None);
        let daily = When::parse("02:30").unwrap();
        assert_eq!(daily.moved(&ny), None);
        let days: Vec<String> = daily
            .upcoming(from, &ny, 3)
            .iter()
            .map(|t| {
                sesh_core::time::At::in_zone(*t, "America/New_York")
                    .day()
                    .to_string()
            })
            .collect();
        assert!(!days.contains(&"2026-03-08".to_string()), "{days:?}");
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

    #[test]
    fn several_lines_are_one_schedule_whose_times_come_together() {
        // T038, FR-022: 5:30, 9:45, noon, 3 PM and 6:12 PM as four lines;
        // a time two lines both name comes once.
        let ny = tz("America/New_York");
        let from = 1_797_981_000; // 2026-12-22 18:10 in New York
        let w = Whens::parse(&["05:30", "09:45", "12,15:00", "18:12"]).unwrap();
        let local = |t: i64| {
            jiff::Timestamp::from_second(t)
                .unwrap()
                .to_zoned_datetime(ny.clone())
                .strftime("%a %H:%M")
                .to_string()
        };
        let next: Vec<String> = w.upcoming(from, &ny, 6).into_iter().map(local).collect();
        assert_eq!(
            next,
            [
                "Tue 18:12",
                "Wed 05:30",
                "Wed 09:45",
                "Wed 12:00",
                "Wed 15:00",
                "Wed 18:12"
            ]
        );
        assert!(w.checked(from, &ny, 30).is_ok());
        let twice = Whens::parse(&["12:00", "12,15:00"]).unwrap();
        let t = twice.upcoming(from, &ny, 3);
        assert_eq!(t.len(), 3);
        assert!(t.windows(2).all(|p| p[1] - p[0] >= 3 * 3600), "{t:?}");
        assert!(twice.checked(from, &ny, 30).is_ok());
        // Several times of a day in one line are the same schedule.
        let one = Whens::parse(&["*-*-* 08,12,16,20:00"]).unwrap();
        assert_eq!(one.upcoming(from, &ny, 4).len(), 4);
        assert_eq!(one.words(), "*-*-* 08,12,16,20:00:00");
        // Two lines too close together are refused over both.
        let close = Whens::parse(&["09:00", "09:10"]).unwrap();
        assert_eq!(
            close.checked(from, &ny, 30).map_err(|e| e.text()),
            Err(too_often(30).text())
        );
        // The words say each line in turn.
        assert_eq!(
            Whens::parse(&["Mon..Fri 07:00", "Sat 10:00"])
                .unwrap()
                .words(),
            "Every weekday at 07:00; every Saturday at 10:00"
        );
    }

    #[test]
    fn one_to_six_lines_and_never_a_line_repeated_in_a_refusal() {
        // T038: a seventh line is refused; a bad line among good ones is
        // refused in fixed words, never itself.
        let seven = [
            "01:00", "02:00", "03:00", "04:00", "05:00", "06:00", "07:00",
        ];
        assert_eq!(Whens::parse(&seven).unwrap_err().text(), LINES.text());
        assert_eq!(
            Whens::parse(&seven[..6]).map(|w| w.lines().len()).ok(),
            Some(6)
        );
        let none: [&str; 0] = [];
        assert_eq!(Whens::parse(&none).unwrap_err().text(), LINES.text());
        let e = Whens::parse(&["07:00", "steal the keys"]).unwrap_err();
        assert!(!e.text().contains("steal"), "{}", e.text());
        // Lines none of which come again.
        let ny = tz("America/New_York");
        let past = Whens::parse(&["2020-01-01 09:00", "2021-01-01 09:00"]).unwrap();
        assert_eq!(
            past.checked(1_797_981_000, &ny, 30).map_err(|e| e.text()),
            Err(NEVER.text())
        );
    }
}
