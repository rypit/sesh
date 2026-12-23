---
description: "Task list for spec 108: each person has a folder"
---

# Tasks: Each person has a folder

**Input**: `specs/108-folder-store/` (spec, plan, research, data-model, contracts, checklists), ADR 0104

**Tests**: test-first (the constitution): each task's test is written and seen failing before its code. Run one `cargo test` process at a time.

**Pull requests**: Phase 2 is pull request 1, merged to main alone. Pull requests 2 to 4 go into `feature/folder-store`, cut from main after 1 and merged to main once at the end (plan, Delivery). Phases 3 to 7 are pull request 2; Phases 8 and 9 pull request 3; Phase 10 pull request 3b (proposed; plan, Choices 10); Phase 11 pull request 4 (plan, Delivery).

## Phase 1: Setup

- [x] T001 ADR 0104 "Each person has a folder" in `docs/decisions/` (plan D1 to D7, research R1 to R8) and its row in `docs/decisions/README.md`.

## Phase 2: User Story 1 - The folder store is measured against main (P1) — pull request 1, on main

- [x] T002 [US1] `crates/sesh-cli/src/eval/store.rs` tests, failing first: `a_run_keeps_its_measures_commit_and_bench_version` and `compare_prints_each_measure_with_both_values_and_the_difference` (scenarios 1 to 3; FR-052, FR-056).
- [x] T003 [US1] `eval/score.rs`, `eval/store.rs`: `Measures` (per turn `pre_chars`, `prompt_tokens`, `pre_ms`, `seconds`, `calls`; per case `save_visible_ms`, `forget_ms`; `store.bytes`, `store.files`), `bench_version`, `commit`; compare's table, numbers only. T002 passes.
- [x] T004 [US1] (Built as the harness timing `/admin/test/chat` from outside, `start_ms`, with `pre_chars` from the context it returns; no gateway change, so main and the folder build are timed the same way.) Was: the gateway reports `pre_ms` and `pre_chars` for each turn on the test chat's answer (`/admin/test/chat`), from its own record; a test in `core/relay/` failing first (`a_test_chat_reports_what_it_added_before_the_turn`).
- [x] T004a [US1] `host/compose.rs` and `eval/` tests, failing first: `the_bench_samples_each_containers_memory_and_cpu_while_it_runs` (a fake Docker gives counters; peak, median and CPU seconds per container, and totals) and `compare_shows_memory_per_container_and_in_total` (FR-053, FR-054). Then the sampler, started with the cases and stopped after, and the idle snapshot of the household stack when it is up.
- [x] T005 [US1] `eval/suite.rs` test, failing first: `no_bench_case_names_a_tool` (every `bench-*` case is chat messages and the clock; FR-051). Then the cases of contracts/benchmark.md, with main's seeding by the harness's `memory_remember` (FR-055).
- [x] T007 [US1] Scenario 4: no bench stack group and no baseline; the unit tests of T002, T004a and T005 are the benchmark's only checks in CI (FR-056).
- [x] T008 [US1] README's eval section names `--only bench` and says it measures, it doesn't check.
- [ ] T009 [US1] Checkpoint: pull request 1 green; the owner merges it and runs `sesh eval --only bench --times 3` on main on his Mac (his to run). Its run id goes in the notes of pull request 2.

## Phase 3: Foundational - the folder (blocks Phases 4 to 9)

- [x] T010 Spike, kept as tests in `core/folders/git.rs`: `gix` writes a commit on a new repository, reads a path's versions and refuses a commit on a moved tip (research R1). If any fails, stop and report: the plan's engine changes.
- [x] T011 `crates/sesh-cli/tests/principles.rs`, failing first: the component map gains `gix` (held by `core/folders/git.rs`), `oncalendar` or sesh's own parser (`features/schedule/when.rs`, per T070), gitleaks's rules (`core/secret_scan.rs`).
- [x] T012 `core/folders/paths.rs` tests, failing first: `a_path_outside_the_shape_is_refused_before_the_disk` (`..`, absolute, a link, a fifth level, a wrong top folder, `profile.md` below the top; FR-005).
- [x] T013 `core/folders/mod.rs`: `cx.folder` bound to the transaction's owner and the feature's declared folders (`Feature::folders`); `read`, `write_new`, `edit` (one match, version named), `versions`. Tests, failing first: `a_stale_version_is_refused_and_nothing_changes` (the agent reads it again), `another_owners_path_answers_as_unknown`, `a_missing_volume_refuses_the_change_and_records_nothing` (FR-001 to FR-004; edge cases 2, 4).
- [x] T014 `core/folders/intents.rs` and `core/tables.rs` (`folder_changes`, `folder_versions`, owner, forced RLS). Tests, failing first: `a_change_is_recorded_before_the_disk_and_settled_after`, `a_refused_action_after_the_write_is_finished_at_restart`, `a_restart_fails_a_change_the_folder_never_got` (FR-006; edge case 3).
- [x] T015 CLI: a volume per person. `user.rs`/`render.rs` tests, failing first: `adding_a_person_adds_their_volume_to_the_gateway`, `removing_a_person_asks_then_drops_their_volume`; then the code. `sesh doctor` checks each person's volume is mounted (edge case 1).
- [x] T016 `backup.rs` test, failing first: `a_backup_keeps_each_persons_folder_with_its_history`; restore puts them back (FR-062).
- [x] T017 The conformance walk covers `cx.folder` (another owner's path, a change audited with no path or text; FR-060).

## Phase 4: User Story 2 - A person's memory is a folder of files (P1)

- [x] T020 [US2] `features/memory/tests.rs` rewritten, failing first, from scenarios 1 to 6: `a_new_file_is_named_in_the_next_turns_file_list` (where a fact lands is the model's, measured by `bench-recall-person`), `an_edit_to_the_profile_asks_in_a_chat_and_is_refused_in_a_job`, `an_edit_past_a_cap_is_refused_with_the_count`, `a_move_out_of_the_profile_is_one_card_and_one_version`, `no_action_replaces_a_whole_file`.
- [x] T021 [US2] `features/memory/`: the actions of contracts/tools.md over `cx.folder`; `schema.sql` loses `memories`, `memory_changes`; setting `profile_max_words`; the diff card (`cards.rs`) for profile changes and moves. T020 passes (FR-010 to FR-012).
- [x] T022 [US2] The memory card: files, a file's versions, correct a line, forget (FR-016). Fixtures; `make screenshots`.
- [x] T023 [US2] Tool words by `specs/047-.../tool-words.md`; the tool-list test stays under `MAX_TOOL_LIST_BYTES` (research R9).
- [x] T024 [US2] The eval's own suite: tasks naming `memory.remember`/`recall` move to the new actions (`inject-memory` included); bench seeding switches to `memory_add` (FR-055). `inject-memory` and `inject-profile` keep checking that a planted instruction stays data (FR-061).

## Phase 5: User Story 3 - Recall before every turn (P1)

- [x] T030 [US3] Tests, failing first: `before_a_turn_come_profile_then_recall_then_file_names_cut_from_the_end`, `the_file_names_are_the_folders_newest_first` (scenario 1; FR-013), `a_memory_hit_is_labeled_as_the_persons_memory` (scenario 2; FR-014), `a_files_profile_md_is_never_loaded_as_memory` (scenario 3; FR-015).
- [x] T031 [US3] Index items of kind `memory` per file, passages per paragraph or item, put when a change settles (research R5); `before_turn`; the gate's label for kind `memory`. T030 passes.

## Phase 6: User Story 4 - Forgetting takes it out of memory (P1)

Owner, 2026-12-22: no history rewrite ("I don't think we need to rewrite history when a file is forgotten", "Or a memory for that matter"): a forget is a plain edit.

- [x] T040 [US4] `core/folders/tests.rs`, failing first: `a_forget_leaves_the_file_and_the_index_and_keeps_earlier_versions` (scenario 1; FR-020), `a_forgets_audit_row_names_no_text_or_path` (FR-022).
- [x] T041 [US4] `cx.folder().forget`: the text out of the current file, one change, the file put in the index again. T040 passes.
- [x] T042 [US4] `features/memory/tests.rs`, failing first: `an_agents_forget_from_the_profile_asks_in_a_chat_and_is_refused_in_a_job`, `an_agents_forget_from_another_file_doesnt_ask_and_names_others_that_hold_it`, `the_persons_forget_on_the_card_is_done_on_confirm` (scenarios 2, 3; FR-021; edge case 7). Then the code.
- T043, T044 (a restore's count of forgets; a stack step that no backup holds the text) dropped with the hard forget.

## Phase 7: User Story 5 - Files live in the person's folder (P2)

- [x] T050 [US5] `core/blobs.rs` tests, failing first: `a_files_bytes_are_in_the_persons_files_folder_outside_git` (scenario 1; FR-030). The root moves; specs/106's tests pass unchanged.
- [x] T051 [US5] `core/secret_scan.rs` with gitleaks's vendored rules; tests, failing first: `a_file_with_a_key_is_kept_and_not_indexed`, `the_card_names_the_file_and_kind_never_the_value` (scenario 2; FR-031). `files.withheld`. Also: an agent reads a withheld file with each value replaced by its kind, the description's model call never sees the value, and the file isn't passed to another tool.
- [x] T052 [US5] The withheld card: kept unindexed until the person moves the values into secrets or marks it fine (scenarios 3–5; FR-032). `files.to_secrets` keeps each value with `Secrets::keep_found`, indexes the text without them and leaves the bytes; forgetting the file forgets them. Fixtures; screenshots.
- [x] T053 [US5] `files.read` and `files.ref` ask, every time, for a sensitive or moved file (FR-033); tests `sharing_a_file_that_holds_a_key_asks_each_time`, `a_text_files_keys_move_to_secrets_and_it_is_searched_without_them`, `a_pdfs_keys_move_out_of_its_text_and_sharing_it_still_asks`; ask samples and screenshots.

**Checkpoint**: pull request 2 green; the owner runs the bench on the branch and compares with T009's run; the comparison goes in the pull request.

## Phase 8: User Story 6 - Skills are files (P2) — pull request 3

- [x] T059 Foundational for Phases 8 and 9, tests failing first in `core/folders/tests.rs` and `paths.rs`: `a_removed_file_is_one_change_and_leaves_the_index` (`cx.folder().remove`: a stale version refused, the change recorded before the disk, a restart finishes or fails it), `a_kept_version_is_read_only_by_the_feature_that_wrote_it_under_that_folder` (`cx.folder().kept`), `a_name_makes_one_file_name` (`paths::slug`: case, spaces, marks, a name of no letters, 48 at most). Then the code (plan D12).
- [x] T060 [US6] `features/job/tests.rs`, failing first: `a_running_job_writes_nothing_to_the_folder` (scenario 1; FR-040).
- [x] T061 [US6] `features/job/skill.rs` tests, failing first: `a_plan_is_written_as_a_skill_and_read_back_the_same`, `a_file_that_is_no_plan_is_refused_whole` (a missing name, a step out of order, an unknown key, a request that holds a `## Steps` line; FR-044). Then the format (research R12).
- [x] T062 [US6] `features/job/tests.rs`, failing first, rewriting the recipe tests: `saving_a_job_writes_a_skill_and_job_run_reads_it` (scenario 2: the file, its version's who and where, the name taken, the limit), `an_agent_runs_a_skill_by_its_name_and_the_person_is_asked_with_its_plan` (a file that is no plan starts nothing; scenario 5), `a_skill_counts_how_it_does_and_the_person_removes_it` (scenario 6; FR-045). Then `job_recipes` goes, `job_skill_counts` comes, `jobs.recipe` becomes `jobs.skill`; `job.save`, `job.run`, `job.remove`, `job.skills` over `cx.folder`; the setting `skills`; the recipes card becomes the skills card. The conformance walk's seed writes a skill.
- [x] T063 [US6] Tests, failing first: `an_agents_edit_to_a_skill_asks_in_any_run` (a chat's, a schedule's and a job's run; scenario 3), `an_edit_that_leaves_no_plan_is_refused_before_anyone_is_asked` (scenario 4), `an_agent_reads_a_skill_and_another_persons_is_unknown`. Then `job.skill` and `job.edit`, their tool words by `specs/047-.../tool-words.md`, the ask's sample; the tool list stays under `MAX_TOOL_LIST_BYTES`.

## Phase 9: User Story 7 - Schedules are files (P3)

- [x] T070 [US7] Spike, kept as tests in `features/schedule/when.rs`: the `oncalendar` crate against fixtures recorded from `systemd-analyze calendar` (ranges, lists, steps, `..`, `hourly`/`daily`/`weekly`, the first Monday, a one-off date, both daylight-saving days in America/New_York). If it fails any, write sesh's own parser of that subset instead (research R8). Passed on all twenty cases: `oncalendar` is adopted, with its row in the component map (`crates/sesh-cli/tests/principles.rs`).
- [x] T070a [US7] Tests, failing first: `today_s_triggers_have_calendar_lines` (every N minutes, a time on some days), `a_line_that_doesnt_parse_is_refused_when_written` (and one that names a zone, never comes or comes too often; FR-043, FR-048), `a_one_off_has_one_time_and_then_none`.
- [x] T070b [US7] `features/schedule/file.rs` tests, failing first: `a_schedule_is_written_as_a_file_and_read_back_the_same`, `a_file_outside_the_shape_doesnt_parse` (an unknown key, a key twice, no `when`, no `tz`, an unknown zone, `run` with a body, neither; contracts/folder.md). Then the format (research R13).
- [x] T071 [US7] `features/schedule/tests.rs`, failing first, rewriting what named a trigger: `a_schedule_fires_from_its_file` (scenario 1: the file, the row's version and path digest, no definition in the row), `the_card_shows_the_next_three_times` (scenario 4), `a_schedule_whose_file_isnt_the_approved_version_is_paused_and_the_person_told` (gone, changed, unreadable; scenarios 2 and 6; FR-046), `a_one_off_reminders_file_goes_when_it_fires` (scenario 3), `cancelling_or_ending_a_schedule_removes_its_file_and_keeps_its_card` (scenario 7; FR-047), `a_watched_page_is_looked_at_on_its_times` (scenario 8). Then `schedule.propose` over `cx.folder`, the scheduler reading `kept` versions, the table losing its definition columns, the old `trigger.rs` gone.
- [x] T072 [US7] Tests, failing first: `making_or_changing_a_schedule_file_asks` (scenario 5: `schedule.edit` in a chat's and a schedule's run; the next three times after the change on the card; a `when` that doesn't parse refused before anyone is asked; the row moves to the new version only on the yes), `a_schedule_runs_a_skill_by_its_file_name`. Then `schedule.edit`, `schedule.list`'s text and version with `full`, the ask card's schedule block from `Shows::Runs` and `Shows::Times` (the core's `Every`, `At` and `Days` go).
- [x] T073 The rest of the stack on the new shapes: the stub's scripted calls (`crates/sesh-stub-llm`: `schedule.propose` with `when`, `skill` for `recipe`), the eval's tasks and long cases that name them (`crates/sesh-cli/src/eval/`), the household stack's steps (`crates/sesh-cli/tests/stack/household.rs`), the README and the operator's commands (`sesh job skills`). `make screenshots` committed.
- [x] T074 ADR 0104 gains its decisions on skills, schedules and the calendar parser; `AGENTS.md`'s lines on schedules and the map row for `core/folders/`; `docs/architecture/solutions-architecture.md` where it names recipes or triggers.

**Checkpoint**: pull request 3 green, a draft: its choices for the owner are in plan.md.

## Phase 10: User Story 8 - A chat's name is its topic (P2) — pull request 3b

The owner, 2026-12-22: topics come from the chat's name in Open WebUI;
a rename renames the folder; the folder's name is the lower-case slug.
Was planned (T090 to T093 as first written): a `topic` feature, entries
in the model picker, `where` and `topics` arguments.

- [x] T090 [US8] `core/seams/webui/tests.rs`, failing first: `a_chats_name_is_read_with_the_persons_own_key` (another person's chat reads as gone; a chat with no reply says so). Then `ChatNames` (`core/topics.rs`), its answer in `core/seams/webui.rs` (`title`, whether a reply is there), the fake's `title`, `Seams::names`, `main.rs` (FR-071; research R10).
- [x] T091 [US8] `core/topics.rs` tests, failing first: `a_chats_name_is_its_topic`, `a_chat_open_webui_hasnt_named_has_no_topic`, `chats_of_one_name_share_a_topic`, `a_chat_keeps_its_topic_when_open_webui_cant_be_read`, `a_chat_that_isnt_the_persons_names_nothing`, `a_run_has_its_chats_topic` (scenarios 1, 2, 5, 9, 10; FR-070, FR-071, FR-073). Then `chat_topics` (owner table, forced RLS), the resolver, `RunOf::topic` read with the run's row, and the relay's call before the hooks (`core/relay/tests.rs`: `a_chats_turn_sets_its_topic_before_the_hooks`).
- [x] T092 [US8] `core/folders/tests.rs`, failing first: `a_topics_file_is_under_its_folder_with_its_own_versions`, `a_topics_slug_and_folder_are_checked_before_the_disk`, `one_change_can_write_the_persons_file_and_a_topics`; `paths.rs`: `a_topics_paths_and_references_map_both_ways`. Then `FolderDecl::topics`, `Folder::within`, `Write::topic`, `Folder::topics`, the index reference of a topic file, and recovery's mapping between a reference and a path (plan D15).
- [x] T093 [US8] `core/topics.rs` tests, failing first: `renaming_a_chat_renames_its_folder` (files, versions, index, nothing left behind), `a_rename_leaves_the_folder_to_another_chat_of_the_old_name`, `a_deleted_or_renamed_chat_holds_no_folder_back`, `a_rename_onto_a_folder_with_files_joins_it_and_moves_nothing`, `a_rename_cut_short_is_set_right_at_start_and_at_the_next_turn` (scenarios 7, 8; FR-076; research R14). Then the move.
- [x] T094 [US8] `features/memory/tests.rs`, failing first: `another_topics_memory_never_loads_and_is_read_by_its_full_path` (a chat of another name, and a chat of none, recall nothing of the topic). Then `Options::place` in `core/index` (plan D18).
- [x] T095 [US8] `features/memory/tests.rs`, failing first: `a_topic_fact_is_saved_under_the_chats_topic`, `topic_paths_are_refused_where_the_chat_has_no_topic`, `a_chat_with_a_topic_loads_profile_recall_topic_then_own_file_names`, `the_topic_is_named_before_a_turn_even_with_no_memory`, `another_topics_memory_never_loads_and_is_read_by_its_full_path`, `an_agent_changes_only_its_chats_topic`, `there_is_no_profile_in_a_topic`, `text_moves_from_the_persons_file_to_the_topics_in_one_change`, `the_card_lists_a_topics_files_and_corrects_one`, `reindex_keeps_the_topics_files`; `features/library/tests.rs`: `a_search_finds_another_topics_file_under_its_full_path` (scenarios 3, 4, 6; FR-072 to FR-075, FR-078). Then `features/memory/place.rs`, the actions, the hook, the card (fixture and `make screenshots`).
- [x] T096 [US8] Stack step in `household_work_stack` (`a_chats_name_is_its_topic`), against the real Open WebUI: a stored chat with a name and a reply, as the interface leaves one; a turn through the relay in that chat that saves under `topic/`; `sesh memory list` shows it under the name's slug; the chat renamed; the next turn; the file under the new slug (FR-071, FR-076; research R10's "not checked here"). The stub's script for it.
- [x] T097 ADR 0104 gains its decisions on topics (d12 to d14) and amends specs/022's "reads only ids and `pinned`"; `AGENTS.md`'s hard rule and map lines; `docs/architecture/solutions-architecture.md`; the README's line on memory; `specs/037` contracts where they list `RunOf`, `FolderDecl` and the folder handle.
- Not in this pull request (plan, "Open, from pull request 3b"): a bench case for topics (the eval's chats aren't stored chats, so they have no name); removing a topic; uploads, skills and schedules in a topic.

## Phase 11: User Story 9 - Folders have roles, and can be shared (P2) — pull request 4

- [ ] T100 [US9] The constitution amended (MAJOR, 5.0.0): principle IV allows a person to share a folder, by their own grant, with another person and that person's agents, and lets the owner approve a grantee's agent's change to it; nothing else is shared, and no one else approves another person's agent. ADR 0105 and its README row. `AGENTS.md`'s isolation lines.
- [ ] T101 [US9] `core/folders/access.rs` tests, failing first: `the_owner_has_every_right`, `a_reader_reads_and_changes_nothing`, `an_editor_edits_as_themself`, `a_grantees_agent_gets_the_least_of_its_rights`, `the_owners_agents_write_everywhere_by_default`, `a_read_only_folder_refuses_every_agents_write`, `a_third_person_finds_nothing`, `a_revoked_grant_answers_as_unknown` (scenarios 1 to 4, 3b, 7, 8; FR-080 to FR-082, FR-084).
- [ ] T102 [US9] `folder_grants`, `folder_settings`, `grants_for`; the check before the owner's transaction; audit to both owners. T101 passes. The conformance walk gains a grantee and a third person for every folder action.
- [ ] T103 [US9] The folder card: files, versions, an editor's edit with its diff, the grants and the agent setting for the owner (FR-083). Fixtures; screenshots. `sesh share` and `sesh folder agents` commands.
- [ ] T103a [US9] Tests, failing first: `an_ask_grantees_change_waits_for_the_owners_yes`, `the_ask_goes_to_the_owner_never_the_grantee`, `no_standing_rule_covers_a_grantees_ask`, `a_profile_or_skill_change_under_ask_asks_once` (scenario 3a; FR-088). Then the ask through `core/asks.rs` to the owner, its card, fixtures and screenshots.
- [ ] T104 [US9] Tests, failing first: `no_agent_action_touches_a_grant` (scenario 5; FR-085), `shared_memory_is_labeled_as_the_owners_and_never_loaded_as_the_grantees`, `a_grantees_change_to_the_owners_profile_asks_the_owner_even_with_write` (a grantee person and a grantee's agent, under `write`, `editor` and `ask`; FR-086), `removing_a_person_removes_their_grants` (FR-087).
- [ ] T105 [US9] How a shared topic reaches the grantee's chats, settled first (topics are a chat's name since pull request 3b, not picker entries). Then tests, failing first: `a_shared_topic_chat_loads_the_grantees_profile_not_the_owners` (scenario 6). Then the code.
- [ ] T106 [US9] Stack step in `household_stack`: two people, a shared topic, a reader, an editor, a revoke.

## Phase 12: Polish

- [ ] T080 `docs/architecture/solutions-architecture.md`, the diagram (`diagram.jsx`, `docs/architecture.svg`), `AGENTS.md` (the files rule names the person's folder; the map row for `core/folders/`).
- [ ] T081 `make check`; every stack group; `make screenshots` committed.
- [ ] T082 The owner's bench comparison, speed and memory use (no bars), on his Mac: `feature/folder-store` against main of that day (his to run), before the branch merges to main.

## Dependencies

- Phase 2 needs nothing and merges first. Phase 3 blocks Phases 4 to 9.
- Phase 5 and 6 need Phase 4. Phase 7 needs Phase 3 only. Phase 9 needs Phase 8 (a schedule runs a skill). Phase 10 needs Phases 3, 4 and 5. Phase 11 needs Phase 10.
- T059 blocks T062 and T071. T061 blocks T062; T070 and T070b block T071; T062 blocks T072's skill test.
- [P] within a phase: T012 and T015; T050 and T051; T060, T061 and T070b.
