# Contract: `sesh secret` and the up guard

None of these print a value: not on success, not on error, and not with `--json`.

## `sesh secret list [--json]`

Prints one line per secret, sorted by name:

```
NAME                         CLASS            READERS                LAST ROTATED
GATEWAY_DB_PASSWORD          rotate           gateway                never
INFISICAL_ENCRYPTION_KEY     keep             infisical              —
WEBUI_SECRET_KEY             rotate, signs out open-webui            2026-11-29 14:02 UTC
INFISICAL_ADMIN_PASSWORD     setup only       (change in Infisical's settings, as admin@sesh.local)
```

- **Per-agent and per-user secrets** are listed by their real names.
- **`--json`** gives `[{name, class, readers, purpose, last_rotated}]`.
- **Exit code:** 0.

## `sesh secret rotate <NAME> [--yes] [--resume]`

The steps are those of research R6. Lines printed, in order:

```
backed up secrets.env to backups/secrets/secrets.env.20261129T140200Z
applied the new GATEWAY_DB_PASSWORD (Postgres role sesh_gateway)
restarted gateway
checked gateway: healthy; signs in with the new value; the old value is refused
rotated GATEWAY_DB_PASSWORD
```

**Refusals,** each exit 2 with nothing changed:
- **the stack is down:** `NAME is read by gateway, postgres, which aren't running; run sesh up first`;
- **an unknown name:** `unknown secret NAME; known: …`;
- **keep:** `NAME can't be rotated: it encrypts <what>. A new value would make that unreadable. Keep it, and keep a backup of secrets.env.`;
- **setup only:** `NAME isn't rotated by sesh; change it in <where>.`;
- **signs out, without `--yes`:** `rotating NAME signs out <who>; run again with --yes.`;
- **another rotation running:** `another rotation is running (pid N)`;
- **the file changed:** `secrets.env changed during the rotation; nothing was saved. Run it again.`

**Failure after the apply step,** exit 1:

```
NAME has the new value in: postgres
not yet in: gateway (didn't become healthy in 60 s)
finish with: sesh secret rotate NAME --resume
or undo with: cp backups/secrets/secrets.env.<stamp> secrets.env && sesh up
```

**`--resume`** repeats only the restart and check steps for the value already saved.

**A signs-out rotation** prints who has to act, for example `ana must re-enter the new ntfy password: see secrets.env NTFY_PASSWORD_ANA`.

## `sesh secret reset-store --yes`

- **Without `--yes`:** it refuses, saying `this deletes every credential stored in sesh's secret store (mail, calendar, site logins, connector keys); they must be connected again. Run with --yes.`
- **With `--yes`:**
  1. backs up `secrets.env`;
  2. stops Infisical;
  3. removes its database and Redis data;
  4. removes the Infisical setup values from `secrets.env`;
  5. runs the setup again;
  6. prints what must be connected again (`sesh google connect …`, `sesh browser login …`, `sesh credential request …`).

## The up guard (`sesh up`)

On a stack that has data (data-model.md), with keys missing from `secrets.env`, `sesh up` exits 2 before changing anything and prints:

```
secrets.env is missing keys this stack already uses:
  INFISICAL_ENCRYPTION_KEY (keep): it encrypts every stored credential.
    Restore it from backups/secrets/secrets.env.20261129T140200Z.
  MINIFLUX_ADMIN_PASSWORD (rotate): restore it from the same backup,
    or set a new one with: sesh secret rotate MINIFLUX_ADMIN_PASSWORD
nothing was started or changed.
```

If there is no backup, the line says `no backup holds it`.

**Setup's own refusals** also exit 2:
- **a missing admin token after setup:** `the secret store was set up, but INFISICAL_ADMIN_TOKEN is missing from secrets.env. Restore it from <backup>, or start the store again with: sesh secret reset-store --yes (deletes every stored credential).`;
- **a bootstrap Infisical says is already done:** the same message, which says the store was bootstrapped earlier.
