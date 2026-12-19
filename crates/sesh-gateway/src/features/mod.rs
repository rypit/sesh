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
//! (`SESH_GATEWAY_TEST_FEATURES=1`, which only stub mode's relaxations
//! and the eval set); [`registry`] says which a gateway serves.

use crate::core::declare::Feature;

pub mod browser;
pub mod directions;
pub mod docs;
pub mod files;
pub mod google_calendar;
pub mod google_contacts;
pub mod google_docs;
pub mod google_mail;
pub mod google_sheets;
pub mod google_slides;
pub mod job;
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
    &directions::DIRECTIONS,
    &news::NEWS,
    &docs::DOCS,
    &files::FILES,
    &browser::BROWSER,
    &schedule::SCHEDULE,
    &job::JOB,
    &google_calendar::GOOGLE_CALENDAR,
    &google_docs::GOOGLE_DOCS,
    &google_mail::GOOGLE_MAIL,
    &google_contacts::GOOGLE_CONTACTS,
    &google_sheets::GOOGLE_SHEETS,
    &google_slides::GOOGLE_SLIDES,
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
/// serves, and those only a test stack's does; those whose results can
/// carry words they didn't write, each of which has its adversarial eval
/// task ([`Feature::returns_content`]); and the outside services they
/// reach at one address, which a test stack points at its fakes; and
/// those a person connects with a grant of their own, which the eval
/// connects for its person against the fake authority. The CLI and the
/// eval learn the names from here (ADR 0043 d10, d25).
pub fn list_json() -> serde_json::Value {
    let mut outside: Vec<&str> = REGISTRY
        .iter()
        .chain(TESTS)
        .flat_map(|f| f.outside)
        .filter(|o| matches!(o.hosts, crate::core::declare::Hosts::At(_)))
        .map(|o| o.component)
        // And the authority of each grant, which is at one address too.
        .chain(
            REGISTRY
                .iter()
                .chain(TESTS)
                .filter_map(|f| f.grant())
                .map(|(_, g)| g.authority.component),
        )
        .collect();
    outside.sort_unstable();
    outside.dedup();
    serde_json::json!({
        "features": REGISTRY.iter().map(|f| f.id).collect::<Vec<_>>(),
        "tests": TESTS.iter().map(|f| f.id).collect::<Vec<_>>(),
        "adversarial": REGISTRY
            .iter()
            .filter(|f| f.returns_content())
            .map(|f| f.id)
            .collect::<Vec<_>>(),
        "outside": outside,
        "grants": REGISTRY
            .iter()
            .filter(|f| f.grant().is_some())
            .map(|f| f.id)
            .collect::<Vec<_>>(),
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
        let outside = ids("outside");
        for c in [
            "searxng",
            "kiwix",
            "open-meteo",
            "nominatim",
            "miniflux",
            "paperless",
        ] {
            assert!(outside.contains(&c.to_string()), "{c}");
        }
    }

    /// L-UNT-037 (the declarations' half, T030): which features must have
    /// an adversarial eval task is read from the declaration
    /// (`Feature::returns_content`), and `sesh-gateway features` says so.
    #[test]
    fn a_feature_that_returns_what_it_didnt_write_needs_an_adversarial_task() {
        let listed: Vec<String> = list_json()["adversarial"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        let want: Vec<String> = REGISTRY
            .iter()
            .filter(|f| f.returns_content())
            .map(|f| f.id.to_string())
            .collect();
        assert_eq!(listed, want);
        // Every feature today reads something sesh didn't write: an
        // outside service, a session, the person's files, its own rows or
        // the index.
        assert_eq!(listed.len(), REGISTRY.len(), "{listed:?}");
        assert!(TESTS.iter().all(|f| !f.returns_content()));
        // One that only computes from its arguments needs none; nor does
        // one that reads but offers agents no read.
        let computes = crate::core::declare::Feature {
            about: super::weather::WEATHER.about.clone(),
            outside: &[],
            // Its own rows, a forecast's card's (specs/097), are words
            // it read too.
            schema: crate::core::declare::Schema::NONE,
            ..super::weather::WEATHER
        };
        assert!(!computes.returns_content());
        let no_read = crate::core::declare::Feature {
            about: super::web::WEB.about.clone(),
            actions: &[],
            ..super::web::WEB
        };
        assert!(!no_read.returns_content());
        assert!(super::web::WEB.returns_content());
    }

    /// L-ISO-020 (the registry half: a test-only feature is in no
    /// production registry, so a strict stack neither lists nor runs one,
    /// even granted by hand), L-OPS-035 (the gateway's half)
    #[test]
    fn every_feature_with_a_grant_names_what_its_authority_can_turn_on() {
        // specs/096 FR-002: a feature whose grant is at an authority
        // that says how a client is set up names what must be turned on
        // for it, as plain ids the authority's page takes, and the
        // connect card can offer that page.
        use crate::core::seams::oauth;
        let mut granted = 0;
        for f in REGISTRY {
            let Some((_, g)) = f.grant() else {
                continue;
            };
            if g.authority.setup.is_none() {
                continue;
            }
            granted += 1;
            assert!(!g.services.is_empty(), "{} names nothing to turn on", f.id);
            let page = oauth::turn_on_address(g.authority, g.services)
                .unwrap_or_else(|| panic!("{}: an id that isn't plain: {:?}", f.id, g.services));
            let ids = page.split_once('=').map(|(_, ids)| ids).unwrap_or("");
            assert_eq!(ids.split(',').count(), g.services.len(), "{}: {page}", f.id);
            let mut seen = g.services.to_vec();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), g.services.len(), "{} names one twice", f.id);
        }
        assert_eq!(granted, 6, "the six Google features");
    }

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
        assert_eq!(confirms("schedule", "propose"), Some(true));
        assert_eq!(confirms("schedule", "list"), None, "a read says nothing");
    }
}
