//! The conformance walk over every registered feature (moved from the
//! core's `testing/conformance.rs`, specs/116).

use sesh_gateway_core::testing::conformance::check;

#[tokio::test]
async fn every_registered_feature_conforms() {
    let problems = check(crate::REGISTRY).await;
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The walk seeds a feature's data with the seed the feature provides,
/// which a feature built as a library has only behind its `testing`
/// feature (specs/116 FR-014, research R5): the features seeded when the
/// walk ran inside the gateway's crate are seeded here.
#[test]
fn the_walk_has_every_features_seed() {
    let seeded: Vec<&str> = crate::REGISTRY
        .iter()
        .filter(|f| f.seed.is_some())
        .map(|f| f.id)
        .collect();
    assert_eq!(
        seeded,
        [
            "memory",
            "past_chats",
            "files",
            "browser",
            "schedule",
            "job",
            "google_calendar",
            "google_docs",
            "google_mail",
            "google_contacts",
            "google_sheets",
            "google_slides",
        ]
    );
}
