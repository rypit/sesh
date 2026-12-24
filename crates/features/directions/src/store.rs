//! directions' statements (specs/098): a route kept a day for its card,
//! and a day's count, through `cx.rows`, in the action's or the draw's
//! one transaction. The owner is the transaction's: no statement names
//! one, and row-level security shows each the owner's rows only.

use super::client::Found;
use serde::{Deserialize, Serialize};
use sesh_gateway_core::cx::Refusal;
use sesh_gateway_core::data::{self, Rows};
use sesh_gateway_core::declare::Words;

/// How long a route's card can be drawn, in seconds: a day.
pub const KEPT: i64 = 86_400;
/// A day, for the count.
const DAY: i64 = 86_400;

/// What a route's card shows: the places found and the route.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shown {
    pub to: String,
    pub from: String,
    pub found: Found,
}

/// One route, as the action asked it: the run, the mode and units, and
/// the two ends (latitude, longitude).
pub struct Asked {
    pub run: Option<i64>,
    pub walk: bool,
    pub imperial: bool,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

/// Keeps what a route's card shows, and gives its id: a new one, or, for
/// the same route again in the same run, the one it had.
pub async fn keep(
    rows: &Rows<'_>,
    id: &str,
    a: &Asked,
    shown: &Shown,
    now: i64,
) -> Result<String, Refusal> {
    let json = serde_json::to_string(shown).map_err(|_| {
        Refusal::Unavailable(Words::new("The route could not be kept for its card."))
    })?;
    let r = rows
        .query_one(
            "INSERT INTO directions_shown (id, run, walk, imperial, from_lat, from_lon, to_lat, \
             to_lon, shown, made_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::jsonb, $10) \
             ON CONFLICT (owner, run, walk, imperial, from_lat, from_lon, to_lat, to_lon) \
             WHERE run IS NOT NULL \
             DO UPDATE SET shown = EXCLUDED.shown, made_at = EXCLUDED.made_at RETURNING id",
            &[
                &id,
                &a.run,
                &a.walk,
                &a.imperial,
                &a.from.0,
                &a.from.1,
                &a.to.0,
                &a.to.1,
                &json,
                &now,
            ],
        )
        .await?;
    Ok(data::col(&r, "id")?)
}

/// A card's row: what was asked (its run left out), what it showed, and
/// when.
pub struct Kept {
    pub asked: Asked,
    pub shown: Shown,
    pub made: i64,
}

/// The route the card `id` shows; none if it is gone, too old, or not
/// this owner's.
pub async fn shown(rows: &Rows<'_>, id: &str, now: i64) -> Result<Option<Kept>, Refusal> {
    let Some(r) = rows
        .query_opt(
            "SELECT shown::text AS shown, made_at, walk, imperial, from_lat, from_lon, to_lat, \
             to_lon FROM directions_shown WHERE id = $1 AND made_at > $2",
            &[&id, &(now - KEPT)],
        )
        .await?
    else {
        return Ok(None);
    };
    let text: String = data::col(&r, "shown")?;
    let Ok(shown) = serde_json::from_str(&text) else {
        return Ok(None);
    };
    Ok(Some(Kept {
        shown,
        made: data::col(&r, "made_at")?,
        asked: Asked {
            run: None,
            walk: data::col(&r, "walk")?,
            imperial: data::col(&r, "imperial")?,
            from: (data::col(&r, "from_lat")?, data::col(&r, "from_lon")?),
            to: (data::col(&r, "to_lat")?, data::col(&r, "to_lon")?),
        },
    }))
}

/// How many routes the owner asked for today.
pub async fn asked_today(rows: &Rows<'_>, now: i64) -> Result<i64, Refusal> {
    let r = rows
        .query_opt(
            "SELECT n::bigint AS n FROM directions_asked WHERE day = $1",
            &[&(now / DAY)],
        )
        .await?;
    Ok(match r {
        Some(r) => data::col(&r, "n")?,
        None => 0,
    })
}

/// One more route today.
pub async fn count(rows: &Rows<'_>, now: i64) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO directions_asked (day, n) VALUES ($1, 1) \
         ON CONFLICT (owner, day) DO UPDATE SET n = directions_asked.n + 1",
        &[&(now / DAY)],
    )
    .await?;
    Ok(())
}

/// Removes routes made more than a day ago, and days before yesterday.
pub async fn sweep(rows: &Rows<'_>, now: i64) -> Result<u64, Refusal> {
    let a = rows
        .execute(
            "DELETE FROM directions_shown WHERE made_at <= $1",
            &[&(now - KEPT)],
        )
        .await?;
    let b = rows
        .execute(
            "DELETE FROM directions_asked WHERE day < $1",
            &[&(now / DAY - 1)],
        )
        .await?;
    Ok(a + b)
}
