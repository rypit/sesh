//! Weather (ADR 0043 d14; specs/002): an agent asks for the daily
//! forecast, from Open-Meteo, for a place's coordinates.
//!
//! - One read, `weather.forecast`, offered to agents in any run.
//! - Its numbers are metric or imperial (specs/050): as the agent asks
//!   (`units`), else the operator's (`[features.weather] units`, 1), else
//!   metric. Nothing an agent wrote chooses them, and the result says
//!   which they are.
//! - There is no home (specs/053): the agent names the place, an
//!   address, town or postcode it has from the person, their memory or
//!   the chat, or gives its latitude and longitude. A name is looked up
//!   whole first, by the core's shared map lookup (`core::seams::geocode`,
//!   ADR 0051), in the same call, and the result says the
//!   place found, so the agent and the person see what was matched;
//!   none found is refused. Neither a place's name nor its coordinates
//!   reach the audit log.
//! - A forecast asked with `card: true`, which an agent sets when the
//!   person asked about the weather, shows its card (specs/097, ADR
//!   0093); one without shows and keeps nothing. The card holds the
//!   weather now, the next hours and the days asked for. It is live:
//!   each draw asks Open-Meteo again for what the forecast asked, kept
//!   in `weather_shown`, the owner's alone, for a day, and shows what
//!   was kept only if that fails. The same question again in a run
//!   shows the same card. The card names nothing in its address but an
//!   id.
//! - Its ways out are its seam to Open-Meteo, `client.rs`, and the
//!   shared map lookup.

#![forbid(unsafe_code)]

mod cards;
mod client;
mod store;
#[cfg(test)]
mod tests;

use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use sesh_gateway_core::cards::{CardDecl, Lifetime};
use sesh_gateway_core::cx::{CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{
    Action, Does, Feature, Hooks, Housekeeping, Icon, Keeps, Offers, Reaches, Rights, Schema,
    SchemaStep, Setting, Surfaces, ToolIn, Words,
};

pub static WEATHER: Feature = Feature {
    id: "weather",
    about: &Words::new(
        "Weather forecasts: weather.forecast gives each day's highest and lowest temperature, \
precipitation and a summary, in metric or imperial units, for a place.",
    ),
    offers: Offers {
        actions: &[Action {
            id: "forecast",
            about: Words::new(
                "Forecast in metric (°C, mm) or imperial (°F, inches): place found, weather now, \
each day's date, max/min, precipitation, summary.",
            ),
            does: Does::Read,
            surfaces: Surfaces {
                tool: Some(ToolIn::AnyRun),
                command: None,
            },
            run: sesh_gateway_core::typed!(forecast),
        }],
        cards: &[CardDecl {
            id: cards::FORECAST,
            icon: Icon::PartlyCloudyDay,
            label: cards::LABEL,
            lifetime: Lifetime(store::KEPT),
            draw: cards::draw,
            buttons: &[],
            opens: &[],
            fixtures: cards::fixtures,
            forecast: true,
            map: false,
            outs: &[],
        }],
        settings: &[Setting {
            key: UNITS,
            about: Words::new(
                "The units of a forecast asked with none: 0 for metric (°C, mm), 1 for imperial (°F, inches).",
            ),
            default: 0.0,
            min: 0.0,
            max: 1.0,
        }],
        ..Offers::NONE
    },
    reaches: Reaches {
        outside: &[
            client::OPEN_METEO,
            sesh_gateway_core::seams::geocode::NOMINATIM,
        ],
        // Where they last were, when they name no place (specs/124 FR-030).
        location: true,
        ..Reaches::NONE
    },
    keeps: Keeps {
        schema: Schema {
            steps: &[SchemaStep {
                n: 1,
                sql: include_str!("schema.sql"),
            }],
            owner_tables: &["weather_shown"],
            grants: &[Rights::all("TABLE weather_shown")],
        },
        ..Keeps::NONE
    },
    hooks: Hooks {
        housekeeping: Some(Housekeeping {
            every_secs: 3600,
            run: sweep,
        }),
        ..Hooks::NONE
    },
    ..Feature::NONE
};

/// The setting for the units of a forecast asked with none, named as
/// the argument is. A number, as every setting is: 0 is metric and only
/// 1 is imperial.
const UNITS: &str = "units";

/// The units a forecast's numbers are in: how they are written, not a
/// scope (specs/050).
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Metric,
    Imperial,
}

/// `forecast`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Forecast {
    /// Address, town or postcode; where they are now if left out.
    #[schemars(length(min = 1, max = 200))]
    pub place: Option<String>,
    /// With longitude, in place of `place`.
    #[schemars(range(min = -90.0, max = 90.0))]
    pub latitude: Option<f64>,
    #[schemars(range(min = -180.0, max = 180.0))]
    pub longitude: Option<f64>,
    /// Days from today (3 if left out).
    #[schemars(range(min = 1, max = 7))]
    pub days: Option<u64>,
    /// The household's if left out.
    pub units: Option<Units>,
    /// Only if they asked about the weather.
    pub card: Option<bool>,
}

const WHERE: Words =
    Words::new("Give a place, or both latitude and longitude, not both; nothing was asked.");
const NOWHERE: Words = Words::new(
    "Where they are isn't known (location is off or none was taken); ask them for a place.",
);

fn forecast<'a>(cx: &'a mut Cx<'_>, args: Forecast) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let place = args.place.as_deref().map(str::trim);
        let mut here = None;
        let (lat, lon, found) = match (place, args.latitude, args.longitude) {
            (Some(p), None, None) if !p.is_empty() => {
                let f = client::locate(cx, p).await?;
                (f.latitude, f.longitude, Some(f.name))
            }
            (None, Some(lat), Some(lon)) => (lat, lon, None),
            (None, None, None) => {
                let l = cx.whereabouts().await.ok_or(Refusal::Invalid(NOWHERE))?;
                here = Some(l.said(cx.now));
                (l.lat, l.lon, l.town.clone())
            }
            _ => return Err(Refusal::Invalid(WHERE)),
        };
        let days = args.days.unwrap_or(3);
        let units = args.units.unwrap_or(if cx.settings.get(UNITS) == 1.0 {
            Units::Imperial
        } else {
            Units::Metric
        });
        let (mut result, mut shown) = client::forecast(cx, lat, lon, days, units).await?;
        if let Some(name) = found {
            result["place"] = Value::String(name.clone());
            shown.place = Some(name);
        }
        if let Some(h) = here {
            result["location"] = h;
        }
        // A card only when the agent asks for one, which it does when the
        // person asked about the weather (specs/097 FR-001): a forecast
        // checked along the way shows nothing and keeps nothing.
        if args.card != Some(true) {
            return Ok(Outcome::result(result));
        }
        // Every outside call is made: now what its card shows is kept.
        let id = sesh_core::util::random_hex(16)
            .map_err(|_| Refusal::Unavailable(Words::new("No id could be made; no forecast.")))?;
        let asked = store::Asked {
            run: cx.run.as_ref().map(|r| r.id.0),
            latitude: lat,
            longitude: lon,
            imperial: matches!(units, Units::Imperial),
            days: days as i32,
        };
        let id = store::keep(&cx.rows, &id, &asked, &shown, cx.now).await?;
        Ok(Outcome::with(
            result,
            vec![Effect::Show(CardRef::about(cards::FORECAST, id))],
        ))
    })
}

/// Housekeeping: what a card showed goes a day after it was read.
fn sweep<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        store::sweep(&cx.rows, cx.now).await?;
        Ok(())
    })
}
