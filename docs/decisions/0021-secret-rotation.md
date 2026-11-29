# 0021. Secrets are classed, never silently regenerated, and rotated one at a time

- **Status**: Accepted
- **Date**: 2026-11-29
- **Feature**: specs/014-secret-rotation
- **Supersedes / Amends**: specs/004's setup of the secret store (now resumable); the advice "delete the line and run `sesh up`" for changing a secret

## Context

Infisical stays sesh's secret store (ADR 0007). The review in issue #17 found two ways its setup and upkeep could destroy data:

- **Setup could strand itself.** The bootstrap's one-time admin token was kept in memory until every later step succeeded. A failure in between lost it, and Infisical refuses a second bootstrap.
- **The only way to change a secret was to delete it and run `sesh up`,** which generates any missing key. For `INFISICAL_ENCRYPTION_KEY`, that makes every stored credential unreadable, with no warning.

Changing a password by hand is also error-prone. Several services keep their admin password in their own database after first start, so changing the environment alone breaks sesh's own sign-in.

## Decision

1. **One table, `SECRETS`, names every secret sesh writes:** its class, the services that read it, how a new value is applied, and its purpose. Tests tie it to the Compose files and to every key sesh writes. There are four classes:
   - **rotate:** sesh changes it everywhere and recreates its readers;
   - **rotate, signs out:** the same, but sessions or a phone must sign in again, so the operator confirms with `--yes`;
   - **keep:** never rotated, because it encrypts stored data (`INFISICAL_ENCRYPTION_KEY` and `LITELLM_SALT_KEY`);
   - **setup only:** used once at setup, or changed only in the service's own settings.
2. **The router's master key is split.** `LITELLM_SALT_KEY` (keep) now encrypts what LiteLLM stores, so the master key can be rotated. An existing install's salt key is set to its current master key, so nothing it encrypted is lost. A key filled this way is a **derived** key.
3. **`sesh up` never regenerates a lost key.** `secrets-meta.toml` records every key an install has, as names and times, never values. On a stack with data:
   - a key in the record but missing from `secrets.env` stops `sesh up` before anything changes, naming its newest backup (and, if it can be rotated, `sesh secret rotate`);
   - a key in neither was added by a newer sesh, and is generated, so upgrading stays `sesh up` alone;
   - a keep key is guarded whenever the stack has data, record or not.
4. **Setup resumes.** Each value Infisical returns is saved before the next call. A rerun skips each saved step, reads universal auth before enabling it, and treats "already a member" as done. A lost admin token stops `sesh up` with two ways out:
   - restore the newest backup;
   - `sesh secret reset-store --yes`, which deletes every stored credential and says so.
4a. **sesh has its own admin login for the secret store.** It is universal auth on the setup's admin identity, made by `sesh up` while the setup's token still works. Admin tokens are fetched with it on demand. A new `INFISICAL_AUTH_SECRET` voids the setup's token but not this login, so the auth secret can be rotated. Only the encryption key can't, and nothing is migrated.
5. **Rotation is one secret, end to end:** `sesh secret rotate <NAME>`.
   1. Refuse unless the stack is up.
   2. Take the lock.
   3. Back up `secrets.env` (the newest ten are kept, private to the operator).
   4. Apply the value where it lives: a Postgres role, a service's own admin account, or a new router key.
   5. Save it atomically.
   6. Run `sesh up`, which recreates exactly the containers whose settings changed.
   7. Check the readers, then retire the old value (a router key deleted, the gateway's old Infisical client secret revoked).

   A value is saved only after it is applied, so a failure before the save changes nothing. A failure after it names which services have the new value, and offers `--resume` or the backup.
6. **Each adopted service is still reached through one module:**
   - Paperless's and Miniflux's admin passwords change through two gateway admin routes, in `connectors/docs.rs` and `connectors/feeds.rs`;
   - Open WebUI's changes through the CLI's new `webui.rs`, its only route to Open WebUI's API;
   - Infisical's through `infisical.rs`.
7. **No value is printed, logged, audited or put on a command line.** Values go to containers by environment, stdin or a loopback request body.

## Alternatives

- **Replacing Infisical with an encrypted file or the OS keychain** (the review's #6). This was decided against earlier: Infisical stays, and this ADR makes it durable.
- **Refusing every missing key on a stack with data.** It would block every upgrade that adds a password.
- **Making the router's master key keep.** It's the most powerful key on the router, and the one most worth rotating.
- **Zero-downtime rotation for every secret.** Recreating a service briefly interrupts it, which is acceptable on a household server. Only the gateway's Infisical login is replaced before the old one is revoked, so stored credentials stay reachable throughout.

## Consequences

- **Every new generated secret needs a `SECRETS` row,** and the table's tests fail otherwise (AGENTS.md).
- **`sesh up` can now stop on a lost key** where it used to regenerate it. The message names the fix.
- **`sesh doctor` checks that the gateway can sign in to the secret store.**
- **New files in the data directory:** `secrets-meta.toml`, `backups/secrets/` and `.rotate.lock`.
- **Scheduled rotation and household credentials** (mail tokens, site logins) stay out of scope. Those are replaced by connecting again.
