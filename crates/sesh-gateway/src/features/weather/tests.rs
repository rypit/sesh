//! weather's feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel, with Open-Meteo faked at
//! its seam. Each test names the ledger lines it checks.

use super::WEATHER;
use super::client::{days_of, request};
use crate::core::declare::{Does, Feature, ToolIn};
use crate::core::kernel::{Refused, Settings};
use crate::core::testing::fakes::{Asked, FakeService};
use crate::core::testing::world::{World, world};
use serde_json::{Value, json};
use std::sync::Arc;

static REG: &[&Feature] = &[&WEATHER];

/// Open-Meteo's forecast, faked: two days wherever is asked; an error
/// for latitude 1.
fn open_meteo(a: &Asked) -> (u16, Vec<u8>) {
    if a.param("latitude") == Some("1.0000") {
        return (500, b"oops".to_vec());
    }
    (
        200,
        json!({"latitude": 0, "daily": {
            "time": ["2026-12-04", "2026-12-05"],
            "temperature_2m_max": [5.0, 3.5],
            "temperature_2m_min": [1.0, -2.0],
            "precipitation_sum": [2.5, 0.0],
            "weather_code": [61, 0]}})
        .to_string()
        .into_bytes(),
    )
}

async fn served(home: Option<(f64, f64)>) -> (World, Arc<FakeService>) {
    let svc = FakeService::start(open_meteo).await;
    let url = svc.url.clone();
    let w = world(REG, move |s: &mut Settings| {
        s.outside.insert("open-meteo".into(), url);
        if let Some((lat, lon)) = home {
            s.features
                .insert("weather".into(), json!({"latitude": lat, "longitude": lon}));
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
    assert_eq!(outside, ["open-meteo"]);
}

#[tokio::test]
async fn with_no_place_the_forecast_is_the_households_home() {
    // L-MDL-028 (the feature's half: home comes from the gateway),
    // L-OTH-019 (a forecast parses days, coordinates rounded to 4 places)
    let (w, svc) = served(Some((59.91234, 10.75))).await;
    let r = forecast(&w, json!({})).await.unwrap();
    assert_eq!(r["latitude"], 59.91234);
    assert_eq!(r["days"][0]["summary"], "rain");
    assert_eq!(r["days"][0]["max_c"], 5.0);
    assert_eq!(r["days"][1]["summary"], "clear");
    let asked = svc.last();
    assert_eq!(asked.path, "/v1/forecast");
    assert_eq!(asked.param("latitude"), Some("59.9123"));
    assert_eq!(asked.param("longitude"), Some("10.7500"));
    assert_eq!(asked.param("forecast_days"), Some("3"));
    // A place given wins; days as asked.
    forecast(&w, json!({"latitude": 40.0, "longitude": -3.5, "days": 7}))
        .await
        .unwrap();
    assert_eq!(svc.last().param("latitude"), Some("40.0000"));
    assert_eq!(svc.last().param("longitude"), Some("-3.5000"));
    assert_eq!(svc.last().param("forecast_days"), Some("7"));
    // One coordinate alone: refused, nothing sent.
    let n = svc.seen().len();
    let e = forecast(&w, json!({"latitude": 40.0})).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            400,
            "Give both latitude and longitude, or neither for the household's home; nothing was asked."
        )
    );
    for bad in [
        json!({"latitude": 91.0, "longitude": 0}),
        json!({"latitude": 0, "longitude": -181}),
        json!({"days": 8}),
        json!({"days": 0}),
    ] {
        assert_eq!(forecast(&w, bad).await.unwrap_err().status, 400);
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
async fn with_no_home_set_a_forecast_needs_a_place() {
    // L-MDL-028 (no home: it says so, and sends nothing)
    let (w, svc) = served(None).await;
    let e = forecast(&w, json!({})).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            400,
            "The household's home is not set (the operator sets it); give a latitude and longitude."
        )
    );
    assert!(svc.seen().is_empty());
    forecast(&w, json!({"latitude": 10.0, "longitude": 10.0}))
        .await
        .unwrap();
}

#[test]
fn a_forecast_parses_its_days_and_rounds_its_place() {
    // L-OTH-019 (weather)
    let body = json!({"daily": {"time": ["2026-11-27"], "temperature_2m_max": [5.0],
        "temperature_2m_min": [1.0], "precipitation_sum": [2.5], "weather_code": [61]}});
    let f = days_of(&body, 59.9, 10.7);
    assert_eq!(f["days"][0]["summary"], "rain");
    assert_eq!(f["days"][0]["precipitation_mm"], 2.5);
    assert_eq!(days_of(&json!({}), 1.0, 2.0)["days"], json!([]));
    let q = request(59.91234, 10.75, 3);
    assert!(q.contains(&("latitude", "59.9123".to_string())));
    assert!(q.contains(&("forecast_days", "3".to_string())));
}
