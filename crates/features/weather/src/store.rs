//! weather's statements (specs/097): what a forecast's card was asked
//! for and showed, kept a day, through `cx.rows`, in the action's or the
//! draw's one transaction. The owner
//! is the transaction's: no statement names one, and row-level security
//! shows each the owner's rows only.

use super::client::Shown;
use sesh_gateway_core::cx::Refusal;
use sesh_gateway_core::data::{self, Rows};

/// How long a forecast's card can be drawn, in seconds: a day.
pub const KEPT: i64 = 86_400;

/// One question, as the action asked it.
pub struct Asked {
    pub run: Option<i64>,
    pub latitude: f64,
    pub longitude: f64,
    pub imperial: bool,
    pub days: i32,
}

/// Keeps what a forecast's card shows, and gives its id: a new one, or,
/// for the same question again in the same run, the one it had, with
/// what it shows replaced.
pub async fn keep(
    rows: &Rows<'_>,
    id: &str,
    a: &Asked,
    shown: &Shown,
    now: i64,
) -> Result<String, Refusal> {
    let json = serde_json::to_string(shown).map_err(|_| {
        Refusal::Unavailable(sesh_gateway_core::declare::Words::new(
            "The forecast could not be kept for its card.",
        ))
    })?;
    let r = rows
        .query_one(
            "INSERT INTO weather_shown (id, run, latitude, longitude, imperial, days, shown, made_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::text::jsonb, $8) \
             ON CONFLICT (owner, run, latitude, longitude, imperial, days) WHERE run IS NOT NULL \
             DO UPDATE SET shown = EXCLUDED.shown, made_at = EXCLUDED.made_at RETURNING id",
            &[
                &id,
                &a.run,
                &a.latitude,
                &a.longitude,
                &a.imperial,
                &a.days,
                &json,
                &now,
            ],
        )
        .await?;
    Ok(data::col(&r, "id")?)
}

/// What the card `id` was asked for, what it showed and when that was
/// read; none if it is gone, too old, or not this owner's.
pub async fn shown(rows: &Rows<'_>, id: &str, now: i64) -> Result<Option<Kept>, Refusal> {
    let Some(r) = rows
        .query_opt(
            "SELECT shown::text AS shown, made_at, latitude, longitude, imperial, days \
             FROM weather_shown WHERE id = $1 AND made_at > $2",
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
        read: data::col(&r, "made_at")?,
        asked: Asked {
            run: None,
            latitude: data::col(&r, "latitude")?,
            longitude: data::col(&r, "longitude")?,
            imperial: data::col(&r, "imperial")?,
            days: data::col(&r, "days")?,
        },
    }))
}

/// A card's row: what was asked (its run left out), what it showed, and
/// when that was read.
pub struct Kept {
    pub asked: Asked,
    pub shown: Shown,
    pub read: i64,
}

/// Removes what was read more than a day ago.
pub async fn sweep(rows: &Rows<'_>, now: i64) -> Result<u64, Refusal> {
    Ok(rows
        .execute(
            "DELETE FROM weather_shown WHERE made_at <= $1",
            &[&(now - KEPT)],
        )
        .await?)
}
