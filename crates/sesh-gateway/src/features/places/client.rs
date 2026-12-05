//! places' seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches Nominatim, through the core's `cx.outside` only. It asks for a
//! name's matches, or for places of one kind inside a box around home,
//! and maps each to a name and coordinates. The reply is read whole under
//! its limit by the core, never cut.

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

/// The most matches for a name, and places near home.
const GEOCODE_MAX: usize = 5;
const NEARBY_MAX: usize = 10;

const FAILED: Words = Words::new("The map service answered with an error; nothing was found.");
const UNREADABLE: Words = Words::new("The map service sent places that could not be read.");

async fn ask(cx: &Cx<'_>, query: &[(&str, String)], max: usize) -> Result<Value, Refusal> {
    let pairs: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = cx
        .outside
        .call(NOMINATIM.component, "/search", &pairs, Req::default())
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    Ok(places(&body, max))
}

/// Up to five places matching `query`.
pub async fn geocode(cx: &Cx<'_>, query: &str) -> Result<Value, Refusal> {
    ask(cx, &geocode_request(query), GEOCODE_MAX).await
}

/// Up to ten places of `kind` within `radius_km` of `home`.
pub async fn nearby(
    cx: &Cx<'_>,
    kind: &str,
    home: (f64, f64),
    radius_km: f64,
) -> Result<Value, Refusal> {
    ask(cx, &nearby_request(kind, home, radius_km), NEARBY_MAX).await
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

/// A bounded search for `kind` in the box `radius_km` around `home`
/// (latitude, longitude).
pub fn nearby_request(kind: &str, home: (f64, f64), radius_km: f64) -> Vec<(&'static str, String)> {
    let (lat, lon) = home;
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

/// Nominatim's places as the agent gets them: a name and coordinates (a
/// string or a number), at most `max`.
pub fn places(body: &Value, max: usize) -> Value {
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
                json!({
                    "name": p["display_name"].as_str().or(p["name"].as_str()).unwrap_or(""),
                    "latitude": num("lat"),
                    "longitude": num("lon"),
                })
            })
            .collect(),
    )
}
