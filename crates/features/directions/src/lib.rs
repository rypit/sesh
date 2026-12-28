//! Directions (specs/098, ADR 0094): an agent asks how to get from one
//! place to another, by car or on foot, and how long it takes.
//!
//! - One read for agents, `directions.route`, offered in any run. Each
//!   place is an address or name, looked up whole by the core's shared
//!   map lookup (`core::seams::geocode`, ADR 0051), or `lat,lon`, taken
//!   as it is; the destination first. There is no home (specs/053): the
//!   agent names where they start. The route comes from FOSSGIS's public
//!   OSRM servers on OpenStreetMap's data, with no key and no fallback
//!   (`client.rs`); the core keeps to their one request a second.
//! - Distances are metric or imperial: as the agent asks, else the
//!   operator's (`[features.directions] units`, 1), else metric.
//! - A person may ask for `per_day` routes a day (the operator's, 50 if
//!   unset), counted before any call and only for a route that was
//!   asked (`directions_asked`, the owner's alone; no place is kept).
//! - A route asked with `card: true`, which an agent sets when the
//!   person asked for directions, shows its card (ADR 0095): where to and
//!   from, the minutes, an interactive map over the route's own line, the
//!   steps under a fold, and buttons that open the route in Apple Maps,
//!   Google Maps or Waze (ADR 0096; Waze only drives). It is kept in
//!   `directions_shown`, the owner's alone, for a day; the same route
//!   again in a run shows the same card. One without shows and keeps
//!   nothing. The card names nothing in its address but an id.
//! - Neither a place's name nor any coordinate reaches the audit log.

#![forbid(unsafe_code)]

mod cards;
mod client;
mod store;
#[cfg(test)]
mod tests;

use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sesh_gateway_core::cards::{CardDecl, Lifetime};
use sesh_gateway_core::cx::{CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{
    Action, Does, Feature, Hooks, Housekeeping, Icon, Keeps, Offers, Reaches, Rights, Schema,
    SchemaStep, Setting, Surfaces, ToolIn, Words,
};
use sesh_gateway_core::seams::geocode::{self, Place};

pub static DIRECTIONS: Feature = Feature {
    id: "directions",
    about: &Words::new(
        "Directions: directions.route gives a route by car or on foot between two places, \
from OpenStreetMap, with its distance, minutes and steps.",
    ),
    offers: Offers {
        actions: &[
            Action {
                id: "route",
                about: Words::new(
                    "A route by car or on foot between two places, from OpenStreetMap: places found, \
distance, minutes (no traffic), steps.",
                ),
                does: Does::Read,
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: None,
                },
                run: sesh_gateway_core::typed!(route),
            },
            Action {
                id: "open",
                about: Words::new(
                    "The address that opens a shown route in Apple Maps, Google Maps or Waze.",
                ),
                does: Does::Read,
                // The card's buttons alone.
                surfaces: Surfaces {
                    tool: None,
                    command: None,
                },
                run: sesh_gateway_core::typed!(open),
            },
        ],
        cards: &[CardDecl {
            id: cards::ROUTE,
            icon: Icon::Directions,
            label: cards::LABEL,
            lifetime: Lifetime(store::KEPT),
            draw: cards::draw,
            buttons: &[],
            opens: &[],
            fixtures: cards::fixtures,
            forecast: false,
            map: true,
            outs: cards::OUTS,
        }],
        settings: &[
            Setting {
                key: UNITS,
                about: Words::new(
                    "The units of a route asked with none: 0 for metric (km), 1 for imperial (miles).",
                ),
                default: 0.0,
                min: 0.0,
                max: 1.0,
            },
            Setting {
                key: PER_DAY,
                about: Words::new("The most routes a person may ask for in a day."),
                default: 50.0,
                min: 1.0,
                max: 1000.0,
            },
        ],
        ..Offers::NONE
    },
    reaches: Reaches {
        outside: &[client::OSRM, geocode::NOMINATIM],
        // Where they last were, when they name no start (specs/124 FR-030).
        location: true,
        ..Reaches::NONE
    },
    keeps: Keeps {
        schema: Schema {
            steps: &[SchemaStep {
                n: 1,
                sql: include_str!("schema.sql"),
            }],
            owner_tables: &["directions_shown", "directions_asked"],
            grants: &[
                Rights::all("TABLE directions_shown"),
                Rights::all("TABLE directions_asked"),
            ],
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

const UNITS: &str = "units";
const PER_DAY: &str = "per_day";

/// How a route goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Drive,
    Walk,
}

/// The units a route's distances are in: how they are written.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Metric,
    Imperial,
}

/// `route`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Route {
    /// Address, place or `lat,lon` (`38.86,-77.29`).
    #[schemars(length(min = 1, max = 200))]
    pub to: String,
    /// Where they start, the same way; where they are now if left out.
    #[schemars(length(min = 1, max = 200))]
    pub from: Option<String>,
    /// drive if left out.
    pub mode: Option<Mode>,
    /// The household's if left out.
    pub units: Option<Units>,
    /// Only if they asked for directions.
    pub card: Option<bool>,
}

/// The app a button opens.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum App {
    Apple,
    Google,
    Waze,
}

/// `open`'s arguments: the card's route, and the button pressed.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    #[schemars(length(min = 32, max = 32))]
    pub about: String,
    /// The button pressed.
    pub verb: App,
}

const NO_PLACE: Words = Words::new(
    "No place matched that name; nothing was asked. Give an address, a place's name or lat,lon.",
);
const OUT_OF_RANGE: Words = Words::new(
    "A latitude is between -90 and 90 and a longitude between -180 and 180; nothing was asked.",
);
const ENOUGH: Words = Words::new(
    "You have asked for as many routes today as this household allows; nothing was asked.",
);
const NOWHERE: Words = Words::new(
    "Where they are isn't known (location is off or none was taken); ask where they start.",
);
const NO_WAZE: Words = Words::new("Waze only drives; this route is on foot.");
/// The most steps the agent's result carries.
const STEPS_SAID: usize = 30;

/// `lat,lon`, as two numbers with a comma between: in range, or not;
/// none when it isn't two numbers.
pub fn coordinates(s: &str) -> Option<Result<(f64, f64), ()>> {
    let (a, b) = s.split_once(',')?;
    let (lat, lon) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    Some(
        (lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0)
            .then_some((lat, lon))
            .ok_or(()),
    )
}

/// Where a place is, and what it is called: coordinates as they are, a
/// name by the shared map lookup's first match with coordinates.
async fn place(cx: &Cx<'_>, s: &str) -> Result<((f64, f64), String), Refusal> {
    let s = s.trim();
    match coordinates(s) {
        Some(Ok((lat, lon))) => return Ok(((lat, lon), format!("{lat:.5}, {lon:.5}"))),
        Some(Err(())) => return Err(Refusal::Invalid(OUT_OF_RANGE)),
        None => {}
    }
    if s.is_empty() {
        return Err(Refusal::Invalid(NO_PLACE));
    }
    match geocode::first(cx, s).await? {
        Some(Place { name, at: Some(at) }) => Ok((at, name)),
        _ => Err(Refusal::Invalid(NO_PLACE)),
    }
}

fn route<'a>(cx: &'a mut Cx<'_>, args: Route) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        // The day's limit, before any call (FR-006).
        let limit = cx.settings.get(PER_DAY).round() as i64;
        if store::asked_today(&cx.rows, cx.now).await? >= limit {
            return Err(Refusal::Invalid(ENOUGH));
        }
        let (to, to_name) = place(cx, &args.to).await?;
        let mut here = None;
        let (from, from_name) = match args.from.as_deref() {
            Some(f) => place(cx, f).await?,
            None => {
                let l = cx.whereabouts().await.ok_or(Refusal::Invalid(NOWHERE))?;
                here = Some(l.said(cx.now));
                let name = l
                    .town
                    .clone()
                    .unwrap_or_else(|| "where they last were".into());
                ((l.lat, l.lon), name)
            }
        };
        let mode = args.mode.unwrap_or(Mode::Drive);
        let imperial = match args.units {
            Some(Units::Imperial) => true,
            Some(Units::Metric) => false,
            None => cx.settings.get(UNITS) == 1.0,
        };
        let found = client::route(cx, mode, from, to).await?;
        // Every outside call is made: now it counts, and what its card
        // shows is kept.
        store::count(&cx.rows, cx.now).await?;
        let to_short = cards::short(&to_name);
        let mut steps: Vec<Value> = found
            .steps
            .iter()
            .take(STEPS_SAID)
            .map(|s| {
                let mut t = client::lead(s).text();
                if s.kind == "arrive" {
                    t.push_str(&to_short);
                } else {
                    t.push_str(&s.road);
                }
                if let Some(side) = client::side(s) {
                    t.push_str(&side.text());
                }
                if s.kind != "arrive" {
                    t.push_str(&format!(" ({})", client::far(s.metres, imperial).text()));
                }
                Value::String(t)
            })
            .collect();
        let mut result = json!({
            "to": to_name,
            "from": from_name,
            "mode": mode,
            "units": if imperial { "imperial" } else { "metric" },
        });
        let tenths = |x: f64| (x * 10.0).round() / 10.0;
        if imperial {
            result["miles"] = json!(tenths(found.metres / 1609.344));
        } else {
            result["km"] = json!(tenths(found.metres / 1000.0));
        }
        result["minutes"] = json!(cards::minutes(found.seconds));
        result["traffic"] = json!("none");
        result["steps"] = Value::Array(std::mem::take(&mut steps));
        if found.steps.len() > STEPS_SAID {
            result["more_steps"] = json!(found.steps.len() - STEPS_SAID);
        }
        if let Some(h) = here {
            result["location"] = h;
        }
        result["source"] = json!("OSRM, OpenStreetMap");
        // A card only when the agent asks for one, which it does when the
        // person asked for directions (FR-005).
        if args.card != Some(true) {
            return Ok(Outcome::result(result));
        }
        let id = sesh_core::util::random_hex(16)
            .map_err(|_| Refusal::Unavailable(Words::new("No id could be made; no route.")))?;
        let asked = store::Asked {
            run: cx.run.as_ref().map(|r| r.id.0),
            walk: mode == Mode::Walk,
            imperial,
            from,
            to,
        };
        let shown = store::Shown {
            to: to_name,
            from: from_name,
            found: client::Found {
                line: client::thin(&found.line, 400),
                ..found
            },
        };
        let id = store::keep(&cx.rows, &id, &asked, &shown, cx.now).await?;
        Ok(Outcome::with(
            result,
            vec![Effect::Show(CardRef::about(cards::ROUTE, id))],
        ))
    })
}

/// A shown route's address in the app whose button was pressed, built
/// from the kept coordinates alone (ADR 0096 d3). The core opens it only
/// under that button's declared origin.
fn open<'a>(cx: &'a mut Cx<'_>, args: Open) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let kept = store::shown(&cx.rows, &args.about, cx.now)
            .await?
            .ok_or(Refusal::NotFound)?;
        let a = &kept.asked;
        let at = |(lat, lon): (f64, f64)| format!("{lat:.5},{lon:.5}");
        let (from, to) = (at(a.from), at(a.to));
        let address = match args.verb {
            App::Apple => format!(
                "https://maps.apple.com/?saddr={from}&daddr={to}&dirflg={}",
                if a.walk { "w" } else { "d" }
            ),
            App::Google => format!(
                "https://www.google.com/maps/dir/?api=1&origin={from}&destination={to}&travelmode={}",
                if a.walk { "walking" } else { "driving" }
            ),
            App::Waze if a.walk => return Err(Refusal::Invalid(NO_WAZE)),
            App::Waze => format!("https://waze.com/ul?ll={to}&navigate=yes"),
        };
        Ok(Outcome::result(json!({ "address": address })))
    })
}

/// Housekeeping: routes go a day after they were asked, and old days'
/// counts go.
fn sweep<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        store::sweep(&cx.rows, cx.now).await?;
        Ok(())
    })
}
