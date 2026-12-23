# Quickstart: checking the features group

Everything runs in a checkout with Docker for the tests' Postgres.

## Before the change (once, on main)

```sh
make test-db
cargo build -p sesh-gateway
mkdir -p target/113 && cd target/113
../debug/sesh-gateway features > features.main.json
../debug/sesh-gateway schema   > schema.main.json
```

The commands and each agent's tools are held by the tests
(`the_operator_lists_and_runs_every_features_commands_with_the_admin_token`,
the tool list's budget and words tests); a dump of both is written by
the task that compares them.

## After each story

```sh
cargo test -p sesh-gateway          # unit, kernel, conformance, features
cargo test -p sesh-core
cargo test -p sesh-cli --test principles --test specs
```

Expected: every test passes; no existing test's expected value has
changed except those the tasks name (a test feature's id in an audit
row; `servers` to `server` for the docs feature).

## What proves each story

| Story | Check |
| --- | --- |
| 1 | `the_core_names_no_feature_and_a_feature_names_no_other` with no exception for `"job"` or `"schedule"` in `core/runs/`; `rg -n "SourceKind|Background::|InJob" crates/sesh-gateway/src` finds nothing; the core's tests of a sitting run against the second test feature; `features/job` and `features/schedule` tests pass unchanged |
| 2 | `rg -n "job_calls|job_made|take_run|sitting_spent|sitting_of|sitting_calls|ran_out\(|work_left_by|work_unfinished|work_known|work_begin|tool_takes" crates/sesh-gateway/src` finds nothing; the tests of `cx.runs()`'s guards |
| 3 | `a_tool_the_feature_did_not_declare_is_refused_and_nothing_is_sent`; `each_google_feature_asks_for_the_services_it_did`; the walk's status check; `rg -n "fn status|fn missing" crates/sesh-gateway/src/features/google_*` finds nothing |
| 4 | the build; `every_registered_feature_conforms`; `diff` of `sesh-gateway features` and `sesh-gateway schema` against the saved files shows nothing; `git diff --stat main -- 'crates/sesh-gateway/src/features/*/mod.rs'` shows at least 150 fewer lines |

## The whole change

```sh
make check
```

and, in CI on the pull request, every stack group (a job run end to
end, a schedule that starts a recipe, the Google features against
their fakes, `sesh <feature> status`).
