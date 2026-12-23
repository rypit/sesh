//! places' side of the shared map lookup (ADR 0051): Nominatim is reached
//! only by the core's seam (`core::seams::geocode`), and this module
//! shapes what it finds for the agent: each place's name and coordinates,
//! and a place near a point its distance from it, in kilometres or miles
//! (specs/051).

use super::Units;
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::seams::geocode::{self, Place};

/// The most matches for a name, and places near a point.
const GEOCODE_MAX: usize = 5;
const NEARBY_MAX: usize = 10;

const NO_PLACE: Words = Words::new(
    "No place matched that name; nothing was searched. Give an address, town or postcode, or latitude and longitude.",
);

/// Where a search was around, and the units its distances are said in.
pub type From = ((f64, f64), Units);

/// Up to five places matching `query`.
pub async fn geocode(cx: &Cx<'_>, query: &str) -> Result<Value, Refusal> {
    Ok(shown(geocode::find(cx, query, GEOCODE_MAX).await?, None))
}

/// The place an address, town or postcode names: the map's first match,
/// with its coordinates and its name, which others wrote; none with
/// coordinates is refused (specs/053).
pub async fn locate(cx: &Cx<'_>, place: &str) -> Result<((f64, f64), String), Refusal> {
    match geocode::first(cx, place).await? {
        Some(Place { name, at: Some(at) }) => Ok((at, name)),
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
    let found = geocode::around(cx, kind, at, radius_km, NEARBY_MAX).await?;
    Ok(shown(found, Some((at, units))))
}

/// Only plain amenity words: Nominatim's `amenity` filter takes one.
pub fn valid_kind(kind: &str) -> bool {
    !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_')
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

/// Places as the agent gets them: a name and coordinates; and, for places
/// around `from`, each one's distance from there to two decimals, under
/// the name that says its unit (null without coordinates).
pub fn shown(found: Vec<Place>, from: Option<From>) -> Value {
    Value::Array(
        found
            .into_iter()
            .map(|p| {
                let mut place = json!({
                    "name": p.name,
                    "latitude": p.at.map(|a| a.0),
                    "longitude": p.at.map(|a| a.1),
                });
                if let Some((centre, units)) = from {
                    let far = p
                        .at
                        .map(|at| (distance_km(centre, at) / units.km() * 100.0).round() / 100.0);
                    place[units.distance()] = json!(far);
                }
                place
            })
            .collect(),
    )
}
