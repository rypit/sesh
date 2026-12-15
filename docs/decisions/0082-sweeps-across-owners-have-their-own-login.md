# 0082. Sweeps across every owner have their own database login

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/086-sweeper-login
- **Supersedes / Amends**: amends ADR 0043 d24 (how a transaction
  across owners is held)

## Context

ADR 0043 d24 has Postgres enforce the owner: every owner-scoped table
has forced row-level security, and only the core may open a
transaction across owners. The policy admitted every owner's rows when
the transaction set `sesh.all_owners` to `on`. The kernel kept that
switch to the core, but Postgres didn't: any statement on the gateway's
login could set it, so one bug or injection in the gateway's SQL could
read or change every person's rows (threat model F28, #196).

## Decision

1. The policy admits every owner's rows to one role, `sesh_sweeper`,
   by `current_user`, never by a setting. One owner's rows stay
   admitted by `sesh.owner`.
2. `sesh_sweeper` is a second login to the `gateway` database, with
   its own password (`SWEEPER_DB_PASSWORD`), accepted only from the
   gateway's database network, with no administrative right. It holds
   the gateway's rights as a member of `sesh_gateway`; `sesh_gateway`
   is not a member of it, so the gateway's login can't `SET ROLE` to it.
3. The gateway keeps the sweeper's few connections apart in its pool.
   A transaction for every owner begins only on one of them, and a
   transaction for one owner only on the gateway's own login, so the
   sweeper's connections never carry a feature's statements.

## Alternatives

- **A separate service for the sweeps**, as the issue suggested: the
  sweeps (the scheduler, deferred work, the index, notifications) would
  run in their own container with only the sweeper's password. That
  also keeps the password from a compromised gateway process, but the
  sweeps call the kernel, the features' hooks and the model channel, so
  it would split the core in two, with a protocol between the halves.
  The threat here is a statement on the gateway's login, which this
  closes; a compromised gateway process already holds the secret
  store's credentials. Left for later if that threat is taken on.
- **Keep the setting, guarded by a function**: a `SECURITY DEFINER`
  function that sets `sesh.all_owners` only for an allowed caller.
  Postgres can't tell the core's call from an injected one on the same
  login, so it would guard nothing.
- **A role without login, entered with `SET ROLE`**: the gateway's
  login would have to be a member of it, and any statement could enter
  it.

## Consequences

- One more generated secret and one more login rule; `sesh up` makes
  the password on an install that lacks it.
- A core sweep that forgets `Pool::sweep` fails at `begin`, in tests
  and in use, not silently.
- The strict stack checks that every owner policy is the sweeper's
  alone and that the gateway's login can't become it.
