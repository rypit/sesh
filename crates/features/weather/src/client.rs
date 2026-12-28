//! weather's seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches Open-Meteo, through the core's `cx.outside` only. A place
//! named by an address, town or postcode is found first by the core's
//! shared map lookup (`core::seams::geocode`; specs/053, ADR 0051). It
//! asks for a place's daily forecast, its
//! coordinates rounded to four places, in metric or imperial units
//! (specs/050), with the weather now and the next twelve hours for its
//! card (specs/097), and maps each. Each reply is read whole under its
//! limit by the core, never cut.

use super::Units;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Outside, Words};
use sesh_gateway_core::outside::Req;
use sesh_gateway_core::seams::geocode::{self, Place};

/// Open-Meteo's forecast API, unless the operator puts it elsewhere (a
/// test stack's fakes).
pub const OPEN_METEO: Outside = Outside {
    component: "open-meteo",
    at: "https://api.open-meteo.com",
    reply_max: 2 << 20,
    secs: 15,
    gap_ms: 0,
    tools: &[],
    services: &[],
};

const NO_PLACE: Words = Words::new(
    "No place matched that name; nothing was asked. Give an address, town or postcode, or latitude and longitude.",
);

/// A place found by its name: where it is, and what it is called, which
/// others wrote.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub latitude: f64,
    pub longitude: f64,
    pub name: String,
}

/// The place an address, town or postcode names, looked up whole by the
/// core's shared map lookup (ADR 0051): its first match with coordinates.
/// No match is refused, and nothing is asked of Open-Meteo.
pub async fn locate(cx: &Cx<'_>, place: &str) -> Result<Found, Refusal> {
    match geocode::first(cx, place).await? {
        Some(Place {
            name,
            at: Some((latitude, longitude)),
        }) => Ok(Found {
            latitude,
            longitude,
            name,
        }),
        _ => Err(Refusal::Invalid(NO_PLACE)),
    }
}

/// The daily values asked for.
const DAILY: &str = "temperature_2m_max,temperature_2m_min,precipitation_sum,weather_code,precipitation_probability_max";
/// The weather now, for the result and the card (specs/097).
const CURRENT: &str =
    "temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day";
/// Each hour's values, for the card.
const HOURLY: &str = "temperature_2m,weather_code,precipitation_probability,is_day";
/// How many hours the card shows, from this one.
pub const HOURS: usize = 12;

const FAILED: Words = Words::new("The weather service answered with an error; no forecast.");
const UNREADABLE: Words = Words::new("The weather service sent a forecast that could not be read.");
const OTHER_UNITS: Words =
    Words::new("The weather service answered in other units than asked; no forecast.");

/// One system of units: what Open-Meteo is asked for, what it names its
/// numbers' units in `daily_units`, and what the result names them.
struct Named {
    /// The result's `units`.
    word: &'static str,
    /// The wind's unit, as the service names it, and as the card says it.
    wind: (&'static [&'static str], &'static str),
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
            wind: (&["km/h"], "km/h"),
            ask: &[],
            sent: ("°C", "mm"),
            max: "max_c",
            min: "min_c",
            precipitation: "precipitation_mm",
        },
        Units::Imperial => Named {
            word: "imperial",
            wind: (&["mp/h", "mph"], "mph"),
            ask: &[
                ("temperature_unit", "fahrenheit"),
                ("precipitation_unit", "inch"),
                ("wind_speed_unit", "mph"),
            ],
            sent: ("°F", "inch"),
            max: "max_f",
            min: "min_f",
            precipitation: "precipitation_in",
        },
    }
}

/// The forecast for (`lat`, `lon`), `days` days from today, in `units`:
/// the agent's result, and what its card shows.
pub async fn forecast(
    cx: &Cx<'_>,
    lat: f64,
    lon: f64,
    days: u64,
    units: Units,
) -> Result<(Value, Shown), Refusal> {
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
    let mut result = days_of(&body, lat, lon, units);
    if let Some(now) = now_of(&body, units) {
        result["now"] = now;
    }
    Ok((result, shown_of(&body, units)))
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
        ("current", CURRENT.into()),
        ("hourly", HOURLY.into()),
        ("forecast_hours", HOURS.to_string()),
    ];
    q.extend(named(units).ask.iter().map(|(k, v)| (*k, v.to_string())));
    q
}

/// Whether the reply names, for each number passed on, the units asked
/// for. One that names none does not: a number is never given under a
/// name the service did not say. The weather now and the hours are
/// checked where they came (specs/097 FR-009).
fn answers_in(body: &Value, units: Units) -> bool {
    let (temperature, precipitation) = named(units).sent;
    let u = &body["daily_units"];
    let days = u["temperature_2m_max"] == temperature
        && u["temperature_2m_min"] == temperature
        && u["precipitation_sum"] == precipitation;
    let c = &body["current_units"];
    let now = body.get("current").is_none()
        || (c["temperature_2m"] == temperature && c["apparent_temperature"] == temperature);
    let hours =
        body.get("hourly").is_none() || body["hourly_units"]["temperature_2m"] == temperature;
    days && now && hours
}

/// A WMO weather code, in a word or two.
pub fn summary(code: i64) -> &'static str {
    match code {
        0 => "clear",
        1 => "mostly clear",
        2 => "partly cloudy",
        3 => "cloudy",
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
    let mut v = json!({"latitude": lat, "longitude": lon, "units": n.word, "days": days});
    // The place's own zone and offset, which its days and hours are in
    // (specs/124 FR-017): a forecast for Lisbon read from New York is
    // still Lisbon's hours.
    if let Some((zone, offset)) = zone_of(body) {
        v["zone"] = Value::String(zone);
        v["utc_offset"] = Value::String(sesh_core::time::offset_text(offset));
    }
    v
}

/// The zone Open-Meteo says the place is in and its offset now, when the
/// name is a zone this gateway knows.
pub fn zone_of(body: &Value) -> Option<(String, i32)> {
    let zone = body["timezone"]
        .as_str()
        .filter(|z| sesh_core::time::known_zone(z))?;
    let offset = body["utc_offset_seconds"].as_i64().unwrap_or(0);
    Some((zone.to_string(), i32::try_from(offset).ok()?))
}

/// A time of the place's (`2026-12-18T14:00`) as an RFC 9557 moment in
/// its zone (`2026-12-18T14:00:00+01:00[Europe/Oslo]`); as it came when
/// the zone isn't known or the time doesn't read.
fn in_place(t: &str, zone: Option<&str>) -> String {
    let Some(zone) = zone else {
        return t.to_string();
    };
    match t
        .parse::<jiff::civil::DateTime>()
        .ok()
        .and_then(|w| sesh_core::time::At::from_wall(w, zone))
    {
        Some((at, _)) => at.rfc9557(),
        None => t.to_string(),
    }
}

/// The weather now, for the agent: its temperature and what it feels
/// like, each under a name that says its unit, and a word for the sky.
/// None when the service gave no temperature now.
pub fn now_of(body: &Value, units: Units) -> Option<Value> {
    let c = body.get("current")?;
    let t = c["temperature_2m"].as_f64()?;
    let (t_name, feels_name) = match units {
        Units::Metric => ("temperature_c", "feels_like_c"),
        Units::Imperial => ("temperature_f", "feels_like_f"),
    };
    let mut now = json!({t_name: t, "summary": summary(c["weather_code"].as_i64().unwrap_or(-1))});
    if let Some(f) = c["apparent_temperature"].as_f64() {
        now[feels_name] = json!(f);
    }
    Some(now)
}

/// What a forecast's card shows (specs/097): the numbers that came back,
/// as `weather` keeps them for a day. Nothing in it is a word the service
/// wrote but a day's date and an hour's time, which the card reads only
/// as numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// The place found by its name: outside text.
    #[serde(default)]
    pub place: Option<String>,
    pub imperial: bool,
    #[serde(default)]
    pub now: Option<Now>,
    #[serde(default)]
    pub hours: Vec<AnHour>,
    #[serde(default)]
    pub days: Vec<ADay>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    pub temperature: f64,
    pub feels_like: Option<f64>,
    /// In percent, where the service named it so.
    pub humidity: Option<f64>,
    /// In the units' speed, where the service named it so.
    pub wind: Option<f64>,
    pub code: Option<i64>,
    pub day: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnHour {
    /// The place's own time, in its zone when Open-Meteo named it:
    /// `2026-12-18T14:00:00+01:00[Europe/Oslo]` (specs/124), else
    /// `2026-12-18T14:00`. Its hour is at characters 11 and 12 either way.
    pub time: String,
    pub temperature: Option<f64>,
    pub code: Option<i64>,
    /// The chance of rain or snow, in percent.
    pub wet: Option<f64>,
    pub day: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ADay {
    /// The place's own date: `2026-12-18`.
    pub date: String,
    pub max: Option<f64>,
    pub min: Option<f64>,
    pub code: Option<i64>,
    pub wet: Option<f64>,
}

/// A text the service sent, kept only if it is short enough to be a date
/// or a time.
fn stamp(v: &Value) -> String {
    v.as_str()
        .filter(|s| s.len() <= 16)
        .unwrap_or_default()
        .to_string()
}

/// The reply as its card shows it: the weather now (its humidity and
/// wind only where named in the units expected), at most [`HOURS`] hours
/// and every day. A part that didn't come is left out, never made up.
pub fn shown_of(body: &Value, units: Units) -> Shown {
    let n = named(units);
    let c = &body["current"];
    let cu = &body["current_units"];
    let now = c["temperature_2m"].as_f64().map(|temperature| Now {
        temperature,
        feels_like: c["apparent_temperature"].as_f64(),
        humidity: (cu["relative_humidity_2m"] == "%")
            .then(|| c["relative_humidity_2m"].as_f64())
            .flatten(),
        wind: cu["wind_speed_10m"]
            .as_str()
            .filter(|u| n.wind.0.contains(u))
            .and_then(|_| c["wind_speed_10m"].as_f64()),
        code: c["weather_code"].as_i64(),
        day: c["is_day"].as_i64() != Some(0),
    });
    let h = &body["hourly"];
    let zone = zone_of(body).map(|(z, _)| z);
    let wet_ok = body["hourly_units"]["precipitation_probability"] == "%";
    let hours = h["time"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(HOURS)
        .enumerate()
        .map(|(i, t)| AnHour {
            time: in_place(&stamp(t), zone.as_deref()),
            temperature: h["temperature_2m"][i].as_f64(),
            code: h["weather_code"][i].as_i64(),
            wet: wet_ok
                .then(|| h["precipitation_probability"][i].as_f64())
                .flatten(),
            day: h["is_day"][i].as_i64() != Some(0),
        })
        .collect();
    let d = &body["daily"];
    let day_wet = body["daily_units"]["precipitation_probability_max"] == "%";
    let days = d["time"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, t)| ADay {
            date: stamp(t),
            max: d["temperature_2m_max"][i].as_f64(),
            min: d["temperature_2m_min"][i].as_f64(),
            code: d["weather_code"][i].as_i64(),
            wet: day_wet
                .then(|| d["precipitation_probability_max"][i].as_f64())
                .flatten(),
        })
        .collect();
    Shown {
        place: None,
        imperial: matches!(units, Units::Imperial),
        now,
        hours,
        days,
    }
}
