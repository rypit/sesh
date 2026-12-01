//! Schedules (specs/022, ADR 0029): standing requests a person approved,
//! which the gateway alone starts. This file holds a schedule's trigger
//! and when it is next due (research R8); the store is in `store.rs`.
//!
//! Times are seconds since 1970. Times of day are local to the
//! household's time zone, so a 07:00 schedule runs at 07:00 on both sides
//! of a daylight-saving change, once a day.

use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

pub mod keys;
pub mod store;

/// The clock the scheduler reads, so tests can move it.
pub trait Clock: Send + Sync {
    fn now(&self) -> u64;
}

/// The machine's clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        crate::approvals::now()
    }
}

const DAYS: [(&str, Weekday, &str); 7] = [
    ("mon", Weekday::Monday, "Monday"),
    ("tue", Weekday::Tuesday, "Tuesday"),
    ("wed", Weekday::Wednesday, "Wednesday"),
    ("thu", Weekday::Thursday, "Thursday"),
    ("fri", Weekday::Friday, "Friday"),
    ("sat", Weekday::Saturday, "Saturday"),
    ("sun", Weekday::Sunday, "Sunday"),
];

/// When a schedule runs (data-model.md, Trigger). It never changes after
/// approval.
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

/// The longest interval: a week.
const MAX_MINUTES: u32 = 7 * 24 * 60;

impl Trigger {
    /// Reads a trigger as an agent proposed it or as it is stored. The
    /// error is for the agent: it names the shape, never a value.
    pub fn parse(v: &Value, min_minutes: u32) -> Result<Trigger, String> {
        let Some(o) = v.as_object() else {
            return Err("trigger must be an object".into());
        };
        let known = ["every_minutes", "at", "days", "watch"];
        if let Some(k) = o.keys().find(|k| !known.contains(&k.as_str())) {
            return Err(format!(
                "trigger has an unknown field ({} characters)",
                k.len()
            ));
        }
        let minutes = |v: &Value| -> Result<u32, String> {
            let n = v
                .as_u64()
                .filter(|n| *n <= MAX_MINUTES as u64)
                .ok_or("every_minutes must be a whole number of minutes, at most a week")?
                as u32;
            if n < min_minutes {
                return Err(format!("every_minutes must be at least {min_minutes}"));
            }
            Ok(n)
        };
        match (o.get("every_minutes"), o.get("at"), o.get("watch")) {
            (Some(n), None, None) if o.len() == 1 => Ok(Trigger::Every {
                minutes: minutes(n)?,
            }),
            (Some(n), None, Some(Value::String(url))) if o.len() == 2 => Ok(Trigger::Watch {
                url: url.clone(),
                minutes: minutes(n)?,
            }),
            (None, Some(Value::String(at)), None) => {
                let (h, m) = at
                    .split_once(':')
                    .filter(|(h, m)| h.len() == 2 && m.len() == 2)
                    .and_then(|(h, m)| Some((h.parse::<i8>().ok()?, m.parse::<i8>().ok()?)))
                    .filter(|(h, m)| (0..24).contains(h) && (0..60).contains(m))
                    .ok_or("at must be a time like \"07:00\"")?;
                let mut days = vec![];
                match o.get("days") {
                    // No days means every day.
                    None => days.extend(DAYS.iter().map(|d| d.1)),
                    Some(Value::Array(a)) if !a.is_empty() => {
                        for d in a {
                            let day = d
                                .as_str()
                                .and_then(|s| DAYS.iter().find(|x| x.0 == s))
                                .ok_or("days must be from mon, tue, wed, thu, fri, sat, sun")?;
                            if !days.contains(&day.1) {
                                days.push(day.1);
                            }
                        }
                    }
                    _ => return Err("days must be a list with at least one day".into()),
                }
                days.sort_by_key(|d| d.to_monday_zero_offset());
                Ok(Trigger::At {
                    hour: h,
                    minute: m,
                    days,
                })
            }
            _ => {
                Err("trigger must be {every_minutes}, {at, days} or {watch, every_minutes}".into())
            }
        }
    }

    /// The stored form, which [`Trigger::parse`] reads back.
    pub fn to_json(&self) -> Value {
        match self {
            Trigger::Every { minutes } => json!({"every_minutes": minutes}),
            Trigger::Watch { url, minutes } => json!({"watch": url, "every_minutes": minutes}),
            Trigger::At { hour, minute, days } => json!({
                "at": format!("{hour:02}:{minute:02}"),
                "days": days.iter().map(|d| DAYS.iter().find(|x| x.1 == *d).unwrap().0).collect::<Vec<_>>(),
            }),
        }
    }

    /// The trigger in words, for the approval request the gateway writes
    /// (contracts/connector.md). A watched page is named by its host only
    /// here; the request shows the address in its own field.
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
                    "checks the page {}, and runs when it changes",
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
                        .map(|d| DAYS.iter().find(|x| x.1 == *d).unwrap().2)
                        .collect();
                    format!("every {}", names.join(", "))
                };
                format!("{which} at {hour:02}:{minute:02}")
            }
        }
    }

    /// The first time this is due strictly after `from`.
    pub fn next_after(&self, from: u64, tz: &TimeZone) -> u64 {
        match self {
            Trigger::Every { minutes } | Trigger::Watch { minutes, .. } => {
                from + *minutes as u64 * 60
            }
            Trigger::At { hour, minute, days } => {
                let start = jiff::Timestamp::from_second(from as i64)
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
                            if at > from as i64 {
                                return at as u64;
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

/// The household's time zone: the setting, or UTC.
pub fn time_zone(setting: Option<&str>) -> TimeZone {
    setting
        .and_then(|z| TimeZone::get(z).ok())
        .unwrap_or(TimeZone::UTC)
}

/// After a run or check that was due at `due` and looked at `now`: when
/// the schedule is next due. Missed times are not made up one by one
/// (FR-016): the next time is counted from now.
pub fn following(trigger: &Trigger, due: u64, now: u64, tz: &TimeZone) -> u64 {
    trigger.next_after(due.max(now), tz)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oslo() -> TimeZone {
        TimeZone::get("Europe/Oslo").unwrap()
    }

    /// Seconds since 1970 for a local time in `tz`.
    fn at(tz: &TimeZone, y: i16, mo: i8, d: i8, h: i8, mi: i8) -> u64 {
        jiff::civil::date(y, mo, d)
            .at(h, mi, 0, 0)
            .to_zoned_datetime(tz.clone())
            .unwrap()
            .timestamp()
            .as_second() as u64
    }

    fn local(tz: &TimeZone, t: u64) -> String {
        jiff::Timestamp::from_second(t as i64)
            .unwrap()
            .to_zoned_datetime(tz.clone())
            .strftime("%a %Y-%m-%d %H:%M")
            .to_string()
    }

    fn parse(v: Value) -> Result<Trigger, String> {
        Trigger::parse(&v, 30)
    }

    #[test]
    fn the_three_kinds_parse_and_round_trip() {
        for v in [
            json!({"every_minutes": 240}),
            json!({"at": "07:00", "days": ["mon", "tue", "wed", "thu", "fri"]}),
            json!({"watch": "https://parcels.example/track/1", "every_minutes": 30}),
        ] {
            let t = parse(v.clone()).unwrap();
            assert_eq!(t.to_json(), v);
            assert_eq!(parse(t.to_json()).unwrap(), t);
        }
        // No days means every day; days come back in week order, once each.
        let t = parse(json!({"at": "21:30"})).unwrap();
        assert!(matches!(&t, Trigger::At { days, .. } if days.len() == 7));
        let t = parse(json!({"at": "07:00", "days": ["fri", "mon", "fri"]})).unwrap();
        assert_eq!(t.to_json()["days"], json!(["mon", "fri"]));
    }

    #[test]
    fn anything_else_is_refused_without_echoing_it() {
        for bad in [
            json!("every day"),
            json!({}),
            json!({"every_minutes": 29}),
            json!({"every_minutes": 0}),
            json!({"every_minutes": 10081}),
            json!({"every_minutes": 60.5}),
            json!({"every_minutes": "60"}),
            json!({"at": "7:00"}),
            json!({"at": "24:00"}),
            json!({"at": "07:60"}),
            json!({"at": "07:00", "days": []}),
            json!({"at": "07:00", "days": ["monday"]}),
            json!({"at": "07:00", "every_minutes": 60}),
            json!({"watch": "https://a.example"}),
            json!({"watch": 7, "every_minutes": 60}),
            json!({"every_minutes": 60, "run": "rm -rf"}),
            json!({"at": "07:00", "secret-looking-field": 1}),
        ] {
            let e = parse(bad.clone()).unwrap_err();
            assert!(
                !e.contains("secret-looking") && !e.contains("rm -rf"),
                "{e}"
            );
        }
        // The minimum is the operator's setting.
        assert!(Trigger::parse(&json!({"every_minutes": 29}), 5).is_ok());
        assert!(
            parse(json!({"every_minutes": 29}))
                .unwrap_err()
                .contains("at least 30")
        );
    }

    #[test]
    fn the_approval_reads_the_trigger_in_words() {
        let w = |v| parse(v).unwrap().words();
        assert_eq!(w(json!({"every_minutes": 240})), "every 4 hours");
        assert_eq!(w(json!({"every_minutes": 60})), "every hour");
        assert_eq!(w(json!({"every_minutes": 45})), "every 45 minutes");
        assert_eq!(w(json!({"every_minutes": 1440})), "every day");
        assert_eq!(w(json!({"every_minutes": 2880})), "every 2 days");
        assert_eq!(w(json!({"at": "07:00"})), "every day at 07:00");
        assert_eq!(
            w(json!({"at": "07:00", "days": ["mon", "tue", "wed", "thu", "fri"]})),
            "every weekday at 07:00"
        );
        assert_eq!(
            w(json!({"at": "18:05", "days": ["sat", "mon"]})),
            "every Monday, Saturday at 18:05"
        );
        let watch = w(json!({"watch": "https://parcels.example/t/SECRET", "every_minutes": 240}));
        assert_eq!(
            watch,
            "checks the page every 4 hours, and runs when it changes"
        );
    }

    #[test]
    fn an_interval_is_counted_from_the_last_time() {
        let t = parse(json!({"every_minutes": 240})).unwrap();
        assert_eq!(
            t.next_after(1_000_000, &TimeZone::UTC),
            1_000_000 + 4 * 3600
        );
        let w = parse(json!({"watch": "https://a.example", "every_minutes": 30})).unwrap();
        assert_eq!(w.next_after(500, &TimeZone::UTC), 500 + 1800);
    }

    #[test]
    fn a_time_of_day_runs_on_its_days_in_local_time() {
        let tz = oslo();
        let t = parse(json!({"at": "07:00", "days": ["mon", "tue", "wed", "thu", "fri"]})).unwrap();
        // Tuesday 1 December 2026, 06:00: due the same morning.
        let n = t.next_after(at(&tz, 2026, 12, 1, 6, 0), &tz);
        assert_eq!(local(&tz, n), "Tue 2026-12-01 07:00");
        // At 07:00 exactly it is the next day's (strictly after).
        let n = t.next_after(n, &tz);
        assert_eq!(local(&tz, n), "Wed 2026-12-02 07:00");
        // Friday morning's run is followed by Monday's.
        let n = t.next_after(at(&tz, 2026, 12, 4, 7, 0), &tz);
        assert_eq!(local(&tz, n), "Mon 2026-12-07 07:00");
        // A single day a week.
        let s = parse(json!({"at": "18:05", "days": ["sat"]})).unwrap();
        let n = s.next_after(at(&tz, 2026, 12, 5, 18, 5), &tz);
        assert_eq!(local(&tz, n), "Sat 2026-12-12 18:05");
        // Unset time zone: UTC.
        let n = t.next_after(at(&TimeZone::UTC, 2026, 12, 1, 6, 0), &time_zone(None));
        assert_eq!(local(&TimeZone::UTC, n), "Tue 2026-12-01 07:00");
        assert_eq!(time_zone(Some("Mars/Olympus")), TimeZone::UTC);
        assert_eq!(time_zone(Some("Europe/Oslo")), oslo());
    }

    #[test]
    fn daylight_saving_keeps_the_local_time_and_one_run_a_day() {
        let tz = oslo();
        let t = parse(json!({"at": "07:00"})).unwrap();
        // Clocks go forward on Sunday 29 March 2026: a 23-hour gap.
        let sat = at(&tz, 2026, 3, 28, 7, 0);
        let sun = t.next_after(sat, &tz);
        assert_eq!(local(&tz, sun), "Sun 2026-03-29 07:00");
        assert_eq!(sun - sat, 23 * 3600);
        // Clocks go back on Sunday 25 October 2026: a 25-hour gap.
        let sat = at(&tz, 2026, 10, 24, 7, 0);
        let sun = t.next_after(sat, &tz);
        assert_eq!(local(&tz, sun), "Sun 2026-10-25 07:00");
        assert_eq!(sun - sat, 25 * 3600);
        // A time the clocks skip (02:30 doesn't exist that night) still
        // runs once that day, just after the gap.
        let skipped = parse(json!({"at": "02:30"})).unwrap();
        let before = at(&tz, 2026, 3, 28, 2, 30);
        let that_night = skipped.next_after(before, &tz);
        assert_eq!(local(&tz, that_night), "Sun 2026-03-29 03:30");
        let after = skipped.next_after(that_night, &tz);
        assert_eq!(local(&tz, after), "Mon 2026-03-30 02:30");
        // A time that happens twice (02:30 on the autumn night) runs once.
        let before = at(&tz, 2026, 10, 24, 2, 30);
        let first = skipped.next_after(before, &tz);
        assert_eq!(local(&tz, first), "Sun 2026-10-25 02:30");
        let next = skipped.next_after(first, &tz);
        assert_eq!(local(&tz, next), "Mon 2026-10-26 02:30");
        assert_eq!(next - first, 25 * 3600, "the repeated hour ran once");
    }

    #[test]
    fn missed_times_are_not_made_up_one_by_one() {
        let tz = oslo();
        // Down from Monday to Thursday: on return one run is owed (the
        // caller sees `next_run_at` in the past), and the one after it is
        // counted from now, not from Monday.
        let daily = parse(json!({"at": "07:00"})).unwrap();
        let due = at(&tz, 2026, 11, 30, 7, 0);
        let now = at(&tz, 2026, 12, 3, 10, 0);
        assert_eq!(
            local(&tz, following(&daily, due, now, &tz)),
            "Fri 2026-12-04 07:00"
        );
        let hourly = parse(json!({"every_minutes": 60})).unwrap();
        assert_eq!(following(&hourly, due, now, &tz), now + 3600);
        // On time: counted from the due time, so an interval doesn't drift
        // by how long the run took to start.
        assert_eq!(following(&hourly, due, due, &tz), due + 3600);
        // Resuming a paused schedule takes the next time, never a missed one.
        assert_eq!(
            local(&tz, daily.next_after(now, &tz)),
            "Fri 2026-12-04 07:00"
        );
    }

    #[test]
    fn the_system_clock_is_now() {
        let a = SystemClock.now();
        assert!(a > 1_700_000_000);
    }
}
