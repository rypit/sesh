//! The core's commands and the registered features (moved from the
//! core's `commands.rs`, specs/116).

#[test]
fn no_feature_takes_the_cores_commands_id() {
    // An assertion of the core's
    // `the_operator_makes_lists_and_revokes_a_persons_rules_by_the_same_client`.
    assert!(
        crate::REGISTRY
            .iter()
            .chain(crate::TESTS)
            .all(|f| f.id != sesh_gateway_core::commands::RULES
                && f.id != sesh_gateway_core::commands::FOLDER)
    );
}
