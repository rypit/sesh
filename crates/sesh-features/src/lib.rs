//! The features (specs/037, ADR 0043 d1, d10; a crate of its own since
//! specs/116, ADR 0110).
//!
//! The rule: [`REGISTRY`] is the one list of features; no other table
//! lists them. A feature is one crate, `crates/features/<id>/`, with one
//! declaration (a `static` [`Feature`] in its `src/lib.rs`), named for
//! what it does. It is built from the core's crate alone, so it names no
//! other feature, and it is removed by deleting its folder, its line in
//! the workspace and its lines here (two in `Cargo.toml`, one in the
//! list). The tests about the features taken together are `together/`.
//!
//! [`TESTS`] are the features only a test stack has (`test_only`): the
//! stub's and the eval's gateway adds them when it is told to
//! (`SESH_GATEWAY_TEST_FEATURES=1`, which only stub mode's relaxations
//! and the eval set); [`registry`] says which a gateway serves.

#![forbid(unsafe_code)]

use sesh_gateway_core::declare::Feature;

/// Every feature the gateway serves, in the order they are listed to
/// agents, people and the operator.
pub static REGISTRY: &[&Feature] = &[
    &sesh_feature_memory::MEMORY,
    &sesh_feature_library::LIBRARY,
    &sesh_feature_web::WEB,
    &sesh_feature_wiki::WIKI,
    &sesh_feature_weather::WEATHER,
    &sesh_feature_places::PLACES,
    &sesh_feature_directions::DIRECTIONS,
    &sesh_feature_news::NEWS,
    &sesh_feature_files::FILES,
    &sesh_feature_browser::BROWSER,
    &sesh_feature_schedule::SCHEDULE,
    &sesh_feature_job::JOB,
    &sesh_feature_google_calendar::GOOGLE_CALENDAR,
    &sesh_feature_google_docs::GOOGLE_DOCS,
    &sesh_feature_google_mail::GOOGLE_MAIL,
    &sesh_feature_google_contacts::GOOGLE_CONTACTS,
    &sesh_feature_google_sheets::GOOGLE_SHEETS,
    &sesh_feature_google_slides::GOOGLE_SLIDES,
];

/// The features only a test stack has: an action that always asks, and a
/// read that uses the install's test credential.
pub static TESTS: &[&Feature] = &[
    &sesh_feature_testgate::TESTGATE,
    &sesh_feature_testcred::TESTCRED,
];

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
        .flat_map(|f| f.reaches.outside)
        .filter(|o| matches!(o.hosts, sesh_gateway_core::declare::Hosts::At(_)))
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
mod together;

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
        for c in ["searxng", "kiwix", "open-meteo", "nominatim", "miniflux"] {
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
        let computes = sesh_gateway_core::declare::Feature {
            reaches: sesh_gateway_core::declare::Reaches {
                outside: &[],
                ..sesh_feature_weather::WEATHER.reaches
            },
            keeps: sesh_gateway_core::declare::Keeps {
                // Its own rows, a forecast's card's (specs/097), are words
                // it read too.
                schema: sesh_gateway_core::declare::Schema::NONE,
                ..sesh_feature_weather::WEATHER.keeps
            },
            ..sesh_feature_weather::WEATHER
        };
        assert!(!computes.returns_content());
        let no_read = sesh_gateway_core::declare::Feature {
            offers: sesh_gateway_core::declare::Offers {
                actions: &[],
                ..sesh_feature_web::WEB.offers
            },
            ..sesh_feature_web::WEB
        };
        assert!(!no_read.returns_content());
        assert!(sesh_feature_web::WEB.returns_content());
    }

    /// L-ISO-020 (the registry half: a test-only feature is in no
    /// production registry, so a strict stack neither lists nor runs one,
    /// even granted by hand), L-OPS-035 (the gateway's half)
    #[test]
    fn each_google_feature_asks_for_the_services_it_did() {
        // specs/113 FR-015: the lists a grant named before the services
        // were declared with each server, in the same order.
        let asked = |id: &str| {
            REGISTRY
                .iter()
                .find(|f| f.id == id)
                .unwrap_or_else(|| panic!("no feature {id}"))
                .services()
        };
        for (id, services) in [
            (
                "google_calendar",
                &["calendarmcp.googleapis.com", "calendar-json.googleapis.com"][..],
            ),
            (
                "google_mail",
                &["gmailmcp.googleapis.com", "gmail.googleapis.com"],
            ),
            ("google_contacts", &["people.googleapis.com"]),
            (
                "google_docs",
                &[
                    "drivemcp.googleapis.com",
                    "drive.googleapis.com",
                    "docsmcp.googleapis.com",
                    "docs.googleapis.com",
                ],
            ),
            (
                "google_sheets",
                &[
                    "sheetsmcp.googleapis.com",
                    "sheets.googleapis.com",
                    "drivemcp.googleapis.com",
                    "drive.googleapis.com",
                ],
            ),
            (
                "google_slides",
                &[
                    "slidesmcp.googleapis.com",
                    "slides.googleapis.com",
                    "drivemcp.googleapis.com",
                    "drive.googleapis.com",
                ],
            ),
        ] {
            assert_eq!(asked(id), services, "{id}");
        }
    }

    #[test]
    fn sheets_and_slides_may_ask_drive_only_who_owns_a_file() {
        // specs/113 FR-016, US3 scenario 2 (ADR 0083): of Drive's tools
        // each declares the one that names a file's owner, and docs the
        // five it maps; no feature declares a tool where it has no grant.
        let drive = |id: &str| {
            let f = REGISTRY.iter().find(|f| f.id == id).unwrap();
            f.reaches
                .outside
                .iter()
                .find(|o| o.component == "google-drive")
                .unwrap_or_else(|| panic!("{id} declares no Drive"))
                .tools
        };
        assert_eq!(drive("google_sheets"), ["get_file_metadata"]);
        assert_eq!(drive("google_slides"), ["get_file_metadata"]);
        assert_eq!(
            drive("google_docs"),
            [
                "search_files",
                "list_recent_files",
                "read_file_content",
                "get_file_metadata",
                "create_file"
            ]
        );
        for f in REGISTRY {
            let tools = f.reaches.outside.iter().any(|o| !o.tools.is_empty());
            assert!(!tools || f.grant().is_some(), "{} declares tools", f.id);
        }
    }

    #[test]
    fn every_feature_with_a_grant_names_what_its_authority_can_turn_on() {
        // specs/096 FR-002: a feature whose grant is at an authority
        // that says how a client is set up names what must be turned on
        // for it, as plain ids the authority's page takes, and the
        // connect card can offer that page.
        use sesh_gateway_core::seams::oauth;
        let mut granted = 0;
        for f in REGISTRY {
            let Some((_, g)) = f.grant() else {
                continue;
            };
            if g.authority.setup.is_none() {
                continue;
            }
            granted += 1;
            let services = f.services();
            assert!(!services.is_empty(), "{} names nothing to turn on", f.id);
            let page = oauth::turn_on_address(g.authority, &services)
                .unwrap_or_else(|| panic!("{}: an id that isn't plain: {services:?}", f.id));
            let ids = page.split_once('=').map(|(_, ids)| ids).unwrap_or("");
            assert_eq!(ids.split(',').count(), services.len(), "{}: {page}", f.id);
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
        let problems = sesh_gateway_core::testing::conformance::check(TESTS).await;
        assert!(problems.is_empty(), "{problems:#?}");
    }

    use sesh_gateway_core::declare::{Ask, Does};

    /// L-RUN-028: every change says whether its reply confirms it (a
    /// `Change` can't be declared without it, and a read has no such
    /// word), and no browser change is marked as confirming. A change to
    /// sesh's own record of a run (`counts: false`) never asks, offers no
    /// rule and is safe to repeat.
    #[test]
    fn every_change_says_whether_its_reply_confirms_it() {
        let mut changes = 0;
        for f in REGISTRY {
            for a in f.offers.actions {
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
                .and_then(|f| f.offers.actions.iter().find(|a| a.id == action))
                .and_then(|a| match &a.does {
                    Does::Change(c) => Some(c.confirms),
                    Does::Read => None,
                })
        };
        assert_eq!(confirms("schedule", "propose"), Some(true));
        assert_eq!(confirms("schedule", "list"), None, "a read says nothing");
    }
}
