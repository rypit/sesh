//! Where each person is (specs/124, ADR 0118): their zone, the one their
//! browser last sent or the operator set, and their last known location,
//! kept in `whereabouts`, one row each under the owner policy. This
//! module is the only reader and writer of that table.
//!
//! - The zone is a name both jiff and this database know; with none the
//!   person is in UTC, and says so. `Conn::begin` reads it (through
//!   `sesh_enter`) so every time a transaction writes takes it.
//! - The location is one point, on by default, with no history: turning
//!   it off, or clearing it, removes it. It is never written to the audit
//!   log, the gateway's log, an effect or the person's folder.

use super::audit::{Entry, Outcome, Who};
use super::cx::Owner;
use super::data::{Error, Rows, Scope, col};
use super::kernel::Kernel;
use sesh_core::time::{At, known_zone};

/// Who set a person's zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// The person's own signed-in page (`X-Sesh-Zone`).
    Page,
    /// The operator (`sesh user set --zone`).
    Operator,
}

impl From {
    fn as_str(self) -> &'static str {
        match self {
            From::Page => "page",
            From::Operator => "operator",
        }
    }
}

/// A person's last known location.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: Option<i32>,
    /// The town the map service names for it, when it named one.
    pub town: Option<String>,
    /// When it was taken.
    pub taken: At,
}

/// Wider than this many metres, a place-based answer says it is
/// approximate (specs/124 edge cases).
pub const ROUGH_M: i32 = 1000;

impl Location {
    /// What a weather or map answer says of the location it used in place
    /// of a place named (FR-030, FR-031): that it is where they last were,
    /// its town, its age when over an hour, and whether it is rough. Never
    /// the point itself, which only the outside request carries.
    pub fn said(&self, now: i64) -> serde_json::Value {
        let mut v = serde_json::json!({ "from": "where they last were" });
        if let Some(t) = &self.town {
            v["town"] = serde_json::Value::String(t.clone());
        }
        if let Some(ago) = sesh_core::identity::ago(now - self.taken.secs()) {
            v["taken"] = serde_json::Value::String(ago);
        }
        if self.accuracy_m.is_some_and(|m| m > ROUGH_M) {
            v["approximate"] = serde_json::Value::Bool(true);
        }
        v
    }
}

/// What `whereabouts` holds for a person.
#[derive(Debug, Clone, PartialEq)]
pub struct Whereabouts {
    /// Their zone; UTC when none was given.
    pub zone: String,
    /// Who gave it; `None` when none was given.
    pub zone_from: Option<From>,
    /// Whether location is on (it is by default).
    pub location_on: bool,
    pub location: Option<Location>,
}

impl Whereabouts {
    fn none() -> Whereabouts {
        Whereabouts {
            zone: sesh_core::time::UTC.into(),
            zone_from: None,
            location_on: true,
            location: None,
        }
    }
}

/// How far a point may move before the town is looked up again.
pub const TOWN_KM: f64 = 1.0;

/// `owner`'s zone, read in a transaction of its own; UTC when it can't be.
pub(crate) async fn zone_of(k: &Kernel, owner: &Owner) -> String {
    let Ok(scope) = Scope::owner(owner.as_str()) else {
        return sesh_core::time::UTC.into();
    };
    let Ok(mut c) = k.pool.conn().await else {
        return sesh_core::time::UTC.into();
    };
    match c.begin(scope).await {
        Ok(tx) => {
            let z = tx.rows().zone().to_string();
            let _ = tx.rollback().await;
            z
        }
        Err(_) => sesh_core::time::UTC.into(),
    }
}

/// What the `Now:` line needs for `owner`: their zone when they gave one,
/// and the town of their last known location with when it was taken.
pub(crate) async fn for_now_line(
    k: &Kernel,
    owner: &Owner,
) -> (Option<String>, Option<(String, i64)>) {
    let Ok(scope) = Scope::owner(owner.as_str()) else {
        return (None, None);
    };
    let Ok(mut c) = k.pool.conn().await else {
        return (None, None);
    };
    let Ok(tx) = c.begin(scope).await else {
        return (None, None);
    };
    let w = read(&tx.rows()).await;
    let _ = tx.rollback().await;
    match w {
        Ok(w) => (
            w.zone_from.map(|_| w.zone.clone()),
            w.location.and_then(|l| l.town.map(|t| (t, l.taken.secs()))),
        ),
        Err(_) => (None, None),
    }
}

/// What `rows`' owner has in `whereabouts`.
pub async fn read(rows: &Rows<'_>) -> Result<Whereabouts, Error> {
    let Some(owner) = rows.owner() else {
        return Ok(Whereabouts::none());
    };
    let found = rows
        .query_opt(
            "SELECT zone, zone_from, location_on, lat, lon, accuracy_m, town, taken, taken_zone \
             FROM whereabouts WHERE owner = $1",
            &[&owner],
        )
        .await?;
    let Some(r) = found else {
        return Ok(Whereabouts::none());
    };
    let zone: Option<String> = col(&r, "zone")?;
    let from: Option<String> = col(&r, "zone_from")?;
    let lat: Option<f64> = col(&r, "lat")?;
    let lon: Option<f64> = col(&r, "lon")?;
    let taken: Option<i64> = col(&r, "taken")?;
    let taken_zone: Option<String> = col(&r, "taken_zone")?;
    let location = match (lat, lon, taken) {
        (Some(lat), Some(lon), Some(t)) => Some(Location {
            lat,
            lon,
            accuracy_m: col(&r, "accuracy_m")?,
            town: col(&r, "town")?,
            taken: taken_zone
                .as_deref()
                .and_then(|z| At::of(t, z))
                .unwrap_or_else(|| At::utc(t)),
        }),
        _ => None,
    };
    Ok(Whereabouts {
        zone: zone.unwrap_or_else(|| sesh_core::time::UTC.into()),
        zone_from: match from.as_deref() {
            Some("page") => Some(From::Page),
            Some("operator") => Some(From::Operator),
            _ => None,
        },
        location_on: col(&r, "location_on")?,
        location,
    })
}

/// Whether `name` is a zone both jiff and this database know.
async fn known_here(rows: &Rows<'_>, name: &str) -> Result<bool, Error> {
    if !known_zone(name) || name.len() > 64 {
        return Ok(false);
    }
    let r = rows
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1) AS known",
            &[&name],
        )
        .await?;
    col(&r, "known")
}

/// Makes `zone` the owner's, when it is a zone both jiff and this
/// database know and differs from theirs; whether it changed. Only the
/// person's page and the operator call it: no action of any feature
/// reaches it (FR-012).
pub async fn set_zone(rows: &Rows<'_>, zone: &str, from: From, now: i64) -> Result<bool, Error> {
    let Some(owner) = rows.owner() else {
        return Ok(false);
    };
    let had = read(rows).await?;
    if had.zone == zone && had.zone_from == Some(from) {
        return Ok(false);
    }
    if !known_here(rows, zone).await? {
        return Ok(false);
    }
    let set_zone = At::in_zone(now, zone).zone_col();
    rows.execute(
        "INSERT INTO whereabouts (owner, zone, zone_from, zone_set, zone_set_zone) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (owner) DO UPDATE SET zone = $2, zone_from = $3, zone_set = $4, zone_set_zone = $5",
        &[&owner, &zone, &from.as_str(), &now, &set_zone],
    )
    .await?;
    Ok(true)
}

/// Whether a point is one on the globe with a sane accuracy.
pub fn sane(lat: f64, lon: f64, accuracy: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && accuracy.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && (0.0..=20_000_000.0).contains(&accuracy)
}

/// What keeping a point came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    /// Kept; the town needs looking up again (`true`) or not.
    Kept { needs_town: bool },
    /// Location is off: nothing was kept.
    Off,
    /// Not a point on the globe.
    Bad,
}

/// Keeps `(lat, lon)` as the owner's last known location, taken `now`,
/// in place of any before it.
pub async fn keep(
    rows: &Rows<'_>,
    lat: f64,
    lon: f64,
    accuracy: f64,
    now: i64,
) -> Result<Kept, Error> {
    let Some(owner) = rows.owner() else {
        return Ok(Kept::Bad);
    };
    if !sane(lat, lon, accuracy) {
        return Ok(Kept::Bad);
    }
    let had = read(rows).await?;
    if !had.location_on {
        return Ok(Kept::Off);
    }
    let town_at: Option<(Option<f64>, Option<f64>)> = rows
        .query_opt(
            "SELECT town_lat, town_lon FROM whereabouts WHERE owner = $1",
            &[&owner],
        )
        .await?
        .map(|r| (r.get(0), r.get(1)));
    let needs_town = match town_at {
        Some((Some(tl), Some(tn))) => km(lat, lon, tl, tn) > TOWN_KM,
        _ => true,
    };
    let acc = accuracy.round() as i32;
    rows.execute(
        "INSERT INTO whereabouts (owner, lat, lon, accuracy_m, taken) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (owner) DO UPDATE SET lat = $2, lon = $3, accuracy_m = $4, taken = $5",
        &[&owner, &lat, &lon, &acc, &now],
    )
    .await?;
    Ok(Kept::Kept { needs_town })
}

/// Sets the town named for `(lat, lon)`; none when the map service named
/// none.
pub async fn set_town(
    rows: &Rows<'_>,
    town: Option<&str>,
    lat: f64,
    lon: f64,
) -> Result<(), Error> {
    let Some(owner) = rows.owner() else {
        return Ok(());
    };
    let town = town.map(|t| t.chars().take(200).collect::<String>());
    rows.execute(
        "UPDATE whereabouts SET town = $2, town_lat = $3, town_lon = $4 \
         WHERE owner = $1 AND location_on",
        &[&owner, &town, &lat, &lon],
    )
    .await?;
    Ok(())
}

/// Clears the owner's location; with `off`, also turns location off. On
/// (`off` false and `on` true) turns it back on.
pub async fn clear(rows: &Rows<'_>, on: bool) -> Result<(), Error> {
    let Some(owner) = rows.owner() else {
        return Ok(());
    };
    rows.execute(
        "INSERT INTO whereabouts (owner, location_on) VALUES ($1, $2) \
         ON CONFLICT (owner) DO UPDATE SET location_on = $2, lat = NULL, lon = NULL, \
         accuracy_m = NULL, town = NULL, town_lat = NULL, town_lon = NULL, taken = NULL",
        &[&owner, &on],
    )
    .await?;
    Ok(())
}

/// Turns location on, keeping nothing until the page sends a point.
pub async fn turn_on(rows: &Rows<'_>) -> Result<(), Error> {
    let Some(owner) = rows.owner() else {
        return Ok(());
    };
    rows.execute(
        "INSERT INTO whereabouts (owner, location_on) VALUES ($1, true) \
         ON CONFLICT (owner) DO UPDATE SET location_on = true",
        &[&owner],
    )
    .await?;
    Ok(())
}

/// The distance between two points in kilometres (haversine).
pub fn km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6371.0_f64;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().asin()
}

/// The audit row for a change to where someone is: the step's name only,
/// never a zone, a point or a town.
pub fn entry(who: Who, owner: &Owner, step: &'static str) -> Entry {
    let mut e = Entry::new(who, Outcome::Attempted);
    e.owner = Some(owner.as_str().to_string());
    e.feature = Some("whereabouts".into());
    e.action = Some(step.into());
    e
}

/// Why a change to where someone is wasn't made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The audit log can't be written, or the database answered no.
    Down,
    /// Location is off.
    Off,
    /// Not a point on the globe, or not a zone.
    Bad,
}

impl Kernel {
    /// An audited change to `owner`'s row: its attempt, the change in a
    /// transaction of its own, its outcome (ADR 0107 d4).
    async fn whereabouts_step<T: Send>(
        &self,
        who: Who,
        owner: &Owner,
        step: &'static str,
        f: impl for<'r> FnOnce(Rows<'r>) -> futures_util::future::BoxFuture<'r, Result<T, Error>> + Send,
    ) -> Result<T, Refused> {
        let done = self
            .audit
            .step(entry(who, owner, step), self.in_tx(owner, f), |r| match r {
                Ok(_) => (Outcome::Allowed, None),
                Err(_) => (Outcome::Failed, None),
            })
            .await
            .map_err(|_| Refused::Down)?;
        done.map_err(|_| Refused::Down)
    }

    /// The zone `owner`'s page sent (`X-Sesh-Zone`): theirs from now on
    /// when it is a zone this gateway and its database know and isn't
    /// theirs already. Nothing is written for a zone already seen.
    pub async fn page_zone(&self, owner: &Owner, zone: &str) {
        if zone.is_empty() || zone.len() > 64 || !known_zone(zone) {
            return;
        }
        {
            let seen = self.zones_seen.lock().unwrap_or_else(|p| p.into_inner());
            if seen.get(owner.as_str()).is_some_and(|z| z == zone) {
                return;
            }
        }
        let now = self.now();
        let z = zone.to_string();
        let changed = self
            .whereabouts_step(Who::Person, owner, "zone_set", move |rows| {
                Box::pin(async move { set_zone(&rows, &z, From::Page, now).await })
            })
            .await;
        if changed.is_ok() {
            self.zones_seen
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(owner.as_str().to_string(), zone.to_string());
        }
    }

    /// The operator's `sesh user set --zone`; whether it was taken.
    pub async fn operator_zone(&self, owner: &Owner, zone: &str) -> Result<bool, Refused> {
        if !known_zone(zone) {
            return Err(Refused::Bad);
        }
        let now = self.now();
        let z = zone.to_string();
        let taken = self
            .whereabouts_step(Who::Operator, owner, "zone_set", move |rows| {
                Box::pin(async move { set_zone(&rows, &z, From::Operator, now).await })
            })
            .await?;
        if taken {
            self.zones_seen
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(owner.as_str());
            Ok(true)
        } else {
            // Unknown to the database, or theirs already.
            let w = self.whereabouts_of(owner).await?;
            if w.zone == zone {
                Ok(false)
            } else {
                Err(Refused::Bad)
            }
        }
    }

    /// What `whereabouts` holds for `owner`.
    pub async fn whereabouts_of(&self, owner: &Owner) -> Result<Whereabouts, Refused> {
        self.in_tx(owner, |rows| Box::pin(async move { read(&rows).await }))
            .await
            .map_err(|_| Refused::Down)
    }

    /// Keeps the point `owner`'s page sent as their last known location,
    /// then names its town when it moved more than [`TOWN_KM`].
    pub async fn keep_location(
        &self,
        owner: &Owner,
        lat: f64,
        lon: f64,
        accuracy: f64,
    ) -> Result<(), Refused> {
        if !sane(lat, lon, accuracy) {
            return Err(Refused::Bad);
        }
        let now = self.now();
        let kept = self
            .whereabouts_step(Who::Person, owner, "location_kept", move |rows| {
                Box::pin(async move { keep(&rows, lat, lon, accuracy, now).await })
            })
            .await?;
        match kept {
            Kept::Off => Err(Refused::Off),
            Kept::Bad => Err(Refused::Bad),
            Kept::Kept { needs_town } => {
                if needs_town {
                    self.name_town(owner, lat, lon).await;
                }
                Ok(())
            }
        }
    }

    /// Looks up the town of `(lat, lon)` at the map service and keeps it,
    /// through a feature that declares both the location and the map
    /// service (the core names none); with none, or a failed lookup, no
    /// town is kept.
    async fn name_town(&self, owner: &Owner, lat: f64, lon: f64) {
        let Some(f) = self.registry.iter().copied().find(|f| {
            f.reaches.location
                && f.reaches
                    .outside
                    .iter()
                    .any(|o| o.component == super::seams::geocode::NOMINATIM.component)
        }) else {
            return;
        };
        let actor = super::cx::Actor::Core {
            owner: owner.clone(),
        };
        let town = self
            .with_cx(super::cx::Open::read(f, owner, &actor), move |cx| {
                Box::pin(async move { super::seams::geocode::town(cx, lat, lon).await })
            })
            .await
            .ok()
            .flatten();
        let _ = self
            .whereabouts_step(Who::Core, owner, "town_named", move |rows| {
                Box::pin(async move { set_town(&rows, town.as_deref(), lat, lon).await })
            })
            .await;
    }

    /// Clears `owner`'s location; `on` false also turns location off.
    pub async fn clear_location(&self, owner: &Owner, on: bool) -> Result<(), Refused> {
        let step = if on {
            "location_cleared"
        } else {
            "location_off"
        };
        self.whereabouts_step(Who::Person, owner, step, move |rows| {
            Box::pin(async move { clear(&rows, on).await })
        })
        .await
    }

    /// Turns `owner`'s location back on.
    pub async fn location_on(&self, owner: &Owner) -> Result<(), Refused> {
        self.whereabouts_step(Who::Person, owner, "location_on", |rows| {
            Box::pin(async move { turn_on(&rows).await })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_must_be_on_the_globe() {
        assert!(sane(38.85, -77.3, 20.0));
        assert!(!sane(91.0, 0.0, 1.0));
        assert!(!sane(0.0, 181.0, 1.0));
        assert!(!sane(f64::NAN, 0.0, 1.0));
        assert!(!sane(0.0, 0.0, -1.0));
    }

    #[test]
    fn a_used_location_says_its_age_and_roughness_and_no_point() {
        let at = |secs| Location {
            lat: 38.8462,
            lon: -77.3064,
            accuracy_m: Some(30),
            town: Some("Fairfax".into()),
            taken: At::utc(secs),
        };
        let fresh = at(1_000).said(1_000 + 600);
        assert_eq!(fresh["town"], "Fairfax");
        assert!(fresh.get("taken").is_none(), "under an hour: {fresh}");
        assert!(fresh.get("approximate").is_none());
        let old = at(1_000).said(1_000 + 3 * 3600);
        assert_eq!(old["taken"], "3 hours ago");
        let mut rough = at(1_000);
        rough.accuracy_m = Some(5_000);
        assert_eq!(rough.said(1_000)["approximate"], true);
        assert!(!fresh.to_string().contains("38.8"), "no point: {fresh}");
    }

    #[test]
    fn a_kilometre_is_a_kilometre() {
        let d = km(38.7223, -9.1393, 38.7313, -9.1393);
        assert!((d - 1.0).abs() < 0.01, "{d}");
    }
}

#[cfg(test)]
mod reads {
    use super::*;
    use crate::cx::{Actor, Open};
    use crate::declare::{Feature, Reaches};
    use crate::testing::probe::PROBE;
    use crate::testing::world::world;

    static LOCATED: Feature = Feature {
        reaches: Reaches {
            location: true,
            ..PROBE.reaches
        },
        ..PROBE
    };

    async fn location_of(k: &Kernel, f: &'static Feature, owner: &str) -> Option<Location> {
        let o = Owner(owner.into());
        let actor = Actor::Core { owner: o.clone() };
        k.with_cx(Open::read(f, &o, &actor), |cx| {
            Box::pin(async move { Ok(cx.whereabouts().await) })
        })
        .await
        .unwrap()
    }

    /// specs/124 T039, FR-033: only a feature that declares the location
    /// reads it, and only its owner's; off reads as none.
    #[tokio::test]
    async fn a_location_is_read_by_a_declaring_feature_for_its_owner_alone() {
        static REG: &[&Feature] = &[&LOCATED];
        let w = world(REG, |_| {}).await;
        let k = &w.kernel;
        k.keep_location(&Owner("ana".into()), 38.85, -77.31, 25.0)
            .await
            .unwrap();
        let got = location_of(k, &LOCATED, "ana").await.expect("ana's");
        assert_eq!((got.lat, got.lon), (38.85, -77.31));
        assert_eq!(location_of(k, &PROBE, "ana").await, None, "not declared");
        assert_eq!(location_of(k, &LOCATED, "ben").await, None, "ben has none");
        k.clear_location(&Owner("ana".into()), false).await.unwrap();
        assert_eq!(location_of(k, &LOCATED, "ana").await, None, "off");
    }
}
