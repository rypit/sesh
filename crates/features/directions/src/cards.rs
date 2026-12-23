//! directions' card (specs/098, ADR 0095, ADR 0096): a route as the
//! person sees it, drawn from what the route kept for it, in the card
//! model's one block for it, with the buttons that hand it to a maps
//! app. The places and roads are the only outside text; every other word
//! is directions' own, every number typed, every icon from the closed
//! set.

use super::client::{self, Found};
use super::store::{self, Shown};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::Out;
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use sesh_gateway_core::cards::model::{Action, Block, Card, Route, Style, Target, Turn};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};

pub const LABEL: Words = Words::new("Directions");
/// The card's id.
pub const ROUTE: &str = "route";
/// Whose route and data they are (OpenStreetMap's licence asks for it).
const SOURCE: &str = "Route by OSRM, data by OpenStreetMap · ";

/// The buttons that open the route in a maps app (ADR 0096): each runs
/// `open`, and opens only its app's own address.
pub const OUTS: &[Out] = &[
    Out {
        verb: "apple",
        action: "open",
        origins: &["https://maps.apple.com/"],
    },
    Out {
        verb: "google",
        action: "open",
        origins: &["https://www.google.com/maps/"],
    },
    Out {
        verb: "waze",
        action: "open",
        origins: &["https://waze.com/ul"],
    },
];

/// A place's name as Nominatim gives it, in parts: a house number joined
/// to its street ("418, Elm Street" is "418 Elm Street"). Coordinates
/// stay whole.
fn parts(name: &str) -> Vec<String> {
    if super::coordinates(name).is_some() {
        return vec![name.to_string()];
    }
    let mut out: Vec<String> = vec![];
    let mut number = None;
    for p in name.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(n) = number.take() {
            out.push(format!("{n} {p}"));
        } else if p.len() <= 8 && p.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            number = Some(p.to_string());
        } else {
            out.push(p.to_string());
        }
    }
    out.extend(number);
    out
}

/// What a place is called, short: its first part.
pub fn short(name: &str) -> String {
    parts(name).into_iter().next().unwrap_or_default()
}

/// A step as the card shows it: its arrow, its words with the road (or,
/// arriving, where to) as outside text, and how far it goes.
fn turn(s: &client::Step, to: &str, imperial: bool) -> Turn {
    let mut said = Line::from(client::lead(s));
    if s.kind == "arrive" {
        said = said.then(Outside::new(to, 200));
    } else if !s.road.is_empty() {
        said = said.then(Outside::new(&s.road, 200));
    }
    if let Some(side) = client::side(s) {
        said = said.then(side);
    }
    Turn {
        icon: client::icon(s),
        said,
        far: (s.kind != "arrive").then(|| client::far(s.metres, imperial)),
    }
}

/// How long, in whole minutes, at least one.
pub fn minutes(seconds: f64) -> u32 {
    ((seconds / 60.0).round() as u32).max(1)
}

/// The card for a route: `made` when it was asked, `now` when it is
/// drawn (the arrival is now plus its minutes, as no traffic is counted).
pub fn card(s: &Shown, walk: bool, imperial: bool, made: i64, now: i64) -> Card {
    let f: &Found = &s.found;
    let to = parts(&s.to);
    let heading = to.first().cloned().unwrap_or_default();
    let mut under = Line::new();
    // Under the name, its street address when it has one: a place's
    // other parts are districts and wards as often as towns.
    if let Some(street) = to
        .iter()
        .skip(1)
        .find(|p| p.starts_with(|c: char| c.is_ascii_digit()))
    {
        under = under.then(Outside::new(street, 200)).then(" · ");
    }
    under = under.then("from ").then(Outside::new(&short(&s.from), 200));
    let (mode, icon) = if walk {
        (Words::new("Walking"), Icon::DirectionsWalk)
    } else {
        (Words::new("Driving"), Icon::DirectionsCar)
    };
    let said = Line::from(Words::fill(
        "{} · {} · arrive {}",
        vec![
            Slot::Words(client::far(f.metres, imperial)),
            Slot::Words(mode),
            Slot::Time(Time::new(now + f.seconds.round() as i64, TimeStyle::Clock)),
        ],
    ));
    let steps: Vec<Turn> = f
        .steps
        .iter()
        .map(|st| turn(st, &heading, imperial))
        .collect();
    let steps_title = match steps.len() {
        1 => Words::new("1 step"),
        n => Words::fill("{} steps", vec![Slot::Num(n as i64)]),
    };
    let button = |verb: &'static str, label: &'static str| Action {
        verb,
        label: Words::new(label),
        style: Style::Alt,
        target: Target::Out,
    };
    let mut buttons = vec![
        button("apple", "Apple Maps"),
        button("google", "Google Maps"),
    ];
    // Waze only drives.
    if !walk {
        buttons.push(button("waze", "Waze"));
    }
    Card::new(Icon::Directions, LABEL)
        .with(Block::Route(Route {
            to: Outside::new(&heading, 200),
            under,
            minutes: minutes(f.seconds),
            icon,
            said,
            quiet: (!walk).then(|| Line::from("No live traffic")),
            line: f.line.clone(),
            dotted: walk,
            steps_title,
            steps,
            open: false,
        }))
        .with(Block::Buttons {
            actions: buttons,
            expires: None,
        })
        .with(Block::Note(Line::from(SOURCE).then(Words::fill(
            "{}",
            vec![Slot::Time(Time::new(made, TimeStyle::DateTime))],
        ))))
}

/// The card `route`, about the id a route gave it, as its owner; gone
/// after a day. What was asked, not asked again: the route is kept.
pub fn draw<'a>(cx: &'a mut Cx<'_>, about: Option<String>) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let id = about.ok_or(Refusal::NotFound)?;
        let kept = store::shown(&cx.rows, &id, cx.now)
            .await?
            .ok_or(Refusal::NotFound)?;
        Ok(card(
            &kept.shown,
            kept.asked.walk,
            kept.asked.imperial,
            kept.made,
            cx.now,
        ))
    })
}

// ---------------------------------------------------------------------------
// Fixtures: invented places and an invented route, asked just before the
// gallery's now.

/// When the fixtures were asked.
const MADE: i64 = sesh_gateway_core::cards::GALLERY_NOW - 120;

fn step(kind: &str, modifier: &str, road: &str, metres: f64, bearing: Option<f64>) -> client::Step {
    client::Step {
        kind: kind.into(),
        modifier: modifier.into(),
        exit: None,
        bearing,
        road: road.into(),
        metres,
    }
}

/// North up Elm Street, east along Main Street, north up Oak Avenue.
fn driven(t: &Texts) -> Found {
    Found {
        metres: 6759.2,
        seconds: 840.0,
        steps: vec![
            step("depart", "", &t.t("Elm St"), 1448.4, Some(0.0)),
            step("turn", "right", &t.t("Main St"), 4506.2, None),
            step("turn", "left", &t.t("Oak Ave"), 643.7, None),
            step("turn", "right", &t.t("Riverside Library"), 160.9, None),
            step("arrive", "right", "", 0.0, None),
        ],
        line: vec![
            (-77.3060, 38.8460),
            (-77.3060, 38.8551),
            (-77.2902, 38.8551),
            (-77.2902, 38.8600),
        ],
    }
}

/// Along the path through the park.
fn walked(t: &Texts) -> Found {
    Found {
        metres: 3057.8,
        seconds: 2280.0,
        steps: vec![
            step("depart", "", &t.t("Elm St"), 640.0, Some(0.0)),
            step(
                "turn",
                "slight right",
                &t.t("Fairview Park path"),
                1850.0,
                None,
            ),
            step("turn", "left", &t.t("Oak Ave"), 567.8, None),
            step("arrive", "left", "", 0.0, None),
        ],
        line: vec![
            (-77.3060, 38.8460),
            (-77.3060, 38.8492),
            (-77.2985, 38.8492),
            (-77.2948, 38.8521),
            (-77.2902, 38.8540),
            (-77.2902, 38.8600),
        ],
    }
}

pub fn fixtures(t: &Texts) -> Vec<Fixture> {
    let shown = |found: Found| Shown {
        to: t.t("Riverside Library, 120, Oak Ave, Springfield, United States"),
        from: t.t("418, Elm St, Springfield, United States"),
        found,
    };
    let opened = |mut c: Card| {
        for b in &mut c.blocks {
            if let Block::Route(r) = b {
                r.open = true;
            }
        }
        c
    };
    let mut bare = shown(driven(t));
    bare.found.steps.clear();
    let now = sesh_gateway_core::cards::GALLERY_NOW;
    vec![
        Fixture {
            state: None,
            card: card(&shown(driven(t)), false, true, MADE, now),
        },
        Fixture {
            state: Some("steps"),
            card: opened(card(&shown(driven(t)), false, true, MADE, now)),
        },
        Fixture {
            state: Some("walk"),
            card: card(&shown(walked(t)), true, true, MADE, now),
        },
        Fixture {
            state: Some("no-steps"),
            card: card(&bare, false, false, MADE, now),
        },
    ]
}
