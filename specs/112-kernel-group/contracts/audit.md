# Contract: the audit calls

Outside the kernel's action path, an audit row is written in one of three ways.

## `Audit::step(entry, step, ended)`

For a core step that changes something.

1. `entry` is written with outcome `attempted`. If it can't be, `step` is never polled and the call returns `Err(Unavailable)`: the caller tells whoever asked that the audit log is unavailable and nothing was changed.
2. `step` runs.
3. `ended(&result)` gives the outcome row's `Outcome` and, if it differs, its reason; the row is `entry` with those. If it can't be written the row is lost (below); the step's result is returned all the same.
4. The call returns `Ok(result)`.

## `Audit::note(&entry)`

For a refusal, a count, or a record of what already happened. Never stops the work. If it can't be written the row is lost.

## `Audit::write(&entry)`, handled

For a step that can't fail once begun (a takeover) or a path that already refuses without its row. The caller acts on the `Result`: it never binds it to `_`.

## A lost row

`tracing::warn!` "an audit row was lost" with the actor's kind, the feature, the action and the outcome: no owner, no agent, no arguments, no reason. `Audit::lost()` counts them since the gateway started.

## The check

`crates/sesh-cli/tests/principles.rs` `no_audit_write_is_discarded` fails on a statement outside `core/audit.rs` that binds an audit write's result to `_`.
