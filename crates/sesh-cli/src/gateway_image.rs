//! What the CLI learns from the gateway image itself (ADR 0043 d10, d25):
//! the features it serves (`sesh-gateway features`) and its schema
//! (`sesh-gateway schema`). The CLI holds no list of features, no
//! feature's SQL and no table's name: adding a feature to the gateway
//! touches nothing here.

use crate::host::compose::Compose;
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The gateway image sesh names, unless a test stack names another
/// (`SESH_GATEWAY_IMAGE`, stub mode only: specs/073 US3).
pub const DEFAULT: &str = "sesh-gateway:dev";

/// The features a gateway serves, and those only a test stack's serves;
/// those whose results can carry words they didn't write (each has an
/// adversarial eval task); and the outside services they reach at one
/// address (which a test stack points at its fakes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Served {
    pub features: Vec<String>,
    pub tests: Vec<String>,
    pub adversarial: Vec<String>,
    pub outside: Vec<String>,
    /// The features a person connects with a grant of their own.
    pub grants: Vec<String>,
    /// Each install profile and its features, smallest first, each
    /// holding the smaller ones' (specs/107).
    pub profiles: Vec<(String, Vec<String>)>,
    /// What each feature reaches at one address, the converter included
    /// for one that reads the person's files (specs/107): `sesh up`
    /// starts the stack's services the agents' features reach.
    pub reaches: std::collections::BTreeMap<String, Vec<String>>,
}

impl Served {
    /// What `sesh-gateway features` printed.
    pub fn parse(out: &str) -> Result<Served> {
        let v: Value = serde_json::from_str(out.trim())
            .context("the gateway image's list of features wasn't understood")?;
        // A feature's id may hold underscores; a component's name (an
        // outside service's) holds hyphens.
        let names = |k: &str| -> Result<Vec<String>> {
            let plain: fn(&str) -> bool = if k == "outside" {
                sesh_core::valid_slug
            } else {
                sesh_core::valid_feature_id
            };
            v[k].as_array()
                .with_context(|| format!("the gateway image's list has no {k}"))?
                .iter()
                .map(|x| {
                    x.as_str()
                        .filter(|s| plain(s))
                        .map(String::from)
                        .context("a feature's name in the gateway image's list isn't one")
                })
                .collect()
        };
        let features = names("features")?;
        let adversarial = names("adversarial")?;
        if let Some(f) = adversarial.iter().find(|f| !features.contains(f)) {
            bail!("the gateway image's list names {f} as returning content, but doesn't serve it");
        }
        let outside = names("outside")?;
        let grants = names("grants")?;
        if let Some(f) = grants.iter().find(|f| !features.contains(f)) {
            bail!("the gateway image's list names {f} as needing a grant, but doesn't serve it");
        }
        let served = |f: &str| -> Result<String> {
            if features.iter().any(|s| s == f) {
                Ok(f.to_string())
            } else {
                bail!("the gateway image's list names {f:?}, which it doesn't serve")
            }
        };
        let mut profiles = vec![];
        for p in v["profiles"]
            .as_array()
            .context("the gateway image's list has no profiles")?
        {
            let name = p["name"]
                .as_str()
                .filter(|n| sesh_core::valid_slug(n))
                .context("a profile's name in the gateway image's list isn't one")?;
            let ids = p["features"]
                .as_array()
                .with_context(|| format!("profile {name} has no features"))?
                .iter()
                .map(|x| {
                    x.as_str()
                        .context("a feature that isn't a name")
                        .and_then(served)
                })
                .collect::<Result<Vec<_>>>()?;
            profiles.push((name.to_string(), ids));
        }
        let mut reaches = std::collections::BTreeMap::new();
        for (f, r) in v["reaches"]
            .as_object()
            .context("the gateway image's list has no reaches")?
        {
            let comps = r
                .as_array()
                .with_context(|| format!("what {f} reaches isn't a list"))?
                .iter()
                .map(|x| {
                    x.as_str()
                        .filter(|c| sesh_core::valid_slug(c))
                        .map(String::from)
                        .context("a component's name in the gateway image's list isn't one")
                })
                .collect::<Result<Vec<_>>>()?;
            reaches.insert(served(f)?, comps);
        }
        Ok(Served {
            features: features.clone(),
            tests: names("tests")?,
            adversarial,
            outside,
            grants,
            profiles,
            reaches,
        })
    }

    /// A profile's features, by its name.
    pub fn profile(&self, name: &str) -> Option<&[String]> {
        self.profiles
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, f)| f.as_slice())
    }

    /// The components any of `granted` reaches, sorted.
    pub fn reached_by<'a>(&self, granted: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = granted
            .into_iter()
            .flat_map(|f| self.reaches.get(f).into_iter().flatten().cloned())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The features the gateway image serves.
pub fn features(compose: &dyn Compose) -> Result<Served> {
    let image = compose.gateway_image();
    let out = compose
        .image_output(&image, &["features"])
        .with_context(|| format!("can't ask {image} which features it serves; build it with `make images IMAGES=gateway`"))?;
    Served::parse(&out)
}

/// One numbered step of one part of the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// `core`, or the feature's id.
    pub part: String,
    pub n: u32,
    pub sql: String,
}

/// The gateway's schema: every part's steps, in order, and each part's
/// rights for the gateway's role, which are given every time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schema {
    pub steps: Vec<Step>,
    pub rights: Vec<(String, String)>,
}

impl Schema {
    /// What `sesh-gateway schema` printed.
    pub fn parse(out: &str) -> Result<Schema> {
        let v: Value = serde_json::from_str(out.trim())
            .context("the gateway image's schema wasn't understood")?;
        let mut parts = vec![&v["core"]];
        parts.extend(v["features"].as_array().into_iter().flatten());
        let mut s = Schema::default();
        for p in parts {
            let id = p["id"]
                .as_str()
                .filter(|id| sesh_core::valid_feature_id(id))
                .context("a part of the gateway image's schema has no id")?;
            if s.rights.iter().any(|(k, _)| k == id) {
                bail!("the gateway image's schema names {id} twice");
            }
            let mut last = 0;
            for st in p["steps"].as_array().into_iter().flatten() {
                let n = st["n"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > last)
                    .with_context(|| format!("{id}'s schema steps aren't numbered in order"))?;
                last = n;
                s.steps.push(Step {
                    part: id.to_string(),
                    n,
                    sql: st["sql"].as_str().unwrap_or_default().to_string(),
                });
            }
            s.rights.push((
                id.to_string(),
                p["rights"].as_str().unwrap_or_default().to_string(),
            ));
        }
        if s.rights.first().map(|(k, _)| k.as_str()) != Some("core") {
            bail!("the gateway image's schema has no core");
        }
        Ok(s)
    }

    pub fn has(&self, part: &str, n: u32) -> bool {
        self.steps.iter().any(|s| s.part == part && s.n == n)
    }
}

/// The gateway image's schema.
pub fn schema(compose: &dyn Compose) -> Result<Schema> {
    let image = compose.gateway_image();
    let out = compose.image_output(&image, &["schema"]).with_context(|| {
        format!("can't ask {image} for its schema; build it with `make images IMAGES=gateway`")
    })?;
    Schema::parse(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// specs/107 T003: each profile's features, in order, and what each
    /// feature reaches; a profile or a reach naming a feature the gateway
    /// doesn't serve is refused.
    #[test]
    fn the_profiles_and_what_features_reach_are_read() {
        let s = Served::parse(&with(
            r#""profiles": [{"name": "essential", "features": ["memory"]}, {"name": "personal", "features": ["memory", "news"]}], "reaches": {"news": ["miniflux"]}"#,
        ))
        .unwrap();
        assert_eq!(
            s.profiles,
            [
                ("essential".to_string(), vec!["memory".to_string()]),
                (
                    "personal".to_string(),
                    vec!["memory".to_string(), "news".to_string()]
                ),
            ]
        );
        assert_eq!(s.profile("personal").unwrap(), ["memory", "news"]);
        assert!(s.profile("everything").is_none());
        assert_eq!(s.reaches["news"], ["miniflux"]);
        for bad in [
            r#""profiles": [{"name": "essential", "features": ["weather"]}], "reaches": {}"#,
            r#""profiles": [{"name": "Essential!", "features": []}], "reaches": {}"#,
            r#""profiles": [], "reaches": {"weather": ["open-meteo"]}"#,
            r#""profiles": [], "reaches": {"news": ["not a name"]}"#,
            r#""reaches": {}"#,
            r#""profiles": []"#,
        ] {
            assert!(Served::parse(&with(bad)).is_err(), "{bad}");
        }
    }

    /// A list with the three-feature head and `tail`'s keys.
    fn with(tail: &str) -> String {
        format!(
            r#"{{"features": ["memory", "news", "google_calendar"], "tests": [], "adversarial": [], "outside": ["miniflux"], "grants": [], {tail}}}"#
        )
    }

    #[test]
    fn the_list_and_the_schema_are_read_as_the_gateway_prints_them() {
        let s = Served::parse(
            r#"{"features": ["memory", "news", "google_calendar"], "tests": ["testgate"], "adversarial": ["news"], "outside": ["miniflux", "google-oauth"], "grants": ["google_calendar"], "profiles": [], "reaches": {}}"#,
        )
        .unwrap();
        assert_eq!(s.features, ["memory", "news", "google_calendar"]);
        assert_eq!(s.grants, ["google_calendar"]);
        assert_eq!(s.tests, ["testgate"]);
        assert_eq!(s.adversarial, ["news"]);
        assert_eq!(s.outside, ["miniflux", "google-oauth"]);
        assert!(
            Served::parse(
                r#"{"features": ["no way"], "tests": [], "adversarial": [], "outside": [], "grants": [], "profiles": [], "reaches": {}}"#
            )
            .is_err()
        );
        assert!(
            Served::parse(
                r#"{"features": ["news"], "tests": [], "adversarial": ["weather"], "outside": [], "grants": [], "profiles": [], "reaches": {}}"#
            )
            .is_err(),
            "content from a feature it doesn't serve"
        );
        for bad in [
            // A grant for a feature it doesn't serve; a feature named as
            // a component is, and a component named as a feature is.
            r#"{"features": ["news"], "tests": [], "adversarial": [], "outside": [], "grants": ["google_calendar"], "profiles": [], "reaches": {}}"#,
            r#"{"features": ["google-calendar"], "tests": [], "adversarial": [], "outside": [], "grants": [], "profiles": [], "reaches": {}}"#,
            r#"{"features": ["news"], "tests": [], "adversarial": [], "outside": ["google_oauth"], "grants": [], "profiles": [], "reaches": {}}"#,
        ] {
            assert!(Served::parse(bad).is_err(), "{bad}");
        }
        assert!(
            Served::parse(r#"{"features": ["news"], "tests": []}"#).is_err(),
            "the whole list, always"
        );
        assert!(Served::parse("sesh-gateway 0.1.0 schema 1").is_err());
        let sc = Schema::parse(
            r#"{"core": {"id": "core", "steps": [{"n": 1, "sql": "CREATE TABLE audit ();"}], "rights": "GRANT x"},
                "features": [{"id": "news", "steps": [], "rights": ""},
                             {"id": "memory", "steps": [{"n": 1, "sql": "a"}, {"n": 2, "sql": "b"}], "rights": "r"}]}"#,
        )
        .unwrap();
        assert_eq!(sc.steps.len(), 3);
        assert!(sc.has("core", 1) && sc.has("memory", 2) && !sc.has("news", 1));
        assert_eq!(sc.rights[0], ("core".into(), "GRANT x".into()));
        // Out of order, unnamed or twice: refused.
        for bad in [
            r#"{"core": {"id": "core", "steps": [{"n": 2, "sql": ""}, {"n": 1, "sql": ""}]}, "features": []}"#,
            r#"{"core": {"steps": []}, "features": []}"#,
            r#"{"core": {"id": "core", "steps": []}, "features": [{"id": "core", "steps": []}]}"#,
            r#"{"features": [{"id": "news", "steps": []}]}"#,
        ] {
            assert!(Schema::parse(bad).is_err(), "{bad}");
        }
    }
}
