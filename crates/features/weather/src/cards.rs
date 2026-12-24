//! weather's card (specs/097, ADR 0093): a forecast as the person sees
//! it, drawn from what the forecast kept for it, in the card model's one
//! block for it. The place's name is the only outside text; every other
//! word is weather's own, every number typed, every icon from the
//! closed set.

use super::Units;
use super::client::{self, ADay, AnHour, Shown, summary};
use super::store;
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle, human};
use sesh_gateway_core::cards::model::{Ahead, Block, Card, Forecast, Hour};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};

pub const LABEL: Words = Words::new("Weather");
/// The card's id.
pub const FORECAST: &str = "forecast";
/// Whose numbers they are (CC BY 4.0 asks for it).
const SOURCE: &str = "Weather data by Open-Meteo.com · ";

/// Whole degrees, as a card shows them.
fn deg(x: f64) -> i64 {
    x.round().clamp(-999.0, 999.0) as i64
}

/// A chance of rain or snow worth saying, to the nearest ten percent:
/// none under 20.
fn wet(x: Option<f64>) -> Option<u8> {
    let p = (x?.clamp(0.0, 100.0) / 10.0).round() * 10.0;
    (p >= 20.0).then_some(p as u8)
}

/// A WMO weather code's icon, by day or by night.
pub fn icon(code: Option<i64>, day: bool) -> Icon {
    match code.unwrap_or(-1) {
        0 | 1 if day => Icon::ClearDay,
        0 | 1 => Icon::ClearNight,
        2 if day => Icon::PartlyCloudyDay,
        2 => Icon::PartlyCloudyNight,
        45 | 48 => Icon::Foggy,
        51..=67 | 80..=82 => Icon::Rainy,
        71..=77 | 85 | 86 => Icon::WeatherSnowy,
        95..=99 => Icon::Thunderstorm,
        _ => Icon::Cloud,
    }
}

/// An hour as its column is headed: "Now", then the place's own hour.
fn hour(i: usize, h: &AnHour) -> Option<Hour> {
    let at = if i == 0 {
        Words::new("Now")
    } else {
        let n: u8 = h.time.get(11..13)?.parse().ok()?;
        Words::fill("{}", vec![Slot::Hour(n)])
    };
    Some(Hour {
        at,
        icon: icon(h.code, h.day),
        wet: wet(h.wet),
        degrees: h.temperature.map(deg),
    })
}

/// A day as its row is named: "Today", then its weekday. A day without
/// both its low and its high is left out.
fn day(i: usize, d: &ADay) -> Option<Ahead> {
    let (low, high) = (deg(d.min?), deg(d.max?));
    let name = if i == 0 {
        Words::new("Today")
    } else {
        Words::new(human::weekday(d.date.parse::<jiff::civil::Date>().ok()?))
    };
    Some(Ahead {
        day: name,
        icon: icon(d.code, true),
        wet: wet(d.wet),
        low,
        high,
    })
}

/// The card for what a forecast kept: `place` is the name found, as the
/// card shows it; `read` when the forecast was read.
pub fn card(s: &Shown, place: Option<String>, read: i64) -> Card {
    let today = s.days.first();
    let code = s
        .now
        .as_ref()
        .and_then(|n| n.code)
        .or(today.and_then(|d| d.code));
    let by_day = s.now.as_ref().is_none_or(|n| n.day);
    let mut said = Line::from(Words::new(summary(code.unwrap_or(-1))));
    if let Some((hi, lo)) = today.and_then(|d| Some((deg(d.max?), deg(d.min?)))) {
        said = said.then(Words::fill(
            " · H {}° · L {}°",
            vec![Slot::Num(hi), Slot::Num(lo)],
        ));
    }
    let mut facts = vec![];
    if let Some(n) = &s.now {
        if let Some(f) = n.feels_like {
            facts.push(Words::fill("Feels like {}°", vec![Slot::Num(deg(f))]));
        }
        if let Some(w) = n.wind {
            let w = Slot::Num(deg(w));
            facts.push(if s.imperial {
                Words::fill("Wind {} mph", vec![w])
            } else {
                Words::fill("Wind {} km/h", vec![w])
            });
        }
        if let Some(h) = n.humidity {
            facts.push(Words::fill("Humidity {}%", vec![Slot::Num(deg(h))]));
        }
    }
    let days: Vec<Ahead> = s
        .days
        .iter()
        .enumerate()
        .filter_map(|(i, d)| day(i, d))
        .collect();
    let days_title = match days.len() {
        1 => Words::new("Today"),
        n => Words::fill("{}-day forecast", vec![Slot::Num(n as i64)]),
    };
    Card::new(Icon::PartlyCloudyDay, LABEL).with(Block::Forecast(Forecast {
        place: place.map(|p| Outside::new(&p, 200)),
        now: s.now.as_ref().map(|n| deg(n.temperature)),
        icon: icon(code, by_day),
        said,
        facts,
        hours_title: Words::new("Hourly forecast"),
        hours: s
            .hours
            .iter()
            .enumerate()
            .filter_map(|(i, h)| hour(i, h))
            .collect(),
        days_title,
        days,
        source: Line::from(SOURCE).then(Words::fill(
            "{}",
            vec![Slot::Time(Time::new(read, TimeStyle::DateTime))],
        )),
    }))
}

/// The card `forecast`, about the id a forecast gave it, as its owner;
/// gone after a day. It is live: each draw asks Open-Meteo again for
/// what was asked, and shows what was kept, with when it was read, only
/// if that fails. The place's name is the one first found; it is not
/// looked up again.
pub fn draw<'a>(cx: &'a mut Cx<'_>, about: Option<String>) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let id = about.ok_or(Refusal::NotFound)?;
        let kept = store::shown(&cx.rows, &id, cx.now)
            .await?
            .ok_or(Refusal::NotFound)?;
        let place = kept.shown.place.clone();
        let a = &kept.asked;
        let units = if a.imperial {
            Units::Imperial
        } else {
            Units::Metric
        };
        let days = u64::try_from(a.days).unwrap_or(1);
        Ok(
            match client::forecast(cx, a.latitude, a.longitude, days, units).await {
                Ok((_, now)) => card(&now, place, cx.now),
                Err(_) => card(&kept.shown, place, kept.read),
            },
        )
    })
}

// ---------------------------------------------------------------------------
// Fixtures: invented places and numbers, read just before the gallery's
// now, which is morning in its household.

/// When the fixtures were read.
const READ: i64 = sesh_gateway_core::cards::GALLERY_NOW - 300;

/// Hours from `start`, the place's own; day from 07:00 to 17:00.
fn hours(start: u8, rows: &[(i64, f64, Option<f64>)]) -> Vec<AnHour> {
    rows.iter()
        .enumerate()
        .map(|(i, &(code, t, w))| {
            let h = (start as usize + i) % 24;
            AnHour {
                time: format!("2026-01-15T{h:02}:00"),
                temperature: Some(t),
                code: Some(code),
                wet: w,
                day: (7..17).contains(&h),
            }
        })
        .collect()
}

fn days(rows: &[(i64, f64, f64, Option<f64>)]) -> Vec<ADay> {
    // Thursday 15 January 2026, then each day after it.
    let dates = [
        "2026-01-15",
        "2026-01-16",
        "2026-01-17",
        "2026-01-18",
        "2026-01-19",
    ];
    rows.iter()
        .zip(dates)
        .map(|(&(code, lo, hi, w), date)| ADay {
            date: date.into(),
            max: Some(hi),
            min: Some(lo),
            code: Some(code),
            wet: w,
        })
        .collect()
}

fn now(t: f64, feels: f64, wind: f64, humidity: f64, code: i64, day: bool) -> super::client::Now {
    super::client::Now {
        temperature: t,
        feels_like: Some(feels),
        humidity: Some(humidity),
        wind: Some(wind),
        code: Some(code),
        day,
    }
}

pub fn fixtures(t: &Texts) -> Vec<Fixture> {
    let fixture = |state, place: Option<&'static str>, s: Shown| Fixture {
        state,
        card: card(&s, place.map(|p| t.t(p)), READ),
    };
    vec![
        fixture(
            None,
            Some("Lisbon, Portugal"),
            Shown {
                place: None,
                imperial: true,
                now: Some(now(72.0, 73.0, 6.0, 48.0, 0, true)),
                hours: hours(
                    13,
                    &[
                        (0, 72.0, None),
                        (0, 74.0, None),
                        (0, 75.0, None),
                        (2, 74.0, None),
                        (2, 71.0, None),
                        (0, 67.0, None),
                        (0, 64.0, None),
                        (1, 62.0, None),
                        (2, 61.0, None),
                        (2, 60.0, Some(10.0)),
                        (3, 59.0, Some(20.0)),
                        (3, 58.0, Some(30.0)),
                    ],
                ),
                days: days(&[
                    (0, 58.0, 75.0, Some(0.0)),
                    (2, 60.0, 79.0, Some(10.0)),
                    (61, 52.0, 64.0, Some(60.0)),
                ]),
            },
        ),
        fixture(
            Some("rain"),
            Some("Seattle, Washington"),
            Shown {
                place: None,
                imperial: true,
                now: Some(now(51.0, 47.0, 12.0, 88.0, 63, true)),
                hours: hours(
                    10,
                    &[
                        (63, 51.0, Some(80.0)),
                        (63, 52.0, Some(90.0)),
                        (61, 53.0, Some(85.0)),
                        (61, 54.0, Some(70.0)),
                        (3, 54.0, Some(30.0)),
                        (3, 53.0, Some(10.0)),
                        (2, 52.0, None),
                        (2, 50.0, None),
                        (1, 49.0, None),
                        (1, 48.0, None),
                        (3, 47.0, None),
                        (3, 47.0, Some(20.0)),
                    ],
                ),
                days: days(&[
                    (63, 46.0, 54.0, Some(90.0)),
                    (3, 44.0, 52.0, Some(30.0)),
                    (2, 40.0, 60.0, Some(0.0)),
                ]),
            },
        ),
        fixture(
            Some("snow"),
            Some("Tromsø, Norway"),
            Shown {
                place: None,
                imperial: false,
                now: Some(now(-3.0, -9.0, 14.0, 92.0, 73, true)),
                hours: hours(
                    14,
                    &[
                        (73, -3.0, Some(85.0)),
                        (75, -3.0, Some(90.0)),
                        (73, -4.0, Some(80.0)),
                        (71, -4.0, Some(60.0)),
                        (3, -5.0, Some(30.0)),
                        (3, -5.0, None),
                        (2, -6.0, None),
                        (0, -7.0, None),
                        (0, -7.0, None),
                        (0, -8.0, None),
                        (1, -8.0, None),
                        (2, -8.0, None),
                    ],
                ),
                days: days(&[
                    (73, -8.0, -2.0, Some(90.0)),
                    (3, -10.0, -4.0, Some(10.0)),
                    (0, -14.0, -6.0, None),
                    (2, -12.0, -3.0, None),
                    (71, -6.0, 0.0, Some(70.0)),
                ]),
            },
        ),
        fixture(
            Some("night"),
            Some("Denver, Colorado"),
            Shown {
                place: None,
                imperial: true,
                now: Some(now(41.0, 37.0, 5.0, 30.0, 0, false)),
                hours: hours(
                    21,
                    &[
                        (0, 41.0, None),
                        (0, 40.0, None),
                        (0, 39.0, None),
                        (0, 38.0, None),
                        (2, 37.0, None),
                        (2, 37.0, None),
                        (3, 36.0, None),
                        (3, 36.0, None),
                        (45, 35.0, None),
                        (45, 35.0, None),
                        (3, 37.0, None),
                        (2, 40.0, None),
                    ],
                ),
                days: days(&[
                    (0, 36.0, 63.0, None),
                    (2, 38.0, 68.0, None),
                    (73, 28.0, 41.0, Some(70.0)),
                ]),
            },
        ),
        // Asked by coordinates, and the service sent only the days.
        fixture(
            Some("days-only"),
            None,
            Shown {
                place: None,
                imperial: false,
                now: None,
                hours: vec![],
                days: days(&[(95, 18.0, 27.0, Some(80.0)), (45, 16.0, 22.0, None)]),
            },
        ),
    ]
}
