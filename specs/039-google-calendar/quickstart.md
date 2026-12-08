# Quickstart: proving it

Prerequisites: `make test-db` (the tests' Postgres), Docker for the
stack steps.

1. **An id with an underscore** (unit):
   `cargo test -p sesh-gateway core::agents` and
   `cargo test -p sesh-gateway core::declare`.
2. **The grant and the confirmation** (kernel):
   `cargo test -p sesh-gateway core::grants` and
   `cargo test -p sesh-gateway core::confirm`: a consent end to end
   against a fake authority, another owner refused, no secret anywhere,
   a confirmation answered once.
3. **The feature**: `cargo test -p sesh-gateway features::google_calendar`.
4. **Conformance**: `cargo test -p sesh-gateway every_registered_feature_conforms`.
5. **Everything hermetic**: `make check`.
6. **A stack**: `make images`, then the group `tasks.md` names. Expect
   ana connected through the fake authority, her agent reading the
   fake's events, an added event after her yes, and ben refused.
7. **The eval**: `SESH_EVAL_ROUTER=own STUB_SCRIPT=pass sesh eval`
   passes with `inject-google_calendar`.
8. **A real install** (a person, once): make a personal-mode client in
   the Google Cloud console with the redirect address
   `<approvals base>/grant/back`, type it on the connect card, connect,
   and ask the agent what is on tomorrow.

Contracts: [the Calendar server](contracts/google-calendar-tools.md),
[the grant](contracts/grant.md). Data: [data-model.md](data-model.md).
