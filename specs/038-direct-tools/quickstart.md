# Quickstart: proving it

Prerequisites: `make test-db` (the tests' Postgres), Docker for the
stack steps.

1. **The surface** (unit):
   `cargo test -p sesh-gateway core::agents` — the list is the offered
   actions, a direct call acts, an ungranted `execute` is refused.
2. **Conformance**: `cargo test -p sesh-gateway
   every_registered_feature_conforms`.
3. **Everything hermetic**: `make check`.
4. **A stack without an executor**: `make images`, then
   `make stack-test STACK_TESTS=household_stack`. Expect no
   `executor-*` container (`docker ps`), and the chat's steps passing.
5. **The grant**: the group named in `tasks.md` for US3. Expect one
   `executor-<granted agent>` and the two-call script's result.
6. **The eval, both ways**: `make stack-test STACK_TESTS=eval_stack`,
   or by hand in stub mode:
   `SESH_EVAL_ROUTER=own STUB_SCRIPT=pass sesh eval`, then the same
   with `--scripts`; `sesh eval compare` prints which run had scripts.

Contracts: [contracts/tools.md](contracts/tools.md). Data:
[data-model.md](data-model.md).
