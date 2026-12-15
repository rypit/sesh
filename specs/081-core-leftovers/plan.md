# Plan: The core's leftovers from the threat model

## Constitution Check

- I, II: no new way out; the proxies refuse more. Complies.
- IV: an upload is given to a person only when it is surely theirs.
  Strengthened.
- V: a call is judged by the run it was made in, not the next one.
  Strengthened.
- VI: the run's id comes from the gateway and goes back through the
  runtime, never from the model; a named run is checked against the
  agent's own. Complies.
- III, VII, VIII, IX: no change. No new dependency.
- X: each rule has a test (below).

## Changes

- `core/outside.rs`: Teredo in `outside_home`.
- `proxy.rs`: `Route::own`, `--own <ip>` in `parse`; `main.rs` calls
  `set_own_addresses` before `proxy::run`.
- `sesh-cli/src/ways_out.rs`: `overlay` writes `ntfy-out`'s command
  with the own addresses, and in a household `searxng-out`'s and
  `feeds-out`'s.
- `features/docs/client.rs`: `find_unassigned` returns a match only
  when it is the only one.
- `core/seams/runtime.rs`, `core/relay/mod.rs`: `x-sesh-run` on the
  request to the runtime (`RUN_HEADER`).
- `core/agents/mcp.rs`: `direct` and `execute` take the run the call
  names (`_meta` `sesh/run`); `Kernel::running_run`.
- `runtime/src/agent.js`, `runtime/src/tools.js`: the turn's run, read
  from the header, sent in each call's `_meta`.

## Tests

- `core/outside.rs`: `home_network_addresses_are_not_public`.
- `proxy.rs`: `it_takes_a_port_and_what_it_opens`.
- `sesh-cli/src/ways_out.rs`: `the_proxies_know_the_homes_own_addresses`.
- `features/docs/tests.rs`: `same_named_uploads_are_not_given_away`.
- `core/seams/runtime.rs`, `core/relay/tests.rs`: the header.
- `core/agents/tests.rs`: `a_call_runs_only_in_the_run_it_names`.
- `runtime/test/tools.test.js`: `_meta` on each call.
