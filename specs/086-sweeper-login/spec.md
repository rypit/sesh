# Spec: every owner's rows on a login of their own

- **Feature**: 086-sweeper-login
- **Date**: 2026-12-15
- **Issue**: #196 ([rypit/sesh#196](https://github.com/rypit/sesh/issues/196)),
  a follow-up of the threat model (#162, F28)
- **Decision**: ADR 0082 (the core's sweeps across every owner use a
  second database login, the only role the owner policy lets see every
  owner's rows)
- **Builds on**: ADR 0043 d24 (the owner is enforced by Postgres; only
  the core opens a transaction across owners), specs/008 (each login
  only from its own network)

## Why

The owner policy let any transaction see every owner's rows once it set
`sesh.all_owners` to `on`. Only the core's code set it, but any
statement on the gateway's login could set it too, so a bug or an
injection in the gateway's SQL could read across people with one
`set_config`.

## What the operator sees

1. A new secret, `SWEEPER_DB_PASSWORD`, which `sesh init` writes and
   `sesh up` makes when it is missing, and which rotates as the
   gateway's database password does.
2. A new database login, `sesh_sweeper`, on the gateway's database
   network only.

## Requirements

- FR-001 The owner policy admits a row whose `owner` is the
  transaction's `sesh.owner`, or any row to the role `sesh_sweeper`;
  no setting admits every owner's rows.
- FR-002 `sesh_sweeper` logs in only to the `gateway` database, only
  from the gateway's database network, with no administrative right;
  it holds the gateway's rights by membership of `sesh_gateway`, and
  `sesh_gateway` is not a member of it.
- FR-003 The gateway gets `SESH_SWEEP_DATABASE_URL` and refuses to
  start without it. Its pool keeps the sweeper's connections apart
  (at most 4); a transaction for every owner begins only on one of
  them, and a transaction for one owner never does.
- FR-004 Every sweep across owners in the core (the scheduler, deferred
  work, the index, notifications, confirmations, posts, file
  references, the channel, the kernel's own) uses the sweeper's login.
- FR-005 The eval's database has both logins, with passwords new each
  run.

## Out of scope

- A separate process or container for the sweeps (the issue's "own
  service"): see ADR 0082's alternatives.
