//! Weather (ADR 0043 d14; specs/002): an agent asks for the daily
//! forecast, from Open-Meteo, for a place or, by default, the household's
//! home.
//!
//! - One read, `weather.forecast`, offered to agents in any run.
//! - The home is the operator's (`[features.weather] latitude, longitude`):
//!   with neither coordinate given the forecast is the home's, and with
//!   no home set it says so. Coordinates never reach the audit log.
//! - Its one way out is its seam, `client.rs`; it keeps nothing.

mod client;
#[cfg(test)]
mod tests;

use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{
    Action, Does, Feature, Hooks, Schema, Searches, Setting, Surfaces, ToolIn, Words,
};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;

pub static WEATHER: Feature = Feature {
    id: "weather",
    about: Words::new(
        "Weather forecasts: weather.forecast gives each day's highest and lowest temperature, \
precipitation and a summary, for a place's coordinates or, without them, the household's home.",
    ),
    actions: &[Action {
        id: "forecast",
        about: Words::new(
            "Daily forecast: date, max/min °C, precipitation mm, summary (3 days unless days says). \
Give both latitude and longitude, or neither for the household's home.",
        ),
        does: Does::Read,
        surfaces: Surfaces {
            tool: Some(ToolIn::AnyRun),
            command: None,
        },
        run: crate::typed!(forecast),
    }],
    cards: &[],
    hooks: Hooks::NONE,
    schema: Schema::NONE,
    outside: &[client::OPEN_METEO],
    credentials: &[],
    purposes: &[],
    searchable: &[],
    searches: Searches::Own,
    files: None,
    shelf: false,
    deferred: &[],
    runs: None,
    settings: &[
        Setting {
            key: "latitude",
            about: Words::new("The household's home: its latitude, for a forecast with no place."),
            default: 0.0,
            min: -90.0,
            max: 90.0,
        },
        Setting {
            key: "longitude",
            about: Words::new("The household's home: its longitude, for a forecast with no place."),
            default: 0.0,
            min: -180.0,
            max: 180.0,
        },
    ],
    session: None,
    test_only: false,
    #[cfg(test)]
    seed: None,
};

/// `forecast`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Forecast {
    /// The place's latitude; leave both out for the household's home.
    #[schemars(range(min = -90.0, max = 90.0))]
    pub latitude: Option<f64>,
    /// The place's longitude; leave both out for the household's home.
    #[schemars(range(min = -180.0, max = 180.0))]
    pub longitude: Option<f64>,
    /// How many days, from today (3 if left out).
    #[schemars(range(min = 1, max = 7))]
    pub days: Option<u64>,
}

const ONE_OF_TWO: Words = Words::new(
    "Give both latitude and longitude, or neither for the household's home; nothing was asked.",
);
const NO_HOME: Words = Words::new(
    "The household's home is not set (the operator sets it); give a latitude and longitude.",
);

fn forecast<'a>(cx: &'a mut Cx<'_>, args: Forecast) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (lat, lon) = match (args.latitude, args.longitude) {
            (Some(a), Some(b)) => (a, b),
            (None, None) => match (
                cx.settings.given("latitude"),
                cx.settings.given("longitude"),
            ) {
                (Some(a), Some(b)) => (a, b),
                _ => return Err(Refusal::Invalid(NO_HOME)),
            },
            _ => return Err(Refusal::Invalid(ONE_OF_TWO)),
        };
        let days = args.days.unwrap_or(3);
        Ok(Outcome::result(client::forecast(cx, lat, lon, days).await?))
    })
}
