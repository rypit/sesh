# Plan: Spec 102, fixes from the architectural reviews

## D1. A job's script calls (FR-001, FR-002)

`observe::Tool` gains `from_script`, set by `/call` (`core/agents/call.rs`).
`reserve` counts a call unless it takes long work, is a script, comes from
a script in a job's run, or the sitting is closed. The closed check is
unchanged, so a closed sitting still refuses a script's calls.

## D2. An unknown outcome (FR-003, FR-004)

`Kernel::run`: on a failed commit after the handler returned, a change of
a feature that `reaches_outside` (a declared outside service, a
credential or a session) fails with `UNKNOWN_OUTCOME` (503) and writes
its run entry as `unknown` in its own transaction. The stored-call path
reads `Logged::Failed` with that reason as `unknown`.

## D3. Deferred leases (FR-005)

`deferred.claimed_at`. `claim` first puts back items running since before
`now - deferred_lease_secs`; `run_item` runs the handler under
`tokio::time::timeout(lease)`. `recover_deferred` stays for the start.

## D4. Open WebUI's bumps (FR-006)

`.github/dependabot.yml`: the services group excludes `*open-webui*`.
`webui.rs` test `the_switch_list_is_read_from_the_pinned_open_webui`.

## D5. The documents (FR-007)

As listed. No principle changes; ADR 0099 records D1 to D4.
