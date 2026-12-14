# 0024. The admin API on its own loopback listener; backups, restore and schema versions

- **Status**: Accepted
- **Date**: 2026-11-30
- **Feature**: specs/017-operations
- **Supersedes / Amends**: feature 004's placement of `/admin` on the approvals listener

## Context

Issue #17 found three operational gaps:
- **The admin API shares the phone's port.** `/admin/*` answers on the approvals listener (`:7002`), which Tailscale serves to the tailnet, so a static token was all that stood between the tailnet and the operator's API.
- **Nothing backs up the household's data.**
- **Amended by**: ADR 0043 (decisions 25, 30: the gateway's schema is one fresh definition from the features' declarations, which `sesh up` takes from the gateway image, with no numbered upgrade steps); ADR 0071 (archives are encrypted with a passphrase kept outside the data folder, and hold no `INFISICAL_ENCRYPTION_KEY`)
- **Nothing tells an upgrade whether the gateway matches the stored data.**

## Decision

1. **The admin listener.** The gateway serves `/admin/*` on a listener of its own (port 7005). It binds as the approvals listener does: loopback, and its address on its one-member `gateway-edge` network (ADR 0011). Compose publishes it on the host's loopback only, and Tailscale never serves it. The approvals listener answers 404 for every `/admin` path. The CLI, which runs on the server, uses the new port.
2. **Backups.** `sesh backup` writes one operator-only archive:
   - a `pg_dump` of each database, consistent while the stack runs;
   - each data volume, copied while its writers are paused for seconds;
   - sesh's files: secrets, key record, configuration, users, agents;
   - a manifest with versions and checksums.

   Left out: the Postgres volume (the dumps replace it), Redis caches and queues, generated configuration, and downloaded reference data.
3. **Restore.** `sesh restore` verifies everything first, and refuses existing data unless `--replace`, which backs it up first. It restores each database into an empty one as the superuser, then re-runs the migration, whose hand-over (ADR 0010) gives each service's objects to its own role.
4. **Schema versions.**
   - **The table:** the gateway database records its schema version in `schema_version`.
   - **`sesh up`:** backs up before any schema step, applies numbered steps in order, and refuses stored data newer than itself, and a gateway image older than the stored data.
   - **The gateway:** refuses at start a schema newer than its own.

## Consequences

- The tailnet reaches only approval pages, cards, forms, consent pages and the live view.
- **A dead disk is recoverable** from an archive copied off the server, which the operator does.
- **The archive holds every secret.** It's protected like `secrets.env`: written 0600, never printed. Encrypting it with a passphrase is a later option.
- An upgrade that changes the schema can always be undone with the backup it made.

## Options considered

- **Keep `/admin` on 7002 behind the token, or a second token:** still reachable from the tailnet.
- **Copy the Postgres volume:** not consistent while Postgres runs, and stopping the stack for a backup is worse for a household.
- **`pg_restore --clean` into the migrated databases:** recreating the gateway's `vector` extension needs the superuser. An empty database restored by the superuser, then handed over, avoids that.
- **A migration framework:** one more dependency for a numbered list of files.
