//! directions' seam (constitution VIII; ADR 0094): the one module that
//! holds OSRM's address or speaks its API, reached through the core's
//! `cx.outside` only. It asks FOSSGIS's public OSRM servers, which
//! openstreetmap.org's own directions use, for one route between two
//! points, by car or on foot, with its shape and its steps, and maps
//! them. No key, and no fallback: when the service refuses or fails, the
//! action says so. The core keeps to the server's one request a second
//! (`gap_ms`). A reply is read whole under its limit by the core, never
//! cut.
//!
//! A road's name was written by others: it is data, never an
//! instruction (constitution VI).

use super::Mode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Hosts, Icon, Outside, Words};
use sesh_gateway_core::outside::Req;

/// FOSSGIS's OSRM, unless the operator puts it elsewhere (a test stack's
/// fakes, or their own server).
pub const OSRM: Outside = Outside {
    component: "osrm",
    hosts: Hosts::At("https://routing.openstreetmap.de"),
    reply_max: 4 << 20,
    secs: 20,
    // Its usage policy: at most one request a second (ADR 0094).
    gap_ms: 1000,
    tools: &[],
    services: &[],
};

const FAILED: Words = Words::new("The route service answered with an error; no route.");
const NO_ROUTE: Words = Words::new("No route was found between those places.");
const UNREADABLE: Words = Words::new("The route service sent a route that could not be read.");

/// The most steps a route keeps.
pub const STEPS_MAX: usize = 100;

/// One step as OSRM gives it: what to do (its maneuver's type and
/// modifier, a roundabout's exit, the way it heads off), the road it
/// goes onto (others wrote it), and how far it goes, in metres.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub kind: String,
    pub modifier: String,
    pub exit: Option<u32>,
    pub bearing: Option<f64>,
    pub road: String,
    pub metres: f64,
}

/// A route as OSRM found it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub metres: f64,
    pub seconds: f64,
    pub steps: Vec<Step>,
    /// Its shape, (longitude, latitude), start first.
    pub line: Vec<(f64, f64)>,
}

/// The path for a route by `mode` from `from` to `to`, each (latitude,
/// longitude): OSRM takes longitude first. FOSSGIS serves each profile
/// under its own prefix; the service's own segment is `driving` for all.
pub fn path(mode: Mode, from: (f64, f64), to: (f64, f64)) -> String {
    let profile = match mode {
        Mode::Drive => "routed-car",
        Mode::Walk => "routed-foot",
    };
    format!(
        "/{profile}/route/v1/driving/{:.6},{:.6};{:.6},{:.6}",
        from.1, from.0, to.1, to.0
    )
}

/// The route's query: its whole shape as points, and its steps.
pub const QUERY: &[(&str, &str)] = &[
    ("overview", "full"),
    ("geometries", "geojson"),
    ("steps", "true"),
    ("alternatives", "false"),
];

/// One route by `mode` from `from` to `to` (each latitude, longitude).
pub async fn route(
    cx: &Cx<'_>,
    mode: Mode,
    from: (f64, f64),
    to: (f64, f64),
) -> Result<Found, Refusal> {
    let r = cx
        .outside
        .call(OSRM.component, &path(mode, from, to), QUERY, Req::default())
        .await?;
    // OSRM says why it found no route in its body, with a 400.
    let body = r.json();
    match body.as_ref().and_then(|b| b["code"].as_str()) {
        Some("Ok") if r.success() => read(body.as_ref().unwrap_or(&Value::Null)),
        Some("NoRoute" | "NoSegment") => Err(Refusal::Outside(NO_ROUTE)),
        _ => Err(Refusal::Outside(FAILED)),
    }
}

/// The first route of an answer whose code is `Ok`: its distance, time,
/// shape and steps. None, or one that can't be read, is refused.
pub fn read(body: &Value) -> Result<Found, Refusal> {
    let r = &body["routes"][0];
    let (Some(metres), Some(seconds)) = (r["distance"].as_f64(), r["duration"].as_f64()) else {
        return Err(Refusal::Outside(
            if body["routes"].as_array().is_some_and(Vec::is_empty) {
                NO_ROUTE
            } else {
                UNREADABLE
            },
        ));
    };
    let line: Vec<(f64, f64)> = r["geometry"]["coordinates"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
        .filter(|(lon, lat)| lon.abs() <= 180.0 && lat.abs() <= 90.0)
        .collect();
    if line.is_empty() || !metres.is_finite() || !seconds.is_finite() {
        return Err(Refusal::Outside(UNREADABLE));
    }
    let steps = r["legs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .flat_map(|leg| leg["steps"].as_array().cloned().unwrap_or_default())
        .take(STEPS_MAX)
        .map(|s| {
            let m = &s["maneuver"];
            let name = s["name"].as_str().unwrap_or_default().trim();
            let road = if name.is_empty() {
                s["ref"].as_str().unwrap_or_default().trim()
            } else {
                name
            };
            Step {
                kind: m["type"].as_str().unwrap_or_default().to_string(),
                modifier: m["modifier"].as_str().unwrap_or_default().to_string(),
                exit: m["exit"].as_u64().and_then(|e| u32::try_from(e).ok()),
                bearing: m["bearing_after"].as_f64(),
                road: road.chars().take(200).collect(),
                metres: s["distance"].as_f64().unwrap_or(0.0).max(0.0),
            }
        })
        .collect();
    Ok(Found {
        metres: metres.max(0.0),
        seconds: seconds.max(0.0),
        steps,
        line,
    })
}

/// What a step says, before its road (or, arriving, before where to):
/// the gateway's words, and whether the road follows them.
pub fn lead(s: &Step) -> Words {
    let onto = !s.road.is_empty();
    let pick =
        |with: &'static str, without: &'static str| Words::new(if onto { with } else { without });
    let m = s.modifier.as_str();
    match s.kind.as_str() {
        "depart" => {
            const HEADS: [(&str, &str); 8] = [
                ("Head north on ", "Head north"),
                ("Head northeast on ", "Head northeast"),
                ("Head east on ", "Head east"),
                ("Head southeast on ", "Head southeast"),
                ("Head south on ", "Head south"),
                ("Head southwest on ", "Head southwest"),
                ("Head west on ", "Head west"),
                ("Head northwest on ", "Head northwest"),
            ];
            let i = s
                .bearing
                .filter(|b| b.is_finite())
                .map(|b| (((b.rem_euclid(360.0) + 22.5) / 45.0) as usize) % 8)
                .unwrap_or(0);
            pick(HEADS[i].0, HEADS[i].1)
        }
        "arrive" => Words::new("Arrive at "),
        "roundabout" | "rotary" => match s.exit {
            Some(n) if onto => Words::fill(
                "At the roundabout, take exit {} onto ",
                vec![Slot::Num(i64::from(n))],
            ),
            Some(n) => Words::fill(
                "At the roundabout, take exit {}",
                vec![Slot::Num(i64::from(n))],
            ),
            None => pick(
                "At the roundabout, continue onto ",
                "Go round the roundabout",
            ),
        },
        "exit roundabout" | "exit rotary" => {
            pick("Leave the roundabout onto ", "Leave the roundabout")
        }
        "merge" => pick("Merge onto ", "Merge"),
        "on ramp" => pick("Take the ramp onto ", "Take the ramp"),
        "off ramp" => pick("Take the exit onto ", "Take the exit"),
        "fork" => match m {
            "left" | "slight left" | "sharp left" => pick("Keep left onto ", "Keep left"),
            _ => pick("Keep right onto ", "Keep right"),
        },
        _ => match m {
            "left" => pick("Turn left onto ", "Turn left"),
            "right" => pick("Turn right onto ", "Turn right"),
            "slight left" => pick("Turn slightly left onto ", "Turn slightly left"),
            "slight right" => pick("Turn slightly right onto ", "Turn slightly right"),
            "sharp left" => pick("Turn sharply left onto ", "Turn sharply left"),
            "sharp right" => pick("Turn sharply right onto ", "Turn sharply right"),
            "uturn" => pick("Make a U-turn onto ", "Make a U-turn"),
            _ => pick("Continue onto ", "Continue"),
        },
    }
}

/// Arriving, which side it is on.
pub fn side(s: &Step) -> Option<Words> {
    (s.kind == "arrive").then_some(())?;
    match s.modifier.as_str() {
        "left" | "slight left" | "sharp left" => Some(Words::new(", on the left")),
        "right" | "slight right" | "sharp right" => Some(Words::new(", on the right")),
        _ => None,
    }
}

/// A step's arrow.
pub fn icon(s: &Step) -> Icon {
    let m = s.modifier.as_str();
    match s.kind.as_str() {
        "arrive" => Icon::Flag,
        "depart" => Icon::Straight,
        "roundabout" | "rotary" | "exit roundabout" | "exit rotary" => Icon::RoundaboutRight,
        "merge" => Icon::Merge,
        "fork" if m.contains("left") => Icon::ForkLeft,
        "fork" => Icon::ForkRight,
        _ => match m {
            "left" => Icon::TurnLeft,
            "right" => Icon::TurnRight,
            "slight left" => Icon::TurnSlightLeft,
            "slight right" => Icon::TurnSlightRight,
            "sharp left" => Icon::TurnSharpLeft,
            "sharp right" => Icon::TurnSharpRight,
            "uturn" => Icon::UTurnLeft,
            _ => Icon::Straight,
        },
    }
}

/// A distance in metres as a person reads it: "4.2 mi" (or "500 ft"
/// under a tenth of a mile), "6.8 km" (or "160 m" under a kilometre).
pub fn far(metres: f64, imperial: bool) -> Words {
    if imperial {
        let miles = metres / 1609.344;
        if miles >= 0.095 {
            let tenths = (miles * 10.0).round() as i64;
            Words::fill(
                "{}.{} mi",
                vec![Slot::Num(tenths / 10), Slot::Num(tenths % 10)],
            )
        } else {
            let feet = ((metres * 3.28084 / 50.0).round() as i64).max(1) * 50;
            Words::fill("{} ft", vec![Slot::Num(feet)])
        }
    } else if metres >= 995.0 {
        let tenths = (metres / 100.0).round() as i64;
        Words::fill(
            "{}.{} km",
            vec![Slot::Num(tenths / 10), Slot::Num(tenths % 10)],
        )
    } else {
        let m = ((metres / 10.0).round() as i64).max(1) * 10;
        Words::fill("{} m", vec![Slot::Num(m)])
    }
}

/// A line of at most `max` points with its shape kept: Douglas–Peucker,
/// its tolerance widened until it fits, each point to five places.
pub fn thin(line: &[(f64, f64)], max: usize) -> Vec<(f64, f64)> {
    let round = |(x, y): (f64, f64)| ((x * 1e5).round() / 1e5, (y * 1e5).round() / 1e5);
    if line.len() <= max.max(2) {
        return line.iter().copied().map(round).collect();
    }
    let mut tolerance = 1e-5;
    loop {
        let mut keep = vec![false; line.len()];
        keep[0] = true;
        keep[line.len() - 1] = true;
        let mut stack = vec![(0, line.len() - 1)];
        while let Some((a, b)) = stack.pop() {
            let (mut worst, mut at) = (0.0, 0);
            for i in a + 1..b {
                let d = off(line[i], line[a], line[b]);
                if d > worst {
                    (worst, at) = (d, i);
                }
            }
            if worst > tolerance {
                keep[at] = true;
                stack.push((a, at));
                stack.push((at, b));
            }
        }
        let kept: Vec<(f64, f64)> = line
            .iter()
            .zip(keep)
            .filter_map(|(p, k)| k.then_some(*p))
            .collect();
        if kept.len() <= max.max(2) {
            return kept.into_iter().map(round).collect();
        }
        tolerance *= 2.0;
    }
}

/// How far `p` is from the line through `a` and `b`, in degrees.
fn off(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn steps_are_said_in_the_gateways_words_with_their_arrows() {
        // plan D4: the words are the gateway's; the road follows them.
        let s = |kind: &str, modifier: &str, road: &str| Step {
            kind: kind.into(),
            modifier: modifier.into(),
            road: road.into(),
            ..Step::default()
        };
        let said = |st: &Step| lead(st).text();
        assert_eq!(said(&s("turn", "left", "Main")), "Turn left onto ");
        assert_eq!(said(&s("turn", "left", "")), "Turn left");
        assert_eq!(said(&s("end of road", "right", "Oak")), "Turn right onto ");
        assert_eq!(said(&s("new name", "straight", "Oak")), "Continue onto ");
        assert_eq!(said(&s("fork", "slight left", "I 66")), "Keep left onto ");
        assert_eq!(said(&s("off ramp", "right", "")), "Take the exit");
        assert_eq!(said(&s("turn", "uturn", "")), "Make a U-turn");
        assert_eq!(said(&s("mystery", "", "Elm")), "Continue onto ");
        let mut d = s("depart", "", "Elm");
        for (b, w) in [
            (0.0, "north"),
            (44.0, "northeast"),
            (90.0, "east"),
            (181.0, "south"),
            (350.0, "north"),
            (-90.0, "west"),
        ] {
            d.bearing = Some(b);
            assert_eq!(said(&d), format!("Head {w} on "), "{b}");
        }
        let mut r = s("roundabout", "right", "");
        r.exit = Some(3);
        assert_eq!(said(&r), "At the roundabout, take exit 3");
        assert_eq!(icon(&r), Icon::RoundaboutRight);
        assert_eq!(
            side(&s("arrive", "left", "")).map(|w| w.text()),
            Some(", on the left".into())
        );
        assert!(side(&s("arrive", "straight", "")).is_none());
        assert!(side(&s("turn", "left", "")).is_none());
        assert_eq!(icon(&s("turn", "sharp right", "")), Icon::TurnSharpRight);
        assert_eq!(icon(&s("arrive", "", "")), Icon::Flag);
        assert_eq!(icon(&s("fork", "left", "")), Icon::ForkLeft);
    }

    #[test]
    fn distances_are_said_as_people_read_them() {
        let t = |m: f64, imperial| far(m, imperial).text();
        assert_eq!(t(6759.2, true), "4.2 mi");
        assert_eq!(t(160.9, true), "0.1 mi");
        assert_eq!(t(100.0, true), "350 ft");
        assert_eq!(t(1.0, true), "50 ft");
        assert_eq!(t(6759.2, false), "6.8 km");
        assert_eq!(t(160.9, false), "160 m");
        assert_eq!(t(996.0, false), "1.0 km");
        assert_eq!(t(0.0, false), "10 m");
    }

    #[test]
    fn an_answer_is_read_whole_or_refused() {
        let ok = json!({"code": "Ok", "routes": [{"distance": 10.0, "duration": 5.0,
            "geometry": {"coordinates": [[1.0, 2.0], [1.0, 2.5], [400.0, 2.0], ["x", 1]]},
            "legs": [{"steps": [{"name": "", "ref": "A1", "distance": 3.0,
                "maneuver": {"type": "turn", "modifier": "left", "exit": 9}}]}]}]});
        let f = read(&ok).unwrap();
        assert_eq!(f.line, [(1.0, 2.0), (1.0, 2.5)]);
        assert_eq!(f.steps[0].road, "A1");
        assert_eq!(f.steps[0].exit, Some(9));
        assert!(read(&json!({"code": "Ok", "routes": []})).is_err());
        assert!(read(&json!({"code": "Ok", "routes": [{"distance": 1.0}]})).is_err());
        assert_eq!(
            path(Mode::Walk, (38.846, -77.306), (38.86, -77.29)),
            "/routed-foot/route/v1/driving/-77.306000,38.846000;-77.290000,38.860000"
        );
    }

    #[test]
    fn a_long_line_is_thinned_and_keeps_its_ends_and_its_corners() {
        // plan D8
        let mut line: Vec<(f64, f64)> = (0..1000).map(|i| (i as f64 * 1e-4, 0.0)).collect();
        line.extend((0..1000).map(|i| (0.1, i as f64 * 1e-4)));
        let t = thin(&line, 400);
        assert!(t.len() <= 400 && t.len() >= 3, "{}", t.len());
        assert_eq!(t[0], (0.0, 0.0));
        assert_eq!(*t.last().unwrap(), (0.1, 0.0999));
        assert!(
            t.contains(&(0.0999, 0.0)) || t.contains(&(0.1, 0.0)),
            "the corner"
        );
        let short = [(1.123456, 2.0), (3.0, 4.0)];
        assert_eq!(thin(&short, 400), [(1.12346, 2.0), (3.0, 4.0)]);
    }
}
