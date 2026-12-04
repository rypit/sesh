# Ledger: the checks written so far

Part of the ledger of guarantees (specs/037, ADR 0043 decision 22). Each
row names a ledger line and a test in the new suite that checks it. A
line with a part that belongs to a later phase says which part is
checked; the rest waits for the phase named.

`kernel/tests.rs` is `crates/sesh-gateway/src/core/kernel/tests.rs`;
`conformance.rs` is `crates/sesh-gateway/src/core/testing/conformance.rs`.

| Ledger id | Test |
| --- | --- |
| L-ISO-002 | `kernel/tests.rs::an_agent_whose_owner_is_gone_gets_no_scope` |
| L-ISO-003 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read`; `conformance.rs::tests::the_test_feature_conforms` |
| L-ISO-004 | `kernel/tests.rs::a_handler_sees_only_its_owners_rows`; `crates/sesh-gateway/src/core/data.rs::tests::a_statement_without_an_owner_clause_sees_only_its_owner` |
| L-ISO-006 | `conformance.rs::tests::the_test_feature_conforms`; `kernel/tests.rs::a_handlers_refusal_rolls_back_what_it_wrote` (cards' surface: T013) |
| L-ISO-007 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-ISO-008 | `kernel/tests.rs::a_run_grants_nothing` |
| L-ISO-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row` (the capability's refusals: T008) |
| L-ISO-010 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row` (the kernel's half; `search` and `describe`: T008) |
| L-ISO-071 | `kernel/tests.rs::the_operators_rule_commands_check_every_value` |
| L-APR-001 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-APR-002 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-APR-004 | `kernel/tests.rs::a_person_or_the_operator_acts_without_a_gate_and_is_always_audited` |
| L-APR-006 | `kernel/tests.rs::a_changed_call_or_another_agent_needs_its_own_approval` |
| L-APR-021 | `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found` (a card's shell: T013) |
| L-APR-022 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-023 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-024 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` (what the page says afterwards: T013) |
| L-APR-025 | `kernel/tests.rs::before_a_stored_call_runs_it_is_checked_again` |
| L-APR-026 | `kernel/tests.rs::an_ask_runs_only_under_the_owner_it_was_made_for` |
| L-APR-027 | `kernel/tests.rs::a_call_cut_off_by_a_restart_is_never_run_again` |
| L-APR-028 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call` (the legacy `approved` state is gone: open question 13) |
| L-APR-029 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-030 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-032 | `kernel/tests.rs::the_hold_returns_an_answer_given_while_it_waits` (cancelling the wait: T008) |
| L-APR-033 | `kernel/tests.rs::an_unanswered_ask_is_no_error_and_a_channel_down_refuses` |
| L-APR-034 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel` (its delivery on the notification channel: T011) |
| L-APR-037 | `kernel/tests.rs::an_agent_may_hold_only_so_many_asks` |
| L-APR-042 | `kernel/tests.rs::a_run_grants_nothing` |
| L-APR-043 | `kernel/tests.rs::standing_rules_decide_only_calls_that_would_ask` |
| L-APR-044 | `kernel/tests.rs::when_the_rules_cant_be_read_the_call_asks` |
| L-APR-045 | `kernel/tests.rs::a_rule_covers_a_call_only_when_every_value_matches`; `crates/sesh-gateway/src/core/policy.rs::tests::hosts_match_exactly_or_with_their_subdomains` (no address kind: d29) |
| L-APR-046 | `kernel/tests.rs::always_allow_saves_its_rule_first_within_the_offer`; `crates/sesh-gateway/src/core/policy.rs::tests::an_answer_widens_only_as_offered_and_must_cover_the_call` |
| L-APR-047 | `kernel/tests.rs::only_a_person_or_the_operator_makes_a_rule` |
| L-APR-048 | `kernel/tests.rs::always_allow_saves_its_rule_first_within_the_offer` |
| L-APR-049 | `kernel/tests.rs::the_operators_rule_commands_check_every_value` |
| L-APR-050 | `kernel/tests.rs::rules_are_immutable_and_revoked_by_a_timestamp` |
| L-APR-051 | `kernel/tests.rs::a_change_without_standing_rules_never_takes_one` |
| L-SEC-043 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel` |
| L-AUD-002 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns`; `conformance.rs::tests::the_test_feature_conforms` |
| L-AUD-003 | `kernel/tests.rs::a_change_is_audited_before_and_after_and_a_read_once` |
| L-AUD-004 | `kernel/tests.rs::a_change_that_acted_but_could_not_record_its_outcome_says_so` |
| L-AUD-005 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns` |
| L-AUD-006 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-007 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-008 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-AUD-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; `kernel/tests.rs::standing_rules_decide_only_calls_that_would_ask` (a bad agent token: T008, with the login limiter) |
| L-AUD-013 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones` |
| L-AUD-014 | `conformance.rs::tests::the_test_feature_conforms` (asks and standing rules; forms: T013) |
| L-AUD-015 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones` (the retention timer: T014) |
| L-AUD-037 | `kernel/tests.rs::the_audit_log_names_the_agent_by_its_id` (the gateway's half) |
| L-CNT-001 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call`; `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once`; `kernel/tests.rs::an_outcome_nobody_collects_is_erased_when_its_hold_ends` |
| L-CNT-002 | `crates/sesh-gateway/src/core/audit.rs::tests::content_is_kept_as_its_length`; `crates/sesh-gateway/src/core/audit.rs::tests::ids_choices_sites_and_numbers_stay`; `crates/sesh-gateway/src/core/audit.rs::tests::long_ids_lists_and_depth_are_cut` |
| L-CNT-003 | `crates/sesh-gateway/src/core/audit.rs::tests::a_field_nobody_listed_is_private` |
| L-CNT-005 | `crates/sesh-gateway/src/core/audit.rs::tests::a_url_is_its_host_and_a_place_is_hidden` |
| L-CNT-006 | `crates/sesh-gateway/src/core/audit.rs::tests::a_reason_is_cut_to_120_characters` |
