//! The features (specs/037, ADR 0043 d1, d10).
//!
//! The rule: [`REGISTRY`] is the one list of features; no other table
//! lists them. A feature is one folder, `features/<id>/`, with one
//! declaration (a `static` [`Feature`] in its `mod.rs`), named for what it
//! does. It names no other feature except through what that one declares
//! as its interface, and it is removed by deleting its folder and its line
//! here.
//!
//! [`TESTS`] are the features only a test stack has (`test_only`): the
//! stub's and the eval's gateway adds them when it is told to
//! (`SESH_GATEWAY_TEST_CONNECTORS=1`, which only stub mode's relaxations
//! and the eval set); [`registry`] says which a gateway serves.

use crate::core::declare::Feature;

pub mod browser;
pub mod docs;
pub mod files;
pub mod goal;
pub mod library;
pub mod memory;
pub mod news;
pub mod places;
pub mod schedule;
pub mod testcred;
pub mod testgate;
pub mod weather;
pub mod web;
pub mod wiki;

/// Every feature the gateway serves, in the order they are listed to
/// agents, people and the operator.
pub static REGISTRY: &[&Feature] = &[
    &memory::MEMORY,
    &library::LIBRARY,
    &web::WEB,
    &wiki::WIKI,
    &weather::WEATHER,
    &places::PLACES,
    &news::NEWS,
    &docs::DOCS,
    &files::FILES,
    &browser::BROWSER,
    &schedule::SCHEDULE,
    &goal::GOAL,
];

/// The features only a test stack has: an action that always asks, and a
/// read that uses the install's test credential.
pub static TESTS: &[&Feature] = &[&testgate::TESTGATE, &testcred::TESTCRED];

/// The features a gateway serves: [`REGISTRY`], and with `tests` (a test
/// stack's gateway) [`TESTS`] after them.
pub fn registry(tests: bool) -> &'static [&'static Feature] {
    if !tests {
        return REGISTRY;
    }
    static WITH: std::sync::OnceLock<Vec<&'static Feature>> = std::sync::OnceLock::new();
    WITH.get_or_init(|| REGISTRY.iter().chain(TESTS).copied().collect())
}

/// What `sesh-gateway features` prints: the features every gateway
/// serves, and those only a test stack's does. The CLI and the eval learn
/// the names from here (ADR 0043 d10, d25).
pub fn list_json() -> serde_json::Value {
    serde_json::json!({
        "features": REGISTRY.iter().map(|f| f.id).collect::<Vec<_>>(),
        "tests": TESTS.iter().map(|f| f.id).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::{REGISTRY, TESTS, list_json, registry};

    /// L-OPS-032 (the gateway's half): the one list the CLI reads.
    #[test]
    fn the_list_the_cli_reads_is_the_registrys() {
        let v = list_json();
        let ids = |k: &str| -> Vec<String> {
            v[k].as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            ids("features"),
            REGISTRY.iter().map(|f| f.id).collect::<Vec<_>>()
        );
        assert_eq!(ids("tests"), TESTS.iter().map(|f| f.id).collect::<Vec<_>>());
    }

    /// L-ISO-020 (the registry half: a test-only feature is in no
    /// production registry, so a strict stack neither lists nor runs one,
    /// even granted by hand), L-OPS-035 (the gateway's half)
    #[test]
    fn test_features_are_only_in_a_test_stacks_registry() {
        assert!(REGISTRY.iter().all(|f| !f.test_only));
        assert!(!TESTS.is_empty() && TESTS.iter().all(|f| f.test_only));
        assert!(std::ptr::eq(registry(false), REGISTRY));
        let with: Vec<&str> = registry(true).iter().map(|f| f.id).collect();
        let want: Vec<&str> = REGISTRY.iter().chain(TESTS).map(|f| f.id).collect();
        assert_eq!(with, want);
        for t in TESTS {
            assert!(!REGISTRY.iter().any(|f| f.id == t.id), "{}", t.id);
        }
    }

    /// The test features conform as every feature does.
    #[tokio::test]
    async fn the_test_features_conform() {
        let problems = crate::core::testing::conformance::check(TESTS).await;
        assert!(problems.is_empty(), "{problems:#?}");
    }

    use crate::core::declare::{Ask, Does};

    /// L-RUN-028: every change says whether its reply confirms it (a
    /// `Change` can't be declared without it, and a read has no such
    /// word), and no browser change is marked as confirming. A change to
    /// sesh's own record of a run (`counts: false`) never asks, offers no
    /// rule and is safe to repeat.
    #[test]
    fn every_change_says_whether_its_reply_confirms_it() {
        let mut changes = 0;
        for f in REGISTRY {
            for a in f.actions {
                let Does::Change(c) = &a.does else { continue };
                changes += 1;
                if f.id == "browser" {
                    assert!(!c.confirms, "{}.{} confirms", f.id, a.id);
                }
                if !c.counts {
                    assert!(
                        matches!(c.ask, Ask::Never) && !c.standing && c.repeat_safe,
                        "{}.{}",
                        f.id,
                        a.id
                    );
                }
            }
        }
        assert!(changes > 0);
        let confirms = |feature: &str, action: &str| {
            REGISTRY
                .iter()
                .find(|f| f.id == feature)
                .and_then(|f| f.actions.iter().find(|a| a.id == action))
                .and_then(|a| match &a.does {
                    Does::Change(c) => Some(c.confirms),
                    Does::Read => None,
                })
        };
        assert_eq!(confirms("goal", "start"), Some(true));
        assert_eq!(confirms("schedule", "propose"), Some(true));
        assert_eq!(confirms("goal", "status"), None, "a read says nothing");
    }
}
