# Quickstart: proving the watcher is gone

Prerequisites: `make test-db` (the tests' Postgres on
`127.0.0.1:55432`). Run one `cargo test` process at a time.

1. **The feature.** `cargo test -p sesh-feature-schedule`
   - the declaration reaches nothing and `propose` has no `watch` key;
   - a call that names a page is refused before anyone is asked;
   - every other schedule test passes unchanged (FR-009).
2. **The core.** `cargo test -p sesh-gateway-core`
   - a component a feature didn't declare, and a path that leaves its
     address, are refused unsent; no test asks for a whole address.
3. **Every feature.** `cargo test -p sesh-features`
   - the conformance walk passes untouched;
   - `job`, `library`, `memory` and `schedule`, and only those, reach
     nothing outside sesh (SC-002).
4. **The structure.** `cargo test -p sesh-cli --test principles` and
   `--test specs`
   - `a_feature_reaches_only_services_at_one_address` passes, and its
     planted cases fail it.
5. **The stub.** `cargo test -p sesh-stub-llm`
6. **Everything.** `make check`
7. **The pictures.** `make screenshots`: under
   `docs/screenshots/cards/schedule/` the four `ask-propose-watch-*`
   pictures are gone, four `ask-propose-every-*` are new and the list
   card's are redrawn; `git status docs/screenshots` shows nothing
   outside that folder.
8. **No trace.** `git grep -n -i "watch" -- crates/features/schedule
   README.md AGENTS.md docs/architecture` and `git grep -n
   "Hosts::\|page_digest\|seen_digest\|schedule-watch\|/pier" --
   crates` find only the tests that prove each is gone and the
   structure check's own words (SC-004).
9. **CI.** Every job green on the pull request's latest commit; the
   stack groups (`household_stack`, `household_work_stack`, …) prove
   schedules on a running stack as before.
