//! weather's seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches Open-Meteo, through the core's `cx.outside` only. It asks for
//! a place's daily forecast, its coordinates rounded to four places, in
//! metric or imperial units (specs/050), and maps each day. The reply is
//! read whole under its limit by the core, never cut.

use super::Units;
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside, Words};
use crate::core::outside::Req;
use serde_json::{Value, json};

/// Open-Meteo's forecast API, unless the operator puts it elsewhere (a
/// test stack's fakes).
pub const OPEN_METEO: Outside = Outside {
    component: "open-meteo",
    hosts: Hosts::At("https://api.open-meteo.com"),
    reply_max: 2 << 20,
    secs: 15,
};

/// The daily values asked for.
const DAILY: &str = "temperature_2m_max,temperature_2m_min,precipitation_sum,weather_code";

const FAILED: Words = Words::new("The weather service answered with an error; no forecast.");
const UNREADABLE: Words = Words::new("The weather service sent a forecast that could not be read.");
const OTHER_UNITS: Words =
    Words::new("The weather service answered in other units than asked; no forecast.");

/// One system of units: what Open-Meteo is asked for, what it names its
/// numbers' units in `daily_units`, and what the result names them.
struct Named {
    /// The result's `units`.
    word: &'static str,
    /// The query's additions: none is Open-Meteo's default.
    ask: &'static [(&'static str, &'static str)],
    /// `daily_units`' temperature and precipitation.
    sent: (&'static str, &'static str),
    max: &'static str,
    min: &'static str,
    precipitation: &'static str,
}

fn named(units: Units) -> Named {
    match units {
        Units::Metric => Named {
            word: "metric",
            ask: &[],
            sent: ("°C", "mm"),
            max: "max_c",
            min: "min_c",
            precipitation: "precipitation_mm",
        },
        Units::Imperial => Named {
            word: "imperial",
            ask: &[
                ("temperature_unit", "fahrenheit"),
                ("precipitation_unit", "inch"),
            ],
            sent: ("°F", "inch"),
            max: "max_f",
            min: "min_f",
            precipitation: "precipitation_in",
        },
    }
}

/// The forecast for (`lat`, `lon`), `days` days from today, in `units`.
pub async fn forecast(
    cx: &Cx<'_>,
    lat: f64,
    lon: f64,
    days: u64,
    units: Units,
) -> Result<Value, Refusal> {
    let q = request(lat, lon, days, units);
    let pairs: Vec<(&str, &str)> = q.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = cx
        .outside
        .call(OPEN_METEO.component, "/v1/forecast", &pairs, Req::default())
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    if !answers_in(&body, units) {
        return Err(Refusal::Outside(OTHER_UNITS));
    }
    Ok(days_of(&body, lat, lon, units))
}

/// The query for a forecast: coordinates to four places; metric is
/// Open-Meteo's default and adds nothing.
pub fn request(lat: f64, lon: f64, days: u64, units: Units) -> Vec<(&'static str, String)> {
    let mut q = vec![
        ("latitude", format!("{lat:.4}")),
        ("longitude", format!("{lon:.4}")),
        ("daily", DAILY.into()),
        ("forecast_days", days.to_string()),
        ("timezone", "auto".into()),
    ];
    q.extend(named(units).ask.iter().map(|(k, v)| (*k, v.to_string())));
    q
}

/// Whether the reply names, for each number passed on, the units asked
/// for. One that names none does not: a number is never given under a
/// name the service did not say.
fn answers_in(body: &Value, units: Units) -> bool {
    let (temperature, precipitation) = named(units).sent;
    let u = &body["daily_units"];
    u["temperature_2m_max"] == temperature
        && u["temperature_2m_min"] == temperature
        && u["precipitation_sum"] == precipitation
}

/// A WMO weather code, in a word or two.
fn summary(code: i64) -> &'static str {
    match code {
        0 => "clear",
        1..=3 => "partly cloudy",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 => "rain",
        71..=77 => "snow",
        80..=82 => "showers",
        85 | 86 => "snow showers",
        95..=99 => "thunderstorm",
        _ => "unknown",
    }
}

/// Open-Meteo's daily arrays as one entry a day, each number under a
/// name that says its unit.
pub fn days_of(body: &Value, lat: f64, lon: f64, units: Units) -> Value {
    let n = named(units);
    let d = &body["daily"];
    let days: Vec<Value> = d["time"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, date)| {
            json!({
                "date": date,
                n.max: d["temperature_2m_max"][i],
                n.min: d["temperature_2m_min"][i],
                n.precipitation: d["precipitation_sum"][i],
                "summary": summary(d["weather_code"][i].as_i64().unwrap_or(-1)),
            })
        })
        .collect();
    json!({"latitude": lat, "longitude": lon, "units": n.word, "days": days})
}
