//! weather's feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel, with Open-Meteo faked at
//! its seam. Each test names the ledger lines it checks.

use super::client::{Found, days_of, pick, request};
use super::{Units, WEATHER};
use crate::core::declare::{Does, Feature, ToolIn, check_settings};
use crate::core::kernel::{Refused, Settings};
use crate::core::testing::fakes::{Asked, FakeService};
use crate::core::testing::world::{World, world};
use serde_json::{Value, json};
use std::sync::Arc;

static REG: &[&Feature] = &[&WEATHER];

/// Open-Meteo's forecast, faked: two days wherever is asked, in the
/// units asked for and naming them; an error for latitude 1, metric
/// whatever is asked for latitude 2, and no units named for latitude 3.
fn open_meteo(a: &Asked) -> (u16, Vec<u8>) {
    if a.path == "/v1/search" {
        return geocoding(a);
    }
    let lat = a.param("latitude");
    if lat == Some("1.0000") {
        return (500, b"oops".to_vec());
    }
    let imperial = match (a.param("temperature_unit"), a.param("precipitation_unit")) {
        (Some("fahrenheit"), Some("inch")) => lat != Some("2.0000"),
        (None, None) => false,
        _ => return (400, b"units".to_vec()),
    };
    let mut body = if imperial {
        json!({"latitude": 0,
            "daily_units": {"time": "iso8601", "temperature_2m_max": "°F",
                "temperature_2m_min": "°F", "precipitation_sum": "inch",
                "weather_code": "wmo code"},
            "daily": {
                "time": ["2026-12-04", "2026-12-05"],
                "temperature_2m_max": [41.0, 38.3],
                "temperature_2m_min": [33.8, 28.4],
                "precipitation_sum": [0.098, 0.0],
                "weather_code": [61, 0]}})
    } else {
        json!({"latitude": 0,
            "daily_units": {"time": "iso8601", "temperature_2m_max": "°C",
                "temperature_2m_min": "°C", "precipitation_sum": "mm",
                "weather_code": "wmo code"},
            "daily": {
                "time": ["2026-12-04", "2026-12-05"],
                "temperature_2m_max": [5.0, 3.5],
                "temperature_2m_min": [1.0, -2.0],
                "precipitation_sum": [2.5, 0.0],
                "weather_code": [61, 0]}})
    };
    if lat == Some("3.0000") {
        body.as_object_mut().unwrap().remove("daily_units");
    }
    (200, body.to_string().into_bytes())
}

/// Open-Meteo's geocoding, faked: two Fairfaxes, Virginia's second; an
/// error for "broken"; nothing for any other name.
fn geocoding(a: &Asked) -> (u16, Vec<u8>) {
    let body = match a.param("name") {
        Some("broken") => return (500, b"oops".to_vec()),
        Some("Fairfax") => json!({"results": [
            {"name": "Fairfax", "latitude": 37.97, "longitude": -122.58,
             "country_code": "US", "admin1": "California", "country": "United States"},
            {"name": "Fairfax", "latitude": 38.84622, "longitude": -77.30637,
             "country_code": "US", "admin1": "Virginia", "country": "United States"},
        ]}),
        Some("22030") => json!({"results": [
            {"name": "Fairfax", "latitude": 38.85, "longitude": -77.3, "admin1": "Virginia"},
        ]}),
        _ => json!({"generationtime_ms": 0.5}),
    };
    (200, body.to_string().into_bytes())
}

async fn served() -> (World, Arc<FakeService>) {
    served_with(None).await
}

/// `forecast`'s arguments at the tests' place (59.91234, 10.75), with
/// `more`.
fn at(more: Value) -> Value {
    let mut args = json!({"latitude": 59.91234, "longitude": 10.75});
    args.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    args
}

/// A world whose `[features.weather]` is `section`.
async fn served_with(section: Option<Value>) -> (World, Arc<FakeService>) {
    let svc = FakeService::start(open_meteo).await;
    let url = svc.url.clone();
    let w = world(REG, move |s: &mut Settings| {
        s.outside.insert("open-meteo".into(), url.clone());
        s.outside.insert("open-meteo-geocoding".into(), url);
        if let Some(section) = section {
            s.features.insert("weather".into(), section);
        }
    })
    .await;
    (w, svc)
}

async fn forecast(w: &World, args: Value) -> Result<Value, Refused> {
    w.kernel
        .act(&w.agent("a1", 1), "weather", "forecast", args)
        .await
        .map(|o| o.result)
}

#[test]
fn the_declaration_is_what_it_should_be() {
    // L-EGR-039 (weather reaches Open-Meteo alone), d14
    assert_eq!(WEATHER.id, "weather");
    let a = &WEATHER.actions[0];
    assert_eq!((WEATHER.actions.len(), a.id), (1, "forecast"));
    assert!(matches!(a.does, Does::Read));
    assert_eq!(a.surfaces.tool, Some(ToolIn::AnyRun));
    let outside: Vec<&str> = WEATHER.outside.iter().map(|o| o.component).collect();
    assert_eq!(outside, ["open-meteo", "open-meteo-geocoding"]);
}

#[tokio::test]
async fn a_forecast_is_for_the_place_the_agent_gives() {
    // L-MDL-028 (specs/053: the place is the agent's argument, both
    // coordinates; there is no home), L-OTH-019 (a forecast parses days,
    // coordinates rounded to 4 places)
    let (w, svc) = served().await;
    let r = forecast(&w, at(json!({}))).await.unwrap();
    assert_eq!(r["latitude"], 59.91234);
    assert_eq!(r["days"][0]["summary"], "rain");
    assert_eq!(r["days"][0]["max_c"], 5.0);
    assert_eq!(r["days"][1]["summary"], "clear");
    let asked = svc.last();
    assert_eq!(asked.path, "/v1/forecast");
    assert_eq!(asked.param("latitude"), Some("59.9123"));
    assert_eq!(asked.param("longitude"), Some("10.7500"));
    assert_eq!(asked.param("forecast_days"), Some("3"));
    // Another place, another request; days as asked.
    forecast(&w, json!({"latitude": 40.0, "longitude": -3.5, "days": 7}))
        .await
        .unwrap();
    assert_eq!(svc.last().param("latitude"), Some("40.0000"));
    assert_eq!(svc.last().param("longitude"), Some("-3.5000"));
    assert_eq!(svc.last().param("forecast_days"), Some("7"));
    // No place, one coordinate alone, out of bounds or bad days: refused,
    // nothing sent.
    let n = svc.seen().len();
    for bad in [
        json!({}),
        json!({"days": 2}),
        json!({"latitude": 40.0}),
        json!({"longitude": 40.0}),
        json!({"latitude": 91.0, "longitude": 0}),
        json!({"latitude": 0, "longitude": -181}),
        json!({"latitude": "40", "longitude": "3"}),
        at(json!({"place": "Fairfax"})),
        json!({"place": "Fairfax", "latitude": 40.0}),
        json!({"place": " "}),
        json!({"place": ""}),
        at(json!({"days": 8})),
        at(json!({"days": 0})),
    ] {
        assert_eq!(
            forecast(&w, bad.clone()).await.unwrap_err().status,
            400,
            "{bad}"
        );
    }
    assert_eq!(svc.seen().len(), n);
    // The service failing: refused, saying so.
    let e = forecast(&w, json!({"latitude": 1.0, "longitude": 1.0}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            502,
            "The weather service answered with an error; no forecast."
        )
    );
    // No coordinate reaches the audit log.
    let rows = json!(w.db.audit_rows().await).to_string();
    assert!(!rows.contains("59.9") && !rows.contains("40.0"), "{rows}");
}

#[tokio::test]
async fn a_forecast_finds_a_named_place_in_the_same_call_and_says_what_it_found() {
    // specs/053 FR-007 to FR-009: a town or postcode, found with
    // Open-Meteo's geocoding, then forecast; the result says the place
    // found; no match is refused before any forecast is asked.
    let (w, svc) = served().await;
    let r = forecast(&w, json!({"place": "Fairfax"})).await.unwrap();
    assert_eq!(r["place"], "Fairfax, California, United States");
    assert_eq!(r["latitude"], 37.97);
    let seen = svc.seen();
    let (found, asked) = (&seen[seen.len() - 2], &seen[seen.len() - 1]);
    assert_eq!(found.path, "/v1/search");
    assert_eq!(found.param("name"), Some("Fairfax"));
    assert_eq!(found.param("count"), Some("1"));
    assert_eq!(asked.path, "/v1/forecast");
    assert_eq!(asked.param("latitude"), Some("37.9700"));
    // The parts after a comma pick among the matches.
    let r = forecast(&w, json!({"place": "Fairfax, Virginia"}))
        .await
        .unwrap();
    assert_eq!(r["place"], "Fairfax, Virginia, United States");
    assert_eq!(svc.seen()[svc.seen().len() - 2].param("count"), Some("10"));
    // A street, which the service can't find, is passed over for the
    // town after it, in as many tries as parts, three at most.
    let n = svc.seen().len();
    let r = forecast(&w, json!({"place": "4 Main St, Fairfax, VA"}))
        .await
        .unwrap();
    assert_eq!(r["latitude"], 37.97);
    let tried: Vec<String> = svc.seen()[n..]
        .iter()
        .filter(|a| a.path == "/v1/search")
        .map(|a| a.param("name").unwrap().to_string())
        .collect();
    assert_eq!(tried, ["4 Main St", "Fairfax"]);
    // A postcode.
    let r = forecast(&w, json!({"place": "22030"})).await.unwrap();
    assert_eq!(r["place"], "Fairfax, Virginia");
    // Coordinates given: no place is said.
    let r = forecast(&w, at(json!({}))).await.unwrap();
    assert!(r.get("place").is_none());
    // No match: refused, and no forecast asked.
    let n = svc.seen().len();
    let e = forecast(&w, json!({"place": "a, b, c, d"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            400,
            "No place matched that name; nothing was asked. Give a town or postcode, or latitude and longitude."
        )
    );
    let after = &svc.seen()[n..];
    assert_eq!(after.len(), 3);
    assert!(after.iter().all(|a| a.path == "/v1/search"));
    // The place service failing: refused, saying so.
    let e = forecast(&w, json!({"place": "broken"})).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            502,
            "The place service answered with an error; no forecast."
        )
    );
    // Neither the place's name nor where it is reaches the audit log.
    let rows = json!(w.db.audit_rows().await).to_string();
    for kept in ["Fairfax", "Virginia", "22030", "37.97"] {
        assert!(!rows.contains(kept), "{kept}: {rows}");
    }
}

#[test]
fn a_match_is_picked_by_the_parts_that_narrow_it() {
    // specs/053 FR-008
    let body = json!({"results": [
        {"name": "Paris", "latitude": 33.66, "longitude": -95.55, "admin1": "Texas",
         "country": "United States", "country_code": "US"},
        {"name": "Paris", "latitude": 48.85, "longitude": 2.35, "admin1": "Île-de-France",
         "country": "France", "country_code": "FR"},
        {"name": "No coordinates", "admin1": "Somewhere"},
    ]});
    let at = |p: Option<Found>| p.map(|f| (f.latitude, f.longitude));
    assert_eq!(at(pick(&body, &[])), Some((33.66, -95.55)));
    assert_eq!(at(pick(&body, &["fr"])), Some((48.85, 2.35)));
    assert_eq!(at(pick(&body, &["France"])), Some((48.85, 2.35)));
    assert_eq!(at(pick(&body, &["Atlantis"])), Some((33.66, -95.55)));
    assert_eq!(at(pick(&body, &["Somewhere"])), Some((33.66, -95.55)));
    assert_eq!(
        pick(&body, &["texas"]).unwrap().name,
        "Paris, Texas, United States"
    );
    assert!(pick(&json!({}), &[]).is_none());
    assert!(pick(&json!({"results": []}), &[]).is_none());
}

#[test]
fn the_operator_has_no_home_to_set() {
    // L-MDL-028 (specs/053: a place's coordinates are not a setting; an
    // install that still sets one is refused at start)
    let keys: Vec<&str> = WEATHER.settings.iter().map(|s| s.key).collect();
    assert_eq!(keys, ["units"]);
    for key in ["latitude", "longitude"] {
        let set = [("weather".to_string(), json!({key: 59.9}))].into();
        assert_eq!(
            check_settings(REG, &set).unwrap_err(),
            format!("weather has no setting {key}")
        );
    }
}

#[test]
fn a_forecast_parses_its_days_and_rounds_its_place() {
    // L-OTH-019 (weather)
    let body = json!({"daily": {"time": ["2026-11-27"], "temperature_2m_max": [5.0],
        "temperature_2m_min": [1.0], "precipitation_sum": [2.5], "weather_code": [61]}});
    let f = days_of(&body, 59.9, 10.7, Units::Metric);
    assert_eq!(f["units"], "metric");
    assert_eq!(f["days"][0]["summary"], "rain");
    assert_eq!(f["days"][0]["precipitation_mm"], 2.5);
    // specs/050: the same arrays under imperial names, as asked.
    let f = days_of(&body, 59.9, 10.7, Units::Imperial);
    assert_eq!(f["units"], "imperial");
    assert_eq!(
        f["days"][0],
        json!({"date": "2026-11-27", "max_f": 5.0, "min_f": 1.0,
            "precipitation_in": 2.5, "summary": "rain"})
    );
    assert_eq!(
        days_of(&json!({}), 1.0, 2.0, Units::Metric)["days"],
        json!([])
    );
    let q = request(59.91234, 10.75, 3, Units::Metric);
    assert!(q.contains(&("latitude", "59.9123".to_string())));
    assert!(q.contains(&("forecast_days", "3".to_string())));
    assert!(!q.iter().any(|(k, _)| k.ends_with("_unit")), "{q:?}");
    let q = request(59.91234, 10.75, 3, Units::Imperial);
    assert_eq!(q.len(), 7, "{q:?}");
    assert!(q.contains(&("temperature_unit", "fahrenheit".to_string())));
    assert!(q.contains(&("precipitation_unit", "inch".to_string())));
}

#[tokio::test]
async fn a_forecast_is_in_the_units_asked_and_says_so() {
    // specs/050 FR-001, FR-003, FR-004
    let (w, svc) = served().await;
    let r = forecast(&w, at(json!({"units": "imperial"})))
        .await
        .unwrap();
    assert_eq!(svc.last().param("temperature_unit"), Some("fahrenheit"));
    assert_eq!(svc.last().param("precipitation_unit"), Some("inch"));
    assert_eq!(r["units"], "imperial");
    assert_eq!(
        r["days"][0],
        json!({"date": "2026-12-04", "max_f": 41.0, "min_f": 33.8,
            "precipitation_in": 0.098, "summary": "rain"})
    );
    // Named or not, metric is asked as before, and says so.
    for args in [json!({"units": "metric"}), json!({})] {
        let r = forecast(&w, at(args)).await.unwrap();
        let asked = svc.last();
        assert_eq!(asked.param("temperature_unit"), None);
        assert_eq!(asked.param("precipitation_unit"), None);
        assert_eq!(asked.param("wind_speed_unit"), None);
        assert_eq!(r["units"], "metric");
        assert_eq!(
            r["days"][0],
            json!({"date": "2026-12-04", "max_c": 5.0, "min_c": 1.0,
                "precipitation_mm": 2.5, "summary": "rain"})
        );
    }
    // Any other word: refused, nothing sent.
    let n = svc.seen().len();
    for bad in [
        json!({"units": "kelvin"}),
        json!({"units": "Imperial"}),
        json!({"units": ""}),
        json!({"units": 1}),
        json!({"units": ["imperial"]}),
    ] {
        assert_eq!(forecast(&w, at(bad)).await.unwrap_err().status, 400);
    }
    assert_eq!(svc.seen().len(), n);
}

#[tokio::test]
async fn a_reply_in_other_units_than_asked_is_refused() {
    // specs/050 FR-005: never a number under the wrong name
    let (w, _svc) = served().await;
    for args in [
        // Asked imperial, answered metric.
        json!({"latitude": 2.0, "longitude": 2.0, "units": "imperial"}),
        // No units named, either way.
        json!({"latitude": 3.0, "longitude": 3.0}),
        json!({"latitude": 3.0, "longitude": 3.0, "units": "imperial"}),
    ] {
        let e = forecast(&w, args).await.unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (
                502,
                "The weather service answered in other units than asked; no forecast."
            )
        );
    }
    // The same place, asked what it answers in, is fine.
    forecast(&w, json!({"latitude": 2.0, "longitude": 2.0}))
        .await
        .unwrap();
}

#[tokio::test]
async fn with_no_units_asked_the_forecast_is_in_the_operators() {
    // specs/050 FR-002, FR-009
    let (w, svc) = served_with(Some(json!({"units": 1}))).await;
    let r = forecast(&w, at(json!({}))).await.unwrap();
    assert_eq!(svc.last().param("temperature_unit"), Some("fahrenheit"));
    assert_eq!(r["units"], "imperial");
    assert_eq!(r["days"][0]["max_f"], 41.0);
    // The argument wins.
    let r = forecast(&w, at(json!({"units": "metric"}))).await.unwrap();
    assert_eq!(svc.last().param("temperature_unit"), None);
    assert_eq!(r["units"], "metric");
    assert_eq!(r["days"][0]["max_c"], 5.0);
    forecast(
        &w,
        json!({"latitude": 40.0, "longitude": -3.5, "units": "imperial"}),
    )
    .await
    .unwrap();
    // No coordinate reaches the audit log, whatever the units.
    let rows = json!(w.db.audit_rows().await).to_string();
    assert!(!rows.contains("59.9") && !rows.contains("40.0"), "{rows}");

    // Only 1 is imperial; unset is metric (the other tests).
    let (w, svc) = served_with(Some(json!({"units": 0.5}))).await;
    let r = forecast(&w, json!({"latitude": 10.0, "longitude": 10.0}))
        .await
        .unwrap();
    assert_eq!(svc.last().param("temperature_unit"), None);
    assert_eq!(r["units"], "metric");

    // The setting is a number within its bounds, or the gateway does
    // not start.
    let set = |v: Value| [("weather".to_string(), json!({"units": v}))].into();
    assert!(check_settings(REG, &set(json!(1))).is_ok());
    assert!(check_settings(REG, &set(json!(0))).is_ok());
    for bad in [json!(2), json!(-1), json!("imperial"), json!(true)] {
        assert!(check_settings(REG, &set(bad.clone())).is_err(), "{bad}");
    }
}
