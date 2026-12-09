//! weather's seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches Open-Meteo, through the core's `cx.outside` only. It asks for
//! a place's daily forecast, its coordinates rounded to four places, and
//! maps each day. The reply is read whole under its limit by the core,
//! never cut.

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

/// The forecast for (`lat`, `lon`), `days` days from today.
pub async fn forecast(cx: &Cx<'_>, lat: f64, lon: f64, days: u64) -> Result<Value, Refusal> {
    let q = request(lat, lon, days);
    let pairs: Vec<(&str, &str)> = q.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = cx
        .outside
        .call(OPEN_METEO.component, "/v1/forecast", &pairs, Req::default())
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    Ok(days_of(&body, lat, lon))
}

/// The query for a forecast: coordinates to four places.
pub fn request(lat: f64, lon: f64, days: u64) -> Vec<(&'static str, String)> {
    vec![
        ("latitude", format!("{lat:.4}")),
        ("longitude", format!("{lon:.4}")),
        ("daily", DAILY.into()),
        ("forecast_days", days.to_string()),
        ("timezone", "auto".into()),
    ]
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

/// Open-Meteo's daily arrays as one entry a day.
pub fn days_of(body: &Value, lat: f64, lon: f64) -> Value {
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
                "max_c": d["temperature_2m_max"][i],
                "min_c": d["temperature_2m_min"][i],
                "precipitation_mm": d["precipitation_sum"][i],
                "summary": summary(d["weather_code"][i].as_i64().unwrap_or(-1)),
            })
        })
        .collect();
    json!({"latitude": lat, "longitude": lon, "days": days})
}
