//! places' seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches Nominatim, through the core's `cx.outside` only. It asks for a
//! name's matches, or for places of one kind inside a box around a point,
//! and maps each to a name and coordinates, and a place near the point to
//! its distance from it, in kilometres or miles (specs/051). The reply is
//! read whole under its limit by the core, never cut.

use super::Units;
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside, Words};
use crate::core::outside::Req;
use serde_json::{Value, json};

/// Nominatim's search API, unless the operator puts it elsewhere (a test
/// stack's fakes).
pub const NOMINATIM: Outside = Outside {
    component: "nominatim",
    hosts: Hosts::At("https://nominatim.openstreetmap.org"),
    reply_max: 2 << 20,
    secs: 15,
};

/// The most matches for a name, and places near a point.
const GEOCODE_MAX: usize = 5;
const NEARBY_MAX: usize = 10;

const FAILED: Words = Words::new("The map service answered with an error; nothing was found.");
const UNREADABLE: Words = Words::new("The map service sent places that could not be read.");
const NO_PLACE: Words = Words::new(
    "No place matched that name; nothing was searched. Give an address, town or postcode, or latitude and longitude.",
);

/// Where a search was around, and the units its distances are said in.
pub type From = ((f64, f64), Units);

async fn ask(
    cx: &Cx<'_>,
    query: &[(&str, String)],
    max: usize,
    from: Option<From>,
) -> Result<Value, Refusal> {
    let pairs: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = cx
        .outside
        .call(NOMINATIM.component, "/search", &pairs, Req::default())
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    Ok(places(&body, max, from))
}

/// Up to five places matching `query`.
pub async fn geocode(cx: &Cx<'_>, query: &str) -> Result<Value, Refusal> {
    ask(cx, &geocode_request(query), GEOCODE_MAX, None).await
}

/// The place an address, town or postcode names: Nominatim's first match,
/// with its coordinates and its name, which others wrote; none with
/// coordinates is refused (specs/053).
pub async fn locate(cx: &Cx<'_>, place: &str) -> Result<((f64, f64), String), Refusal> {
    let mut q = geocode_request(place);
    q.retain(|(k, _)| *k != "limit");
    q.push(("limit", "1".into()));
    let found = ask(cx, &q, 1, None).await?;
    let first = &found[0];
    match (first["latitude"].as_f64(), first["longitude"].as_f64()) {
        (Some(lat), Some(lon)) => Ok((
            (lat, lon),
            first["name"].as_str().unwrap_or_default().to_string(),
        )),
        _ => Err(Refusal::Invalid(NO_PLACE)),
    }
}

/// Up to ten places of `kind` within `radius_km` of `at`, each with its
/// distance from there in `units`.
pub async fn nearby(
    cx: &Cx<'_>,
    kind: &str,
    at: (f64, f64),
    radius_km: f64,
    units: Units,
) -> Result<Value, Refusal> {
    let query = nearby_request(kind, at, radius_km);
    ask(cx, &query, NEARBY_MAX, Some((at, units))).await
}

pub fn geocode_request(query: &str) -> Vec<(&'static str, String)> {
    vec![
        ("q", query.to_string()),
        ("format", "jsonv2".into()),
        ("limit", GEOCODE_MAX.to_string()),
    ]
}

/// Only plain amenity words: Nominatim's `amenity` filter takes one.
pub fn valid_kind(kind: &str) -> bool {
    !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

/// A bounded search for `kind` in the box `radius_km` around `at`
/// (latitude, longitude).
pub fn nearby_request(kind: &str, at: (f64, f64), radius_km: f64) -> Vec<(&'static str, String)> {
    let (lat, lon) = at;
    let dlat = radius_km / 111.0;
    let dlon = radius_km / (111.0 * lat.to_radians().cos().max(0.01));
    let viewbox = format!(
        "{:.4},{:.4},{:.4},{:.4}",
        lon - dlon,
        lat + dlat,
        lon + dlon,
        lat - dlat
    );
    vec![
        ("amenity", kind.to_string()),
        ("viewbox", viewbox),
        ("bounded", "1".into()),
        ("format", "jsonv2".into()),
        ("limit", NEARBY_MAX.to_string()),
    ]
}

/// The earth's mean radius, in kilometres.
const EARTH_KM: f64 = 6371.0088;

/// The great-circle distance between two places (latitude, longitude),
/// in kilometres: the haversine formula.
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat_a, lat_b) = (a.0.to_radians(), b.0.to_radians());
    let half = |d: f64| (d / 2.0).sin().powi(2);
    let h = half(lat_b - lat_a) + lat_a.cos() * lat_b.cos() * half((b.1 - a.1).to_radians());
    2.0 * EARTH_KM * h.sqrt().min(1.0).asin()
}

/// Nominatim's places as the agent gets them: a name and coordinates (a
/// string or a number), at most `max`; and, for places around `from`,
/// each one's distance from there to two decimals, under the name that
/// says its unit (null without coordinates).
pub fn places(body: &Value, max: usize, from: Option<From>) -> Value {
    Value::Array(
        body.as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .take(max)
            .map(|p| {
                let num = |k: &str| {
                    p[k].as_str()
                        .and_then(|s| s.parse::<f64>().ok())
                        .or(p[k].as_f64())
                };
                let (lat, lon) = (num("lat"), num("lon"));
                let mut place = json!({
                    "name": p["display_name"].as_str().or(p["name"].as_str()).unwrap_or(""),
                    "latitude": lat,
                    "longitude": lon,
                });
                if let Some((centre, units)) = from {
                    let far = lat
                        .zip(lon)
                        .map(|at| (distance_km(centre, at) / units.km() * 100.0).round() / 100.0);
                    place[units.distance()] = json!(far);
                }
                place
            })
            .collect(),
    )
}
