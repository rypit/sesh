//! When a schedule runs (ADR 0029): every so many minutes, at a time of
//! day on some days, or when a watched page changes. It never changes
//! after the person approved it. Times are seconds since 1970; a time of
//! day is local to the household's time zone, so a 07:00 schedule runs at
//! 07:00 on both sides of a daylight-saving change, once a day.

use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sesh_gateway_core::declare::Words;

// A day of the week, as an agent names it. (No doc comment: it would be
// listed with the tool on every turn.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Day {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

const DAYS: [(Day, Weekday, &str, &str); 7] = [
    (Day::Mon, Weekday::Monday, "mon", "Monday"),
    (Day::Tue, Weekday::Tuesday, "tue", "Tuesday"),
    (Day::Wed, Weekday::Wednesday, "wed", "Wednesday"),
    (Day::Thu, Weekday::Thursday, "thu", "Thursday"),
    (Day::Fri, Weekday::Friday, "fri", "Friday"),
    (Day::Sat, Weekday::Saturday, "sat", "Saturday"),
    (Day::Sun, Weekday::Sunday, "sun", "Sunday"),
];

/// The longest interval: a week.
pub const MAX_MINUTES: u32 = 7 * 24 * 60;

/// When a schedule runs.
#[derive(Debug, Clone, PartialEq)]
pub enum Trigger {
    /// Every `minutes`.
    Every { minutes: u32 },
    /// At `hour:minute` local time, on `days` (never empty, in week order).
    At {
        hour: i8,
        minute: i8,
        days: Vec<Weekday>,
    },
    /// A watched page, checked every `minutes`.
    Watch { url: String, minutes: u32 },
}

/// A trigger as an agent proposes it: one of three shapes of these
/// fields, which [`Trigger::of`] reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked<'a> {
    pub every_minutes: Option<u32>,
    pub at: Option<&'a str>,
    pub days: Option<&'a [Day]>,
    pub watch: Option<&'a str>,
}

/// Why a trigger was refused: fixed words that name the shape, never a
/// value.
pub const SHAPES: Words = Words::new(
    "A schedule runs on every_minutes alone, at (with days, or every day), or watch with every_minutes; nothing was proposed.",
);
const BAD_AT: Words = Words::new("at must be a time like 07:00; nothing was proposed.");
const NO_DAYS: Words = Words::new(
    "days must name at least one day, or be left out for every day; nothing was proposed.",
);
const TOO_LONG: Words =
    Words::new("every_minutes must be at most a week (10080); nothing was proposed.");

fn too_short(min: u32) -> Words {
    Words::fill(
        "every_minutes must be at least {}; nothing was proposed.",
        vec![sesh_gateway_core::cards::model::words::Slot::Num(
            i64::from(min),
        )],
    )
}

impl Trigger {
    /// Reads a trigger as an agent proposed it: exactly one of the three
    /// shapes; `min_minutes` is the operator's shortest interval.
    pub fn of(a: Asked<'_>, min_minutes: u32) -> Result<Trigger, Words> {
        let minutes = |n: u32| {
            if n > MAX_MINUTES {
                Err(TOO_LONG)
            } else if n < min_minutes.max(1) {
                Err(too_short(min_minutes.max(1)))
            } else {
                Ok(n)
            }
        };
        match (a.every_minutes, a.at, a.watch) {
            (Some(n), None, None) if a.days.is_none() => Ok(Trigger::Every {
                minutes: minutes(n)?,
            }),
            (Some(n), None, Some(url)) if a.days.is_none() => Ok(Trigger::Watch {
                url: url.trim().to_string(),
                minutes: minutes(n)?,
            }),
            (None, Some(at), None) => {
                let (hour, minute) = clock(at).ok_or(BAD_AT)?;
                let mut days = vec![];
                match a.days {
                    // No days means every day.
                    None => days.extend(DAYS.iter().map(|d| d.1)),
                    Some([]) => return Err(NO_DAYS),
                    Some(list) => {
                        for d in list {
                            let w = DAYS.iter().find(|x| x.0 == *d).map(|x| x.1);
                            if let Some(w) = w
                                && !days.contains(&w)
                            {
                                days.push(w);
                            }
                        }
                    }
                }
                days.sort_by_key(|d| d.to_monday_zero_offset());
                Ok(Trigger::At { hour, minute, days })
            }
            _ => Err(SHAPES),
        }
    }

    /// The stored form, which [`Trigger::stored`] reads back.
    pub fn to_json(&self) -> Value {
        match self {
            Trigger::Every { minutes } => json!({"every_minutes": minutes}),
            Trigger::Watch { url, minutes } => json!({"watch": url, "every_minutes": minutes}),
            Trigger::At { hour, minute, days } => json!({
                "at": format!("{hour:02}:{minute:02}"),
                "days": days
                    .iter()
                    .filter_map(|d| DAYS.iter().find(|x| x.1 == *d).map(|x| x.2))
                    .collect::<Vec<_>>(),
            }),
        }
    }

    /// A stored trigger (checked when it was approved; the minimum is the
    /// shortest there is).
    pub fn stored(v: &Value) -> Option<Trigger> {
        let days: Option<Vec<Day>> = v
            .get("days")
            .and_then(|d| serde_json::from_value(d.clone()).ok());
        Trigger::of(
            Asked {
                every_minutes: v
                    .get("every_minutes")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok()),
                at: v.get("at").and_then(Value::as_str),
                days: days.as_deref(),
                watch: v.get("watch").and_then(Value::as_str),
            },
            1,
        )
        .ok()
    }

    /// The watched page's address, if it watches one.
    pub fn watched(&self) -> Option<&str> {
        match self {
            Trigger::Watch { url, .. } => Some(url),
            _ => None,
        }
    }

    /// The trigger in words, for the person: "every weekday at 07:00". A
    /// watched page is not named.
    pub fn words(&self) -> String {
        fn every(n: u32) -> String {
            match n {
                60 => "every hour".into(),
                1440 => "every day".into(),
                n if n % 1440 == 0 => format!("every {} days", n / 1440),
                n if n % 60 == 0 => format!("every {} hours", n / 60),
                n => format!("every {n} minutes"),
            }
        }
        match self {
            Trigger::Every { minutes } => every(*minutes),
            Trigger::Watch { minutes, .. } => {
                format!(
                    "checks a page {}, and runs when it changes",
                    every(*minutes)
                )
            }
            Trigger::At { hour, minute, days } => {
                let week = [
                    Weekday::Monday,
                    Weekday::Tuesday,
                    Weekday::Wednesday,
                    Weekday::Thursday,
                    Weekday::Friday,
                ];
                let which = if days.len() == 7 {
                    "every day".to_string()
                } else if days.as_slice() == week {
                    "every weekday".to_string()
                } else {
                    let names: Vec<&str> = days
                        .iter()
                        .filter_map(|d| DAYS.iter().find(|x| x.1 == *d).map(|x| x.3))
                        .collect();
                    format!("every {}", names.join(", "))
                };
                format!("{which} at {hour:02}:{minute:02}")
            }
        }
    }

    /// The first time this is due strictly after `from`.
    pub fn next_after(&self, from: i64, tz: &TimeZone) -> i64 {
        match self {
            Trigger::Every { minutes } | Trigger::Watch { minutes, .. } => {
                from + i64::from(*minutes) * 60
            }
            Trigger::At { hour, minute, days } => {
                let start = jiff::Timestamp::from_second(from)
                    .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
                    .to_zoned_datetime(tz.clone());
                let mut date = start.date();
                // Today, then the next seven days: one of them is a chosen
                // day whose time is still ahead.
                for _ in 0..9 {
                    if days.contains(&date.weekday()) {
                        // A time the clocks skip is taken as the time just
                        // after the gap, and a repeated one as its first
                        // pass, so the day still has exactly one run.
                        if let Ok(z) = date.at(*hour, *minute, 0, 0).to_zoned_datetime(tz.clone()) {
                            let at = z.timestamp().as_second();
                            if at > from {
                                return at;
                            }
                        }
                    }
                    match date.tomorrow() {
                        Ok(d) => date = d,
                        Err(_) => break,
                    }
                }
                // Unreachable for any real date; a day on is a safe answer.
                from + 86_400
            }
        }
    }
}

/// `HH:MM` as hour and minute.
pub fn clock(s: &str) -> Option<(i8, i8)> {
    let (h, m) = s
        .split_once(':')
        .filter(|(h, m)| h.len() == 2 && m.len() == 2)?;
    let (h, m) = (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

/// After a run or check that was due at `due` and looked at `now`: when
/// the schedule is next due. Missed times are not made up one by one:
/// the next time is counted from now.
pub fn following(trigger: &Trigger, due: i64, now: i64, tz: &TimeZone) -> i64 {
    trigger.next_after(due.max(now), tz)
}

/// The end of a local date (`2026-12-31`) in `tz`, if it is one.
pub fn end_of_day(date: &str, tz: &TimeZone) -> Option<i64> {
    date.parse::<jiff::civil::Date>()
        .ok()?
        .at(23, 59, 59, 0)
        .to_zoned_datetime(tz.clone())
        .ok()
        .map(|z| z.timestamp().as_second())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oslo() -> TimeZone {
        TimeZone::get("Europe/Oslo").unwrap()
    }

    /// Seconds since 1970 for a local time in `tz`.
    fn at(tz: &TimeZone, y: i16, mo: i8, d: i8, h: i8, mi: i8) -> i64 {
        jiff::civil::date(y, mo, d)
            .at(h, mi, 0, 0)
            .to_zoned_datetime(tz.clone())
            .unwrap()
            .timestamp()
            .as_second()
    }

    fn local(tz: &TimeZone, t: i64) -> String {
        jiff::Timestamp::from_second(t)
            .unwrap()
            .to_zoned_datetime(tz.clone())
            .strftime("%a %Y-%m-%d %H:%M")
            .to_string()
    }

    fn every(n: u32) -> Asked<'static> {
        Asked {
            every_minutes: Some(n),
            ..Asked::default()
        }
    }

    fn daily(at: &str) -> Trigger {
        Trigger::of(
            Asked {
                at: Some(at),
                ..Asked::default()
            },
            30,
        )
        .unwrap()
    }

    #[test]
    fn the_three_kinds_read_store_and_read_back() {
        // L-RUN-044
        let weekdays = [Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri];
        for (asked, stored) in [
            (every(240), json!({"every_minutes": 240})),
            (
                Asked {
                    at: Some("07:00"),
                    days: Some(&weekdays),
                    ..Asked::default()
                },
                json!({"at": "07:00", "days": ["mon", "tue", "wed", "thu", "fri"]}),
            ),
            (
                Asked {
                    every_minutes: Some(30),
                    watch: Some("https://parcels.example/track/1"),
                    ..Asked::default()
                },
                json!({"watch": "https://parcels.example/track/1", "every_minutes": 30}),
            ),
        ] {
            let t = Trigger::of(asked, 30).unwrap();
            assert_eq!(t.to_json(), stored);
            assert_eq!(Trigger::stored(&t.to_json()), Some(t));
        }
        // No days means every day; days come back in week order, once each.
        assert!(matches!(daily("21:30"), Trigger::At { days, .. } if days.len() == 7));
        let t = Trigger::of(
            Asked {
                at: Some("07:00"),
                days: Some(&[Day::Fri, Day::Mon, Day::Fri]),
                ..Asked::default()
            },
            30,
        )
        .unwrap();
        assert_eq!(t.to_json()["days"], json!(["mon", "fri"]));
    }

    #[test]
    fn anything_else_is_refused_without_echoing_it() {
        // L-RUN-044
        let secret = "rm -rf secret-looking";
        for bad in [
            Asked::default(),
            every(29),
            every(0),
            every(10_081),
            Asked {
                at: Some("7:00"),
                ..Asked::default()
            },
            Asked {
                at: Some("24:00"),
                ..Asked::default()
            },
            Asked {
                at: Some("07:60"),
                ..Asked::default()
            },
            Asked {
                at: Some(secret),
                ..Asked::default()
            },
            Asked {
                at: Some("07:00"),
                days: Some(&[]),
                ..Asked::default()
            },
            Asked {
                at: Some("07:00"),
                every_minutes: Some(60),
                ..Asked::default()
            },
            Asked {
                watch: Some(secret),
                ..Asked::default()
            },
            Asked {
                every_minutes: Some(60),
                days: Some(&[Day::Mon]),
                ..Asked::default()
            },
        ] {
            let e = Trigger::of(bad, 30).unwrap_err().text();
            assert!(!e.contains("secret") && !e.contains("rm -rf"), "{e}");
        }
        // The minimum is the operator's setting.
        assert!(Trigger::of(every(29), 5).is_ok());
        assert!(
            Trigger::of(every(29), 30)
                .unwrap_err()
                .text()
                .contains("at least 30")
        );
        assert_eq!(Trigger::stored(&json!({"run": "rm -rf"})), None);
    }

    #[test]
    fn the_trigger_reads_in_words() {
        let w = |a| Trigger::of(a, 30).unwrap().words();
        assert_eq!(w(every(240)), "every 4 hours");
        assert_eq!(w(every(60)), "every hour");
        assert_eq!(w(every(45)), "every 45 minutes");
        assert_eq!(w(every(1440)), "every day");
        assert_eq!(w(every(2880)), "every 2 days");
        assert_eq!(daily("07:00").words(), "every day at 07:00");
        assert_eq!(
            w(Asked {
                at: Some("07:00"),
                days: Some(&[Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri]),
                ..Asked::default()
            }),
            "every weekday at 07:00"
        );
        assert_eq!(
            w(Asked {
                at: Some("18:05"),
                days: Some(&[Day::Sat, Day::Mon]),
                ..Asked::default()
            }),
            "every Monday, Saturday at 18:05"
        );
        let watch = w(Asked {
            every_minutes: Some(240),
            watch: Some("https://parcels.example/t/SECRET"),
            ..Asked::default()
        });
        assert_eq!(
            watch,
            "checks a page every 4 hours, and runs when it changes"
        );
    }

    #[test]
    fn next_run_times_follow_the_trigger_in_local_time() {
        // L-RUN-046
        let tz = oslo();
        let t = Trigger::of(every(240), 30).unwrap();
        assert_eq!(
            t.next_after(1_000_000, &TimeZone::UTC),
            1_000_000 + 4 * 3600
        );
        let t = Trigger::of(
            Asked {
                at: Some("07:00"),
                days: Some(&[Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri]),
                ..Asked::default()
            },
            30,
        )
        .unwrap();
        // Tuesday 1 December 2026, 06:00: due the same morning.
        let n = t.next_after(at(&tz, 2026, 12, 1, 6, 0), &tz);
        assert_eq!(local(&tz, n), "Tue 2026-12-01 07:00");
        // At 07:00 exactly it is the next day's (strictly after).
        assert_eq!(local(&tz, t.next_after(n, &tz)), "Wed 2026-12-02 07:00");
        // Friday morning's run is followed by Monday's.
        let n = t.next_after(at(&tz, 2026, 12, 4, 7, 0), &tz);
        assert_eq!(local(&tz, n), "Mon 2026-12-07 07:00");
    }

    #[test]
    fn daylight_saving_keeps_the_local_time_and_one_run_a_day() {
        // L-RUN-046
        let tz = oslo();
        let t = daily("07:00");
        let sat = at(&tz, 2026, 3, 28, 7, 0);
        let sun = t.next_after(sat, &tz);
        assert_eq!(local(&tz, sun), "Sun 2026-03-29 07:00");
        assert_eq!(sun - sat, 23 * 3600);
        let sat = at(&tz, 2026, 10, 24, 7, 0);
        let sun = t.next_after(sat, &tz);
        assert_eq!(local(&tz, sun), "Sun 2026-10-25 07:00");
        assert_eq!(sun - sat, 25 * 3600);
        // A time the clocks skip still runs once that day, after the gap.
        let skipped = daily("02:30");
        let night = skipped.next_after(at(&tz, 2026, 3, 28, 2, 30), &tz);
        assert_eq!(local(&tz, night), "Sun 2026-03-29 03:30");
        assert_eq!(
            local(&tz, skipped.next_after(night, &tz)),
            "Mon 2026-03-30 02:30"
        );
        // A time that happens twice runs once.
        let first = skipped.next_after(at(&tz, 2026, 10, 24, 2, 30), &tz);
        assert_eq!(local(&tz, first), "Sun 2026-10-25 02:30");
        let next = skipped.next_after(first, &tz);
        assert_eq!(next - first, 25 * 3600, "the repeated hour ran once");
    }

    #[test]
    fn missed_times_are_not_made_up_one_by_one() {
        // L-RUN-046
        let tz = oslo();
        let d = daily("07:00");
        let due = at(&tz, 2026, 11, 30, 7, 0);
        let now = at(&tz, 2026, 12, 3, 10, 0);
        assert_eq!(
            local(&tz, following(&d, due, now, &tz)),
            "Fri 2026-12-04 07:00"
        );
        let hourly = Trigger::of(every(60), 30).unwrap();
        assert_eq!(following(&hourly, due, now, &tz), now + 3600);
        // On time: counted from the due time, so an interval doesn't drift.
        assert_eq!(following(&hourly, due, due, &tz), due + 3600);
        assert_eq!(
            end_of_day("2026-12-31", &TimeZone::UTC),
            Some(at(&TimeZone::UTC, 2026, 12, 31, 23, 59) + 59)
        );
        assert_eq!(end_of_day("31.12.2026", &TimeZone::UTC), None);
    }
}
