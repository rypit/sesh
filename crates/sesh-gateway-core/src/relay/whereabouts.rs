//! Where the person is (specs/124 contracts/app-api.md §2): their kept
//! location, its switch and Clear. The owner is the sign-in's; no route
//! takes an owner, and no answer or refusal holds a point.

use super::{Relay, json_body, refused, who};
use crate::whereabouts::Refused;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::sync::Arc;

fn whereabouts_refused(e: Refused) -> Response {
    match e {
        Refused::Off => refused(StatusCode::CONFLICT, "off"),
        Refused::Bad => refused(StatusCode::BAD_REQUEST, "body"),
        Refused::Down => refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

/// `GET /api/whereabouts`.
pub(super) async fn read(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.whereabouts_of(&s.owner).await {
        Ok(w) => axum::Json(json!({
            "zone": w.zone,
            "zone_given": w.zone_from.is_some(),
            "zone_from": w.zone_from.map(|f| match f {
                crate::whereabouts::From::Page => "browser",
                crate::whereabouts::From::Operator => "operator",
            }),
            "location_on": w.location_on,
            "location": w.location.map(|l| json!({
                "lat": l.lat,
                "lon": l.lon,
                "accuracy_m": l.accuracy_m,
                "town": l.town,
                "taken": l.taken.rfc9557(),
            })),
        }))
        .into_response(),
        Err(e) => whereabouts_refused(e),
    }
}

/// `POST /api/whereabouts` `{lat, lon, accuracy}`.
pub(super) async fn keep(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(body) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let num = |k: &str| body.get(k).and_then(Value::as_f64);
    let (Some(lat), Some(lon), Some(acc)) = (num("lat"), num("lon"), num("accuracy")) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    match r.kernel.keep_location(&s.owner, lat, lon, acc).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => whereabouts_refused(e),
    }
}

/// `DELETE /api/whereabouts/location`: Clear, the switch stays on.
pub(super) async fn clear(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.clear_location(&s.owner, true).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => whereabouts_refused(e),
    }
}

/// `PUT /api/whereabouts/location_on` `{on}`: off clears in the same step.
pub(super) async fn switch(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(body) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(on) = body.get("on").and_then(Value::as_bool) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let done = if on {
        r.kernel.location_on(&s.owner).await
    } else {
        r.kernel.clear_location(&s.owner, false).await
    };
    match done {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => whereabouts_refused(e),
    }
}
