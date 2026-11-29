# Research: Durable secret-store setup and secret rotation

## R1. Every secret: where it lives, and its class

**Decision**: There are four classes. The spec's three, plus one found while planning:

- **rotate**: sesh changes it everywhere and restarts the services that read it.
- **rotate, signs out**: as above, but people or sessions must sign in again. It needs `--yes`.
- **keep**: never rotated, because it encrypts stored data.
- **setup only**: used once at setup, or changed only inside the service itself; sesh doesn't rotate it.

| Secret | Read by | Applied by rotation | Class |
|---|---|---|---|
| `POSTGRES_PASSWORD` | Postgres (superuser `sesh`) | `ALTER ROLE sesh PASSWORD` over the local socket. Nothing restarts, since sesh administers Postgres only through `docker compose exec` and the local socket. | rotate |
| `GATEWAY_DB_PASSWORD` and the service DB passwords (`OPENWEBUI_`, `LITELLM_`, `INFISICAL_`, `PAPERLESS_`, `MINIFLUX_DB_PASSWORD`) | their service | The migration, which already sets every role's password from its psql variable (`up/mod.rs` `migration_sql`), then the service is recreated. | rotate |
| `REDIS_OPENWEBUI_`, `REDIS_INFISICAL_`, `REDIS_PAPERLESS_PASSWORD` | the Redis (`--requirepass`) and its one client | Both are recreated. The Redis keeps no data that outlives a restart for sesh's purposes (caches and queues). | rotate |
| `SEARXNG_SECRET` | SearXNG (signs its own cookies) | SearXNG is recreated. | rotate |
| `LITELLM_MASTER_KEY` | LiteLLM; sesh `up` (creates the client keys) | LiteLLM is recreated. The client keys are LiteLLM's own records, unaffected. | rotate, once `LITELLM_SALT_KEY` exists (R3) |
| `LITELLM_SALT_KEY` (new) | LiteLLM (encrypts credentials it stores) | Never rotated. | keep |
| `WEBUI_ROUTER_KEY`, `EVAL_ROUTER_KEY`, `AGENT_<NAME>_ROUTER_KEY` | Open WebUI, `sesh eval`, each agent runtime | A new LiteLLM key is created with the same aliases; the consumer is rewritten and recreated; then the old key is deleted. | rotate |
| `AGENT_<NAME>_API_KEY` | the agent runtime, and the gateway's chat listener that calls it | The runtime's files are rewritten, then the runtime and the gateway are recreated. | rotate |
| `WEBUI_SECRET_KEY` | Open WebUI (signs its session tokens) | Open WebUI is recreated, and everyone signs in again. sesh stores no Open WebUI connection secrets of its own; models come from LiteLLM by environment. | rotate, signs out |
| `WEBUI_JWT_SECRET` | Open WebUI (signs the user header) and the gateway's chat listener | Both are recreated. Chats in flight are cut. | rotate, signs out |
| `WEBUI_ADMIN_PASSWORD` | Open WebUI's admin account (set from the environment only when the account is first made) | Changed through Open WebUI's own password-change call, signed in with the old value, then saved. The call goes through a new module, `crates/sesh-cli/src/webui.rs`, the CLI's only route to Open WebUI's API (R5). | rotate |
| `INFISICAL_ENCRYPTION_KEY` | Infisical (its root encryption key) | Never rotated. | keep |
| `INFISICAL_AUTH_SECRET` | Infisical (signs sessions, machine tokens and the bootstrap's admin token) | Infisical is recreated, and the gateway signs in again. A new value voids the bootstrap's admin token, which can't be issued again (`rotation_stack` found this), so sesh signs in as the admin with its own login (R4a) and the rotation refuses until it has one. | rotate, signs out |
| `INFISICAL_SETUP_TOKEN`, `INFISICAL_ADMIN_PASSWORD`, `INFISICAL_ADMIN_TOKEN` | Infisical's one-time bootstrap, and its admin account | Not rotated by sesh: the admin's password is changed in Infisical's own UI, and the admin token isn't reissued by the bootstrap. | setup only |
| `INFISICAL_GATEWAY_CLIENT_SECRET` (and its id, R4) | the gateway | Infisical issues a new client secret, the gateway is recreated with it and checked, then the old one is revoked (FR-012). | rotate |
| `NTFY_GATEWAY_PASSWORD` | ntfy (hashed in its config) and the gateway | The ntfy config is rewritten, then ntfy and the gateway are recreated. | rotate |
| `NTFY_PERSON_PASSWORD`, `NTFY_PASSWORD_<USER>` | ntfy, and the person's phone app | The ntfy config is rewritten and ntfy recreated. The command says that person must re-enter the new password in the ntfy app. | rotate, signs out |
| `SESH_GATEWAY_ADMIN_TOKEN` | the gateway and the CLI | The gateway is recreated. | rotate |
| `PAPERLESS_ADMIN_PASSWORD` | Paperless's admin (set from the environment only when the account is first made), and the gateway | Changed through the gateway's admin API, which reaches Paperless only through `connectors/docs.rs` (R5). Then the gateway and Paperless are recreated. | rotate |
| `PAPERLESS_SECRET_KEY` | Paperless (Django: sessions and signed links) | Paperless is recreated. Paperless stores mail-account passwords in its database without this key, so nothing stored is lost. | rotate, signs out |
| `MINIFLUX_ADMIN_PASSWORD` | Miniflux's admin (created by `CREATE_ADMIN` only when missing), and the gateway | Changed through the gateway's admin API, which reaches Miniflux only through `connectors/feeds.rs` (R5). Then the gateway and Miniflux are recreated. | rotate |

**Rationale**:
- **Admin passwords in Open WebUI, Paperless and Miniflux** are kept by each service in its own database after first start. Changing only the environment variable would leave the old one working and break sesh's own sign-in, so each is changed through the service.
- **The setup-only values** can't be changed without Infisical's interactive flows. Listing them, and saying where to change them, is honest. Pretending to rotate them isn't.

**Alternatives considered**:
- **Treating every admin password as "keep":** rejected, because these are exactly the passwords an operator wants to change after a leak.

## R2. `sesh up` never regenerates a key whose data exists

**Decision**:
- **A key record tells a lost key from a new one.** `secrets-meta.toml` lists every key the install has, with when it was made and last rotated, never a value. `Secrets::save` keeps it in step with the file, so a key sesh removes on purpose (`user remove`, `agent remove`, `reset-store`) leaves the record too. A key missing from `secrets.env` but still in the record was lost. A key in neither was added by a newer sesh, and is generated as today (specs/007 FR-007: upgrading is `sesh up` alone).
  - An install from before 014 has no record. Its first `sesh up` writes one from the keys the file has, before anything is generated.
- **When the stack already has data, `sesh up` generates no lost key.** It stops and lists the missing names. For each one it names:
  - the newest backup of the secrets file that holds it;
  - for a **rotate** key, `sesh secret rotate <NAME>`, which can set a new value without the old one where the service allows (R6);
  - for a **keep** key, only the backup, and what is lost without it.
- **A keep key is guarded whenever the stack has data,** even if the record is gone too.
- **The stack has data when** either of these is true:
  - `secrets.env` holds any Infisical setup value (`INFISICAL_ORG_ID` and after);
  - Docker has the project's Postgres volume.

  `sesh init` on a new machine still generates everything.

- **Derived keys are filled, not refused.** A key whose `SECRETS` row names a source key is set from the source's current value when it's missing. Today that's only `LITELLM_SALT_KEY`, from `LITELLM_MASTER_KEY` (R3). It happens before the guard runs, so an existing install upgrades without stopping.
- **The Postgres volume's name** is taken from `deploy/compose.yaml` (`postgres-data`) and the project name (`sesh`), not written as a literal. A test checks both agree.

**Rationale**:
- Generating a missing `INFISICAL_ENCRYPTION_KEY` destroys every stored credential.
- Generating a missing service password silently desynchronises the services that already stored the old one, such as the admin accounts.
- Stopping is always recoverable; guessing isn't.

**Alternatives considered**:
- **Refusing every missing key on a stack with data:** rejected while implementing. It would block every upgrade that adds a password, which `sesh up` generates today by design.
- **Refusing only the keep keys:** rejected. A regenerated admin password breaks sign-in in a way that looks unrelated.

## R3. The router's master key also encrypts

**Decision**:
- **LiteLLM encrypts the credentials it stores** with `LITELLM_SALT_KEY`, and falls back to `LITELLM_MASTER_KEY` when that is unset. sesh sets no salt key today.
- **sesh adds `LITELLM_SALT_KEY`, class keep.**
  - **New installs** generate it.
  - **Existing installs** get it set to the current master key's value on their next `sesh up`, so anything LiteLLM already encrypted still decrypts.
- **After that, the master key is rotatable.**

**Rationale**: It splits the one value that both authorises and encrypts, which is the only way to make the master key rotatable without losing data.

**Alternatives considered**:
- **Making the master key keep:** rejected, because it's the most powerful key on the router and the one most worth rotating.

## R4. Durable, idempotent Infisical setup

**Decision**:
- **Each value is written to `secrets.env` as soon as the reply arrives,** before the next call: the admin token, org id, project id, gateway identity id, client id, client secret and its id.
  - **What's new:** `INFISICAL_GATEWAY_IDENTITY_ID` and `INFISICAL_GATEWAY_CLIENT_SECRET_ID` are saved for the first time.
  - **How:** `ensure` takes a save callback.
- **Each step looks before it creates:**
  - **the project:** by name, in the admin's projects;
  - **the gateway identity:** by name, in the organisation's identities;
  - **universal auth:** read first, enabled only if missing;
  - **a client secret:** made only if none is saved;
  - **the membership:** created, and "already a member" counts as done.
- **A missing admin token after setup** (an org id saved, no token) stops `sesh up` with the recovery paths. So does a bootstrap that Infisical refuses as already done.
  - **Restore:** the newest secrets backup that holds the token.
  - **Reset:** `sesh secret reset-store`, which removes Infisical's database and volume, says plainly that every stored credential is deleted, and needs `--yes`.
- **Lookups are by saved id first.** A value is saved the moment it arrives, so a rerun skips every step whose result is saved. The only window left is a crash between Infisical creating something and the save, which is a moment, not a failed step. Universal auth is read before it is enabled, and an "already a member" reply counts as done, since those two can be repeated after a reply is lost.
- **The exact Infisical routes are pinned to the stack's Infisical version,** and checked by the stack test:
  - list projects: `GET /api/v1/projects`;
  - the organisation's identities: `GET /api/v2/organizations/{org}/identity-memberships`;
  - the identity's universal auth: `GET /api/v1/auth/universal-auth/identities/{id}`;
  - its client secrets: `GET` and `POST …/client-secrets`, and `POST …/client-secrets/{id}/revoke`.

**Rationale**: FR-001 to FR-004. With every value saved as it arrives, and every step able to find what it would create, any failure point resumes cleanly.

## R4a. sesh's own admin login for the secret store

**Decision**:
- **The problem:** the bootstrap's admin token is signed with `INFISICAL_AUTH_SECRET`, so a new auth secret makes it unusable, and Infisical won't issue another.
- **What sesh does:** while that token still works, `sesh up` gives the bootstrap's admin identity a universal-auth login and saves it (`INFISICAL_ADMIN_IDENTITY_ID`, `INFISICAL_ADMIN_CLIENT_ID`, `INFISICAL_ADMIN_CLIENT_SECRET`). Infisical keeps the client secret hashed in its database, so a new auth secret leaves it valid.
- **Every admin call** fetches a fresh token with that login, and falls back to the bootstrap token only on an install that doesn't have the login yet.
- **Existing installs** get the login on their next `sesh up`, finding the admin identity among the organisation's identities. No data changes, and nothing is migrated.
- **If the login can't be made,** `sesh up` warns, and rotating `INFISICAL_AUTH_SECRET` refuses until it has been made.

**Rationale**: it makes the auth secret rotatable. Only the encryption key, which encrypts stored data, stays keep.

## R5. Admin passwords of adopted services go through their one module

**Decision**:
- **Paperless and Miniflux:** the gateway gains two admin routes on its loopback admin listener, behind the admin token:
  - `POST /admin/paperless/admin-password`;
  - `POST /admin/feeds/admin-password`.

  Each takes the new value in the request body, sets it through the service's API (`connectors/docs.rs` and `connectors/feeds.rs`, the only modules that reach them), and answers ok or the service's refusal. The CLI then saves the value and recreates the gateway, so it signs in with the new one.
- **Open WebUI:** the CLI has had no call to Open WebUI's API until now. Its admin-password change goes through a new module, `crates/sesh-cli/src/webui.rs`, over Open WebUI's loopback port. That module is the CLI's only route to it, and it handles only sign-in and the password change.

**Rationale**: "Each adopted component is reached through exactly one module" (AGENTS.md). The CLI has no route to Paperless or Miniflux of its own.

## R6. Rotation steps, failure and undo

**Decision**:
- **A rotation refuses when the stack is down:** any reader that isn't running is named, with `sesh up`, and nothing changes (FR-019).
- **A rotation runs these steps:**
  1. Take the lock (`.rotate.lock`, created exclusively).
  2. Back up `secrets.env` to `backups/secrets/secrets.env.<UTC stamp>`: 0600 files in a 0700 directory, keeping the newest ten.
  3. Remember the file's hash.
  4. Apply the new value where it lives (R1).
  5. Check the file's hash is unchanged, then save the new value atomically, as today.
  6. Recreate the readers.
  7. Check each reader:
     - **every reader:** Compose health;
     - **where it applies:** a sign-in with the new value, and a refusal of the old one.
  8. Record the time in `secrets-meta.toml`, which holds names and times, never values.
- **Undo:**
  - **If step 4 fails,** nothing is saved. The old value still works everywhere.
  - **If step 6 or 7 fails,** the command reports each reader's state, and the two ways out:
    - `sesh secret rotate <NAME> --resume`, which repeats steps 6 and 7;
    - restoring the backup.
- **Without the old value** (R2's missing key):
  - **database, Redis, ntfy and token secrets** need no old value;
  - **admin passwords** go through a service-side reset where one exists. Paperless and Miniflux go through the gateway's admin routes, which sign in with the admin token, not the old password, since the gateway's own running login still works.

**Rationale**: FR-009 to FR-011 and FR-015. The value is saved only after it's applied, so a failure before that point changes nothing.

## R7. The doctor's secret-store check

**Decision**:
- **The gateway gains `GET /admin/secret-store`,** behind the admin token. It forces a fresh universal-auth login and answers `{"ok": true}` or `{"ok": false, "reason": …}`, with the reason cut short and never a value.
- **`sesh doctor` gets a check, `secret-store`,** that fails with the reason.

**Rationale**: FR-005 and SC-006. Only the gateway holds its login.

## R8. Where the facts live

**Decision**:
- **One table, `SECRETS` in `crates/sesh-cli/src/secrets.rs`,** gives each name its class, its readers (Compose services), how it is applied (R1) and a one-line purpose.
  - Per-agent and per-user names are matched by pattern.
  - `GENERATED` is derived from it.
- **Tests check it from three directions:**
  - every `${VAR}` in `deploy/compose.yaml` is in `SECRETS`;
  - every service the table names exists in the Compose file;
  - every key `sesh init` or `up` can write is in `SECRETS` (FR-017).

**Rationale**: One source for rotation, the listing and the up guard, so they can't drift.

## R9. Testing

**Decision**:
- **Unit tests,** with `FakeHttp` and `FakeCompose`:
  - each setup step's failure, then a rerun;
  - each class of rotation;
  - failure at each rotation step;
  - the up guard;
  - the table's completeness tests.
- **Rotation in each feature's own stack test,** not a stack of its own (changed after 014 first merged: one central test took 22 minutes, rotating 27 secrets in a row):
  - `stack.rotate_each(env, &[…], check)` rotates each secret, checks the value changed and only its readers were recreated, in under 2 minutes, and runs the test's own check of its service;
  - each feature's stack test rotates its own secrets: foundation (chat, router, Postgres), gateway, secrets (the store, the approval channel, the up guard and `reset-store`), google_docs (Paperless, a user's ntfy password), feeds (Miniflux), agent (the runtime's keys, the chat's header secret) and eval (its router key). They run in parallel across the CI matrix;
  - a guard test, `every_rotatable_secret_is_rotated_by_a_stack_test`, runs `sesh secret list` on a fresh install and fails if any rotatable secret is in no `rotate_each` call;
  - `secrets_stack` also deletes `INFISICAL_ENCRYPTION_KEY` and checks that `sesh up` stops with nothing changed, and that the stored credential reads back after the key is restored.

**Rationale**: SC-001 to SC-006.
