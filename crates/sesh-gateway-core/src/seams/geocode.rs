//! The seam to Nominatim (constitution VIII; ADR 0051): the only module
//! that holds its address or speaks its search API, shared by the
//! features that find a place by its name (`places`, `weather`). It
//! finds a name's matches, or places of one kind inside a box around a
//! point, and reads each as a name and coordinates. It reaches Nominatim
//! through the calling feature's own handle (`cx.outside`), so a feature
//! that uses it declares [`NOMINATIM`] among its outside services, and
//! every rule of that handle holds. A reply is read whole under its
//! limit by the core, never cut.
//!
//! A place's name was written by others: it is data, never an
//! instruction (constitution VI).

use crate::cx::{Cx, Refusal};
use crate::declare::{Outside, Words};
use crate::outside::Req;
use serde_json::Value;

/// Nominatim's search API, unless the operator puts it elsewhere (a test
/// stack's fakes). Declared by each feature that uses this seam.
pub const NOMINATIM: Outside = Outside {
    component: "nominatim",
    at: "https://nominatim.openstreetmap.org",
    reply_max: 2 << 20,
    secs: 15,
    // Its usage policy: at most one request a second (ADR 0094).
    gap_ms: 1000,
    tools: &[],
    services: &[],
};

const FAILED: Words = Words::new("The map service answered with an error; nothing was found.");
const UNREADABLE: Words = Words::new("The map service sent places that could not be read.");

/// A place as Nominatim names it, and where it is, when it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// (latitude, longitude).
    pub at: Option<(f64, f64)>,
}

/// At most `max` places matching `query`: an address, a town, a postcode
/// or any other name.
pub async fn find(cx: &Cx<'_>, query: &str, max: usize) -> Result<Vec<Place>, Refusal> {
    ask(cx, &find_request(query, max), max).await
}

/// The first place matching `query` that says where it is, if any.
pub async fn first(cx: &Cx<'_>, query: &str) -> Result<Option<Place>, Refusal> {
    let found = find(cx, query, 1).await?;
    Ok(found.into_iter().find(|p| p.at.is_some()))
}

/// At most `max` places of `kind`, a plain amenity word, inside the box
/// `radius_km` around `at`.
pub async fn around(
    cx: &Cx<'_>,
    kind: &str,
    at: (f64, f64),
    radius_km: f64,
    max: usize,
) -> Result<Vec<Place>, Refusal> {
    ask(cx, &around_request(kind, at, radius_km, max), max).await
}

async fn ask(cx: &Cx<'_>, query: &[(&str, String)], max: usize) -> Result<Vec<Place>, Refusal> {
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

/// The town at `(lat, lon)` (specs/124 FR-030): the name Nominatim's
/// reverse lookup gives at town, city or village level, else its county
/// or region, else none. It reaches Nominatim through the calling
/// feature's handle, as every other lookup here.
pub async fn town(cx: &Cx<'_>, lat: f64, lon: f64) -> Result<Option<String>, Refusal> {
    let pairs = reverse_request(lat, lon);
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = cx
        .outside
        .call(NOMINATIM.component, "/reverse", &pairs, Req::default())
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    Ok(town_of(&body))
}

/// The query for a point's town.
pub fn reverse_request(lat: f64, lon: f64) -> Vec<(&'static str, String)> {
    vec![
        ("lat", format!("{lat:.5}")),
        ("lon", format!("{lon:.5}")),
        ("format", "jsonv2".into()),
        ("zoom", "10".into()),
        ("addressdetails", "1".into()),
    ]
}

/// A reverse lookup's town: the first of town, city, village, county or
/// state its address names.
pub fn town_of(body: &Value) -> Option<String> {
    let a = &body["address"];
    ["town", "city", "village", "municipality", "county", "state"]
        .iter()
        .find_map(|k| a[k].as_str())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// The query for a name's matches.
pub fn find_request(query: &str, max: usize) -> Vec<(&'static str, String)> {
    vec![
        ("q", query.to_string()),
        ("format", "jsonv2".into()),
        ("limit", max.to_string()),
    ]
}

/// A bounded search for `kind` in the box `radius_km` around `at`
/// (latitude, longitude).
pub fn around_request(
    kind: &str,
    at: (f64, f64),
    radius_km: f64,
    max: usize,
) -> Vec<(&'static str, String)> {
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
        ("limit", max.to_string()),
    ]
}

/// Nominatim's places, at most `max`: each one's name (its display name,
/// else its name) and coordinates, which it sends as strings or numbers.
pub fn places(body: &Value, max: usize) -> Vec<Place> {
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
            Place {
                name: p["display_name"]
                    .as_str()
                    .or(p["name"].as_str())
                    .unwrap_or("")
                    .to_string(),
                at: num("lat").zip(num("lon")),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_points_town_is_its_nearest_named_level() {
        assert_eq!(
            town_of(&json!({"address": {"city": "Lisbon", "county": "Lisboa"}})).as_deref(),
            Some("Lisbon")
        );
        assert_eq!(
            town_of(&json!({"address": {"county": "Fairfax County"}})).as_deref(),
            Some("Fairfax County")
        );
        assert_eq!(town_of(&json!({"error": "Unable to geocode"})), None);
        let q = reverse_request(38.72231, -9.13934);
        assert!(q.contains(&("lat", "38.72231".to_string())));
        assert!(q.contains(&("zoom", "10".to_string())));
    }

    #[test]
    fn places_and_boxes_are_made_as_they_should_be() {
        let body = json!([
            {"display_name": "Cafe", "lat": "59.9", "lon": "10.7"},
            {"name": "Mill", "lat": 59.8, "lon": 10.6},
            {"display_name": "Nowhere"},
            {"display_name": "Half", "lat": "1"},
        ]);
        assert_eq!(
            places(&body, 5),
            [
                Place {
                    name: "Cafe".into(),
                    at: Some((59.9, 10.7))
                },
                Place {
                    name: "Mill".into(),
                    at: Some((59.8, 10.6))
                },
                Place {
                    name: "Nowhere".into(),
                    at: None
                },
                Place {
                    name: "Half".into(),
                    at: None
                },
            ]
        );
        assert_eq!(places(&body, 1).len(), 1);
        assert!(places(&json!({"error": "x"}), 5).is_empty());
        let q = find_request("Harbour Road 1", 1);
        assert_eq!(
            q,
            [
                ("q", "Harbour Road 1".to_string()),
                ("format", "jsonv2".to_string()),
                ("limit", "1".to_string()),
            ]
        );
        let q = around_request("cafe", (60.0, 10.0), 1.11, 10);
        assert!(q.contains(&("bounded", "1".to_string())));
        assert!(q.contains(&("viewbox", "9.9800,60.0100,10.0200,59.9900".to_string())));
    }
}
