//! weather's feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel, with Open-Meteo faked at
//! its seam. Each test names the ledger lines it checks.

use super::client::{days_of, request};
use super::{Units, WEATHER};
use serde_json::{Value, json};
use sesh_gateway_core::cx::Effect;
use sesh_gateway_core::declare::{Does, Feature, ToolIn, check_settings};
use sesh_gateway_core::kernel::{Refused, Settings};
use sesh_gateway_core::testing::fakes::{Asked, FakeService};
use sesh_gateway_core::testing::world::{World, world};
use std::sync::Arc;

static REG: &[&Feature] = &[&WEATHER];

/// Open-Meteo's forecast, faked: two days wherever is asked, in the
/// units asked for and naming them, with the weather now and two hours
/// when asked for them; an error for latitude 1, metric whatever is
/// asked for latitude 2, no units named for latitude 3, the weather now
/// in Kelvin for latitude 4, and the days alone for latitude 5.
fn open_meteo(a: &Asked) -> (u16, Vec<u8>) {
    if a.path == "/reverse" {
        let body = json!({"address": {"town": "Fairfax", "county": "Fairfax County"}});
        return (200, body.to_string().into_bytes());
    }
    if a.path == "/search" {
        return nominatim(a);
    }
    let lat = a.param("latitude");
    if lat == Some("1.0000") {
        return (500, b"oops".to_vec());
    }
    let imperial = match (
        a.param("temperature_unit"),
        a.param("precipitation_unit"),
        a.param("wind_speed_unit"),
    ) {
        (Some("fahrenheit"), Some("inch"), Some("mph")) => lat != Some("2.0000"),
        (None, None, None) => false,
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
    let (deg, wind) = if imperial {
        ("°F", "mp/h")
    } else {
        ("°C", "km/h")
    };
    let t = |c: f64| if imperial { c * 9.0 / 5.0 + 32.0 } else { c };
    if a.param("current").is_some() && lat != Some("5.0000") {
        body["current_units"] = json!({"temperature_2m": deg, "apparent_temperature": deg,
            "relative_humidity_2m": "%", "wind_speed_10m": wind, "weather_code": "wmo code",
            "is_day": ""});
        body["current"] = json!({"time": "2026-12-04T14:00", "temperature_2m": t(4.0),
            "apparent_temperature": t(1.0), "relative_humidity_2m": 81, "wind_speed_10m": 12.0,
            "weather_code": 3, "is_day": 1});
    }
    if a.param("hourly").is_some() && lat != Some("5.0000") {
        body["hourly_units"] = json!({"temperature_2m": deg, "precipitation_probability": "%"});
        body["hourly"] = json!({"time": ["2026-12-04T14:00", "2026-12-04T15:00"],
            "temperature_2m": [t(4.0), t(3.0)], "weather_code": [3, 61],
            "precipitation_probability": [10, 64], "is_day": [1, 1]});
    }
    // The place's zone, as Open-Meteo names it with `timezone=auto`.
    body["timezone"] = json!("Europe/Oslo");
    body["utc_offset_seconds"] = json!(3600);
    if lat == Some("4.0000") {
        body["current_units"]["temperature_2m"] = json!("K");
    }
    if lat == Some("3.0000") {
        body.as_object_mut().unwrap().remove("daily_units");
    }
    (200, body.to_string().into_bytes())
}

/// The shared map lookup (Nominatim), faked: two Fairfaxes for a name,
/// California's first; one for a street address and one for a postcode;
/// an error for "broken"; nothing for any other name.
fn nominatim(a: &Asked) -> (u16, Vec<u8>) {
    let body = match a.param("q") {
        Some("broken") => return (500, b"oops".to_vec()),
        Some("Fairfax") => json!([
            {"display_name": "Fairfax, Marin County, California, United States",
             "lat": "37.97", "lon": "-122.58"},
            {"display_name": "Fairfax, Virginia, United States",
             "lat": "38.84622", "lon": "-77.30637"},
        ]),
        Some("4 Main St, Fairfax, VA") => json!([
            {"display_name": "4, Main Street, Fairfax, Virginia, 22030, United States",
             "lat": "38.846", "lon": "-77.306"},
        ]),
        Some("22030") => json!([
            {"display_name": "Fairfax, Virginia, 22030, United States",
             "lat": "38.85", "lon": "-77.3"},
        ]),
        Some("unlocated") => json!([{"display_name": "Somewhere"}]),
        _ => json!([]),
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
        s.outside.insert("nominatim".into(), url);
        if let Some(section) = section {
            s.features.insert("weather".into(), section);
        }
    })
    .await;
    (w, svc)
}

async fn forecast(w: &World, args: Value) -> Result<Value, Refused> {
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "weather", "forecast", args)
        .await?;
    // Asked for no card, it shows none (specs/097 FR-001).
    assert!(o.effects.is_empty(), "{:?}", o.effects);
    Ok(o.result)
}

/// A forecast by agent `agent` in its chat run `run`, its card asked
/// for: its result, and the id of the card it shows.
async fn shown(w: &World, agent: &str, run: i64, args: Value) -> Result<(Value, String), Refused> {
    let mut args = args;
    args["card"] = json!(true);
    let o = w
        .kernel
        .act(&w.agent(agent, run), "weather", "forecast", args)
        .await?;
    let ids: Vec<String> = o
        .effects
        .iter()
        .map(|e| match e {
            Effect::Show(c) if c.card == "forecast" => c.about.clone().expect("about an id"),
            other => panic!("an effect other than its card: {other:?}"),
        })
        .collect();
    assert_eq!(ids.len(), 1, "one card a forecast");
    Ok((o.result, ids[0].clone()))
}

#[test]
fn the_declaration_is_what_it_should_be() {
    // L-EGR-039 (weather reaches Open-Meteo, and Nominatim only by the
    // core's shared map lookup, ADR 0051), d14
    assert_eq!(WEATHER.id, "weather");
    let a = &WEATHER.offers.actions[0];
    assert_eq!((WEATHER.offers.actions.len(), a.id), (1, "forecast"));
    assert!(matches!(a.does, Does::Read));
    assert_eq!(a.surfaces.tool, Some(ToolIn::AnyRun));
    let outside: Vec<&str> = WEATHER
        .reaches
        .outside
        .iter()
        .map(|o| o.component)
        .collect();
    assert_eq!(outside, ["open-meteo", "nominatim"]);
    // specs/097: one card, which draws a forecast and has no button; one
    // table, the owner's; and the hourly sweep.
    let c = &WEATHER.offers.cards[0];
    assert_eq!((WEATHER.offers.cards.len(), c.id), (1, "forecast"));
    assert!(c.forecast && c.buttons.is_empty() && c.opens.is_empty());
    assert_eq!(c.lifetime.0, 86_400);
    assert_eq!(WEATHER.keeps.schema.owner_tables, ["weather_shown"]);
    assert_eq!(WEATHER.hooks.housekeeping.map(|h| h.every_secs), Some(3600));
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
    // specs/053 FR-007 to FR-009, ADR 0051: an address, town or postcode,
    // looked up whole by the shared map lookup, its first match taken,
    // then forecast; the result says the place found; no match is
    // refused before any forecast is asked.
    let (w, svc) = served().await;
    let r = forecast(&w, json!({"place": "Fairfax"})).await.unwrap();
    assert_eq!(
        r["place"],
        "Fairfax, Marin County, California, United States"
    );
    assert_eq!(r["latitude"], 37.97);
    let seen = svc.seen();
    let (found, asked) = (&seen[seen.len() - 2], &seen[seen.len() - 1]);
    assert_eq!(found.path, "/search");
    assert_eq!(found.param("q"), Some("Fairfax"));
    assert_eq!(found.param("limit"), Some("1"));
    assert_eq!(found.param("format"), Some("jsonv2"));
    assert_eq!(asked.path, "/v1/forecast");
    assert_eq!(asked.param("latitude"), Some("37.9700"));
    // A street address is looked up whole, in one request.
    let n = svc.seen().len();
    let r = forecast(&w, json!({"place": "4 Main St, Fairfax, VA"}))
        .await
        .unwrap();
    assert_eq!(r["latitude"], 38.846);
    let tried: Vec<String> = svc.seen()[n..]
        .iter()
        .filter(|a| a.path == "/search")
        .map(|a| a.param("q").unwrap().to_string())
        .collect();
    assert_eq!(tried, ["4 Main St, Fairfax, VA"]);
    // A postcode.
    let r = forecast(&w, json!({"place": "22030"})).await.unwrap();
    assert_eq!(r["place"], "Fairfax, Virginia, 22030, United States");
    // Coordinates given: no place is said, and the map isn't asked.
    let n = svc.seen().len();
    let r = forecast(&w, at(json!({}))).await.unwrap();
    assert!(r.get("place").is_none());
    assert!(svc.seen()[n..].iter().all(|a| a.path == "/v1/forecast"));
    // No match, or one with no coordinates: refused, and no forecast
    // asked.
    for none in ["Atlantis", "unlocated"] {
        let n = svc.seen().len();
        let e = forecast(&w, json!({"place": none})).await.unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (
                400,
                "No place matched that name; nothing was asked. Give an address, town or postcode, or latitude and longitude."
            )
        );
        let after = &svc.seen()[n..];
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].path, "/search");
    }
    // The map service failing: refused, saying so.
    let e = forecast(&w, json!({"place": "broken"})).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            502,
            "The map service answered with an error; nothing was found."
        )
    );
    // Neither the place's name nor where it is reaches the audit log.
    let rows = json!(w.db.audit_rows().await).to_string();
    for kept in ["Fairfax", "Virginia", "22030", "37.97", "Main"] {
        assert!(!rows.contains(kept), "{kept}: {rows}");
    }
}

#[test]
fn the_operator_has_no_home_to_set() {
    // L-MDL-028 (specs/053: a place's coordinates are not a setting; an
    // install that still sets one is refused at start)
    let keys: Vec<&str> = WEATHER.offers.settings.iter().map(|s| s.key).collect();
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
    assert_eq!(q.len(), 11, "{q:?}");
    assert!(q.contains(&("temperature_unit", "fahrenheit".to_string())));
    assert!(q.contains(&("precipitation_unit", "inch".to_string())));
    assert!(q.contains(&("wind_speed_unit", "mph".to_string())));
    // specs/097 FR-009: the weather now and twelve hours, in one request.
    let q = request(59.91234, 10.75, 3, Units::Metric);
    for (k, v) in [
        (
            "current",
            "temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day",
        ),
        (
            "hourly",
            "temperature_2m,weather_code,precipitation_probability,is_day",
        ),
        ("forecast_hours", "12"),
        (
            "daily",
            "temperature_2m_max,temperature_2m_min,precipitation_sum,weather_code,precipitation_probability_max",
        ),
    ] {
        assert!(q.contains(&(k, v.to_string())), "{k}: {q:?}");
    }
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
    assert_eq!(svc.last().param("wind_speed_unit"), Some("mph"));
    assert_eq!(r["units"], "imperial");
    // specs/097 FR-010: the weather now, under names that say its unit.
    assert_eq!(
        r["now"],
        json!({"temperature_f": 39.2, "feels_like_f": 33.8, "summary": "cloudy"})
    );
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
            r["now"],
            json!({"temperature_c": 4.0, "feels_like_c": 1.0, "summary": "cloudy"})
        );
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
        // specs/097 FR-009: the weather now in other units.
        json!({"latitude": 4.0, "longitude": 4.0}),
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

#[tokio::test]
async fn a_reply_with_only_its_days_is_still_a_forecast_and_a_card() {
    // specs/097 US1 scenario 4: no weather now and no hours: the days
    // are returned, and the card draws them alone.
    let (w, _svc) = served().await;
    let (r, id) = shown(&w, "a1", 1, json!({"latitude": 5.0, "longitude": 5.0}))
        .await
        .unwrap();
    assert!(r.get("now").is_none(), "{r}");
    assert_eq!(r["days"][1]["summary"], "clear");
    let html = w
        .draw(&w.card("ana", "weather", "forecast", Some(&id), None).await)
        .await
        .unwrap();
    assert!(
        !html.contains("class=now") && !html.contains("class=hours"),
        "{html}"
    );
    assert!(html.contains("<b>Today</b>"), "{html}");
    assert!(html.contains("<span class=lo>-2°</span>"), "{html}");
}

#[tokio::test]
async fn a_forecast_asked_with_its_card_shows_it_with_what_was_asked_and_only_to_its_owner() {
    // specs/097 FR-001 to FR-004, FR-011, SC-003, SC-004
    let (w, _svc) = served().await;
    let (r, id) = shown(
        &w,
        "a1",
        1,
        json!({"place": "Fairfax", "units": "imperial"}),
    )
    .await
    .unwrap();
    assert_eq!(
        r["place"],
        "Fairfax, Marin County, California, United States"
    );
    assert_eq!(id.len(), 32);
    let card = w.card("ana", "weather", "forecast", Some(&id), None).await;
    let html = w.draw(&card).await.unwrap();
    sesh_gateway_core::cards::model::render::check(&html).unwrap();
    for drawn in [
        "<p class=place><bdi dir=auto>Fairfax, Marin County, California, United States</bdi></p>",
        "<p class=deg>39°</p>",
        "<p class=said>cloudy · H 41° · L 34°</p>",
        "<p class=facts>Feels like 34° · Wind 12 mph · Humidity 81%</p>",
        "<small>Now</small>",
        "<small class=wet>60%</small>",
        "<b>Today</b>",
        "Weather data by Open-Meteo.com · ",
    ] {
        assert!(html.contains(drawn), "{drawn}: {html}");
    }
    // The second day, by its weekday (4 December 2026 is a Friday).
    assert!(html.contains("<b>Saturday</b>"), "{html}");
    // By coordinates there is no place; metric speaks in km/h.
    let (_, other) = shown(&w, "a1", 1, at(json!({}))).await.unwrap();
    assert_ne!(other, id);
    let html = w
        .draw(
            &w.card("ana", "weather", "forecast", Some(&other), None)
                .await,
        )
        .await
        .unwrap();
    assert!(!html.contains("class=place"), "{html}");
    assert!(html.contains("Wind 12 km/h"), "{html}");
    // The same question again in the same run: the same card, its numbers
    // read again. In another run: another card.
    let (_, again) = shown(
        &w,
        "a1",
        1,
        json!({"place": "Fairfax", "units": "imperial"}),
    )
    .await
    .unwrap();
    assert_eq!(again, id);
    let (_, later) = shown(
        &w,
        "a1",
        2,
        json!({"place": "Fairfax", "units": "imperial"}),
    )
    .await
    .unwrap();
    assert_ne!(later, id);
    // Ben's grant for ana's card draws nothing of hers; his own forecasts
    // are his.
    let theirs = w.card("ben", "weather", "forecast", Some(&id), None).await;
    let e = w.draw(&theirs).await.unwrap_err();
    assert_eq!(e.status, 404);
    let (_, bens) = shown(&w, "b1", 1, json!({"place": "22030"})).await.unwrap();
    let e = w
        .draw(
            &w.card("ana", "weather", "forecast", Some(&bens), None)
                .await,
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 404);
    // Kept by owner, one row a card.
    let rows =
        w.db.admin_rows("SELECT owner FROM weather_shown ORDER BY owner")
            .await;
    let owners: Vec<String> = rows.iter().map(|r| r.get("owner")).collect();
    assert_eq!(owners, ["ana", "ana", "ana", "ben"]);
    // No place and no coordinate in the audit log.
    let rows = json!(w.db.audit_rows().await).to_string();
    for kept in ["Fairfax", "Marin", "22030", "37.97", "59.9"] {
        assert!(!rows.contains(kept), "{kept}: {rows}");
    }
}

#[tokio::test]
async fn what_a_card_showed_goes_after_a_day() {
    // specs/097 FR-003, US1 scenario 7
    let (w, _svc) = served().await;
    let (_, old) = shown(&w, "a1", 1, at(json!({}))).await.unwrap();
    let (_, new) = shown(&w, "a1", 2, at(json!({}))).await.unwrap();
    w.db.admin(&format!(
        "UPDATE weather_shown SET made_at = made_at - 86400 WHERE id = '{old}'"
    ))
    .await;
    // Too old to draw, even before it is swept.
    let card = w.card("ana", "weather", "forecast", Some(&old), None).await;
    assert_eq!(w.draw(&card).await.unwrap_err().status, 404);
    assert_eq!(w.kernel.housekeep(&WEATHER).await, 0);
    let left = w.db.admin_rows("SELECT id FROM weather_shown").await;
    let left: Vec<String> = left.iter().map(|r| r.get("id")).collect();
    assert_eq!(left, std::slice::from_ref(&new));
    let card = w.card("ana", "weather", "forecast", Some(&new), None).await;
    w.draw(&card).await.unwrap();
}

#[test]
fn a_codes_icon_and_words_say_the_same_sky() {
    // specs/097 plan D6
    use super::cards::icon;
    use super::client::summary;
    use sesh_gateway_core::declare::Icon;
    assert_eq!(
        (summary(1), icon(Some(1), true)),
        ("mostly clear", Icon::ClearDay)
    );
    assert_eq!(
        (summary(0), icon(Some(0), false)),
        ("clear", Icon::ClearNight)
    );
    assert_eq!(icon(Some(2), false), Icon::PartlyCloudyNight);
    assert_eq!((summary(3), icon(Some(3), true)), ("cloudy", Icon::Cloud));
    assert_eq!((summary(48), icon(Some(48), true)), ("fog", Icon::Foggy));
    assert_eq!(
        (summary(81), icon(Some(81), true)),
        ("showers", Icon::Rainy)
    );
    assert_eq!(
        (summary(86), icon(Some(86), true)),
        ("snow showers", Icon::WeatherSnowy)
    );
    assert_eq!(
        (summary(99), icon(Some(99), true)),
        ("thunderstorm", Icon::Thunderstorm)
    );
    assert_eq!((summary(7), icon(None, true)), ("unknown", Icon::Cloud));
}

#[tokio::test]
async fn a_card_is_shown_and_kept_only_when_the_agent_asks_for_one() {
    // specs/097 FR-001, FR-003 (the owner, 2026-12-18: "only show these
    // cards if the user asked for the weather. Agents that check the
    // weather can request whether or not to show the card"): with no
    // `card`, or `card: false`, the forecast is returned, no card is
    // shown and nothing is kept; with `card: true`, one is.
    let (w, _svc) = served().await;
    for args in [at(json!({})), at(json!({"card": false}))] {
        let o = w
            .kernel
            .act(&w.agent("a1", 1), "weather", "forecast", args)
            .await
            .unwrap();
        assert!(o.effects.is_empty(), "{:?}", o.effects);
        assert_eq!(o.result["days"][0]["summary"], "rain");
    }
    let kept = || async { w.db.admin_rows("SELECT id FROM weather_shown").await.len() };
    assert_eq!(kept().await, 0);
    shown(&w, "a1", 1, at(json!({}))).await.unwrap();
    assert_eq!(kept().await, 1);
    // Not a flag of any other kind.
    for bad in [json!("yes"), json!(1), json!(null)] {
        let e = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "weather",
                "forecast",
                at(json!({"card": bad.clone()})),
            )
            .await;
        assert_eq!(e.unwrap_err().status, 400, "{bad}");
    }
}

#[tokio::test]
async fn a_card_is_drawn_live_and_from_what_was_kept_when_the_service_fails() {
    // specs/097 FR-002 (the owner, 2026-12-18: "Live would be cool"): a
    // card asks for the forecast again each time it is drawn, for what
    // was asked; if the service fails, it shows what was kept, saying
    // when that was read.
    let (w, _svc) = served().await;
    let (_, id) = shown(&w, "a1", 1, at(json!({}))).await.unwrap();
    let card = w.card("ana", "weather", "forecast", Some(&id), None).await;
    let first = w.draw(&card).await.unwrap();
    // What was kept says 99° and was read an hour ago; the draw asks
    // again, so the card shows what the service says now.
    w.db.admin(
        "UPDATE weather_shown SET shown = jsonb_set(shown, '{now,temperature}', '99'), \
         made_at = made_at - 3600",
    )
    .await;
    let live = w.draw(&card).await.unwrap();
    assert!(!live.contains("<p class=deg>99°</p>"), "{live}");
    assert_eq!(live, first);
    // The service fails (the fake fails for latitude 1): what was kept.
    w.db.admin("UPDATE weather_shown SET latitude = 1").await;
    let kept = w.draw(&card).await.unwrap();
    assert!(kept.contains("<p class=deg>99°</p>"), "{kept}");
    assert_ne!(kept, live, "it says when it was read");
    // Drawing kept nothing new and wrote nothing to the audit log of
    // where.
    let rows = json!(w.db.audit_rows().await).to_string();
    assert!(!rows.contains("59.91") && !rows.contains("10.75"), "{rows}");
}

#[tokio::test]
async fn with_no_place_named_a_forecast_is_for_where_they_last_were() {
    // specs/124 FR-030, FR-031, T043: the kept point is asked for, its
    // town said, never the point; over an hour old its age; a rough
    // point is approximate; off asks for a place.
    let (w, svc) = served().await;
    let ana = sesh_gateway_core::cx::Owner("ana".into());
    w.kernel
        .keep_location(&ana, 38.84622, -77.30637, 25.0)
        .await
        .unwrap();
    let r = forecast(&w, json!({})).await.unwrap();
    let asked = svc.last();
    assert_eq!(asked.path, "/v1/forecast");
    assert_eq!(asked.param("latitude"), Some("38.8462"));
    assert_eq!(r["location"]["town"], "Fairfax");
    assert!(r["location"].get("taken").is_none());
    assert!(r["location"].get("approximate").is_none());
    assert!(!r["location"].to_string().contains("38.8"));
    // Over an hour old: its age.
    w.clock.forward(3 * 3600 + 60);
    let r = forecast(&w, json!({})).await.unwrap();
    assert_eq!(r["location"]["taken"], "3 hours ago");
    // Rough: approximate.
    w.kernel
        .keep_location(&ana, 38.84622, -77.30637, 4000.0)
        .await
        .unwrap();
    let r = forecast(&w, json!({})).await.unwrap();
    assert_eq!(r["location"]["approximate"], true);
    // Off: none, and a place is asked for.
    w.kernel.clear_location(&ana, false).await.unwrap();
    let e = forecast(&w, json!({})).await.unwrap_err();
    assert_eq!(e.status, 400);
    assert!(e.message.contains("ask them for a place"), "{}", e.message);
    // The point never reaches the audit log.
    let rows = json!(w.db.audit_rows().await).to_string();
    assert!(!rows.contains("38.84"), "{rows}");
}

#[tokio::test]
async fn a_forecasts_days_and_hours_are_in_the_places_zone() {
    // specs/124 FR-017, T046: Oslo's hours, whatever the person's zone.
    let (w, _svc) = served().await;
    w.kernel
        .operator_zone(
            &sesh_gateway_core::cx::Owner("ana".into()),
            "America/New_York",
        )
        .await
        .unwrap();
    let r = forecast(&w, at(json!({}))).await.unwrap();
    assert_eq!(r["zone"], "Europe/Oslo");
    assert_eq!(r["utc_offset"], "+01:00");
    assert_eq!(r["days"][0]["date"], "2026-12-04", "a day stays a date");
    let body = json!({"timezone": "Europe/Oslo", "utc_offset_seconds": 3600,
        "hourly": {"time": ["2026-12-04T14:00"]}});
    let shown = super::client::shown_of(&body, super::Units::Metric);
    assert_eq!(
        shown.hours[0].time,
        "2026-12-04T14:00:00+01:00[Europe/Oslo]"
    );
    let none = json!({"hourly": {"time": ["2026-12-04T14:00"]}});
    assert_eq!(
        super::client::shown_of(&none, super::Units::Metric).hours[0].time,
        "2026-12-04T14:00"
    );
}
