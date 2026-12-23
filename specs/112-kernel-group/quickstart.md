# Quickstart: seeing the kernel group work

```sh
make test-db
cargo test -p sesh-gateway asks::          # the ask's lifecycle and where it stands
cargo test -p sesh-gateway stored          # the three stored calls through one path
cargo test -p sesh-gateway with_cx         # contexts, and the wake
cargo test -p sesh-gateway audit           # step, note, and the audit log down
cargo test -p sesh-cli --test principles   # the three structural checks
make check
```

What to look for:

- `an_ask_past_its_time_is_expired_wherever_it_is_read`: one late, unmarked ask read by the gate, the card, the press, the status page, a job's wait and the answer.
- `a_stored_call_is_refused_the_same_way_whatever_approved_it`: the agent removed, its owner changed, its feature withdrawn, bad arguments, a failing check, each for an ask, a confirmation and a list row.
- `deferred_work_added_anywhere_wakes_the_worker`: a hook, a job source and an action each add work; the worker is woken after the commit and not after a rollback.
- `with_the_audit_log_down_no_core_step_changes_anything` and `a_lost_row_is_counted_and_the_work_carries_on`.
- In `principles.rs`, each check's planted violation fails it.
