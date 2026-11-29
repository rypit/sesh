# Feature Specification: Durable secret-store setup and secret rotation

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-29

**Status**: Draft

**Input**: User description: "Durable secret-store setup and secret rotation (issue #17, Operations; keep Infisical, constitution III, ADR 0007). Setup: `sesh up`'s Infisical bootstrap must survive a failure at any step — every value Infisical returns is saved the moment it is received, so a rerun resumes where it stopped instead of losing the one-time admin token; each step is idempotent; if the admin token is lost after bootstrap, `sesh up` says so plainly with the recovery path; `sesh doctor` checks the gateway can authenticate to the secret store. Rotation: `sesh secret rotate <NAME>` and `sesh secret list` (names, what uses each, when last rotated, never values) that rotate one secret end to end, apply it where it lives, restart only the services that read it and verify they come back; values that encrypt stored data are refused with an explanation, and `sesh up` never regenerates a missing one once data exists. A rotation that fails partway leaves the old value working or reports exactly which service needs attention; secrets.env is backed up before each change. No value is ever printed or logged. Operator works from mobile: sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **The operator** runs `sesh` on the home server. They set the stack up once, and later rotate a password when they suspect it leaked, when someone leaves the household, or on a schedule.
- **The household** relies on stored credentials (mail, site logins, API keys) surviving every operation the operator performs.

Today two things go wrong:
- **Setup can strand itself.** The secret store's first-time setup issues a one-time admin token. If a later setup step fails, the token was never saved, so the store can't be set up again.
- **The only way to change a secret is to delete it and run `sesh up`.** That makes a new value for anything missing, including the key that encrypts every stored credential. Doing it to that key makes every credential unreadable, with no warning.

### User Story 1 - Setup survives a failure at any step (Priority: P1) 🎯 MVP

The operator runs `sesh up` on a new install. If setting up the secret store fails partway (a network blip, the store restarting, a full disk), the next `sesh up` picks up where it stopped. It never creates a second project or gateway identity, and never loses what the store issued once.

If the setup can't continue because something it needs is gone (for example, the one-time admin token was deleted from the secrets file), `sesh up` stops and says exactly what is missing and how to recover. It doesn't fail later with an unrelated error.

**Why this priority**: A stranded secret store blocks every credential sesh holds: mail, calendar, site logins, connector keys. Today the only recovery is to wipe the store's data and start again.

**Independent Test**: Make each setup step fail in turn, then run setup again. Each run finishes with one project, one gateway identity and a working gateway login, and nothing created twice.

**Acceptance Scenarios**:

1. **Given** a new install, **When** setup fails after the store issued its admin token, **Then** the token is already saved, and the next `sesh up` finishes setup with it.
2. **Given** setup failed after creating the project or the gateway identity, **When** `sesh up` runs again, **Then** it uses the existing project or identity and creates no duplicate.
3. **Given** setup is complete, **When** `sesh up` runs again, **Then** it makes no setup calls and changes nothing.
4. **Given** the store was set up but the admin token is missing from the secrets file, **When** `sesh up` needs it, **Then** it stops, says the token is missing, and gives the recovery path: restore the file from its backup, or reset the store, which deletes its stored credentials.
5. **Given** a running stack, **When** the operator runs `sesh doctor`, **Then** a check reports whether the gateway can sign in to the secret store, and fails, naming the cause, if it can't.

---

### User Story 2 - Data-encrypting keys are never silently replaced (Priority: P1)

Some secrets encrypt data that is already stored, so a new value makes that data unreadable. These keys are protected:

- **`sesh up` never makes a new value for one once its data exists.** If such a key is missing from the secrets file, it stops, names the key and the data it protects, and points to the newest backup of the secrets file.
- **`sesh secret rotate` refuses these keys.** It explains why, and what the operator can do instead.

**Why this priority**: This is the one mistake that destroys household data with no warning, and today's advice ("delete the line and run `sesh up`") leads straight to it.

**Independent Test**: On a stack with a stored credential, delete the store's encryption key from the secrets file and run `sesh up`. It stops before starting anything, and the stored credential is still readable once the key is put back.

**Acceptance Scenarios**:

1. **Given** a stack whose secret store holds data, **When** its encryption key is missing from the secrets file, **Then** `sesh up` stops before starting or changing any service, names the key, and says where the newest backup is.
2. **Given** a new install with no data yet, **When** `sesh up` runs, **Then** it generates every key as today.
3. **Given** any data-encrypting key, **When** the operator asks to rotate it, **Then** the command refuses, explains what the key protects, and changes nothing.

---

### User Story 3 - Rotate one secret end to end (Priority: P2)

The operator runs `sesh secret rotate <NAME>`. sesh:
- makes a new value;
- sets it everywhere it is used (a database login, a cache password, a notification account, an admin login, an API key, the gateway's own login to the secret store);
- restarts only the services that read it;
- checks each of them works with the new value.

The operator never sees the value. When it finishes, the command says which services were restarted and that each answered. `sesh secret list` shows every secret by name: what uses it, whether it can be rotated, and when it was last rotated.

**Why this priority**: Without rotation, a leaked or shared password can only be changed by hand, service by service, or by the destructive delete-and-regenerate path.

**Independent Test**: On a running stack, rotate each rotatable secret in turn. After each one, every service that uses it still works, the old value no longer does, and no value appears in any output or log.

**Acceptance Scenarios**:

1. **Given** a rotatable secret, **When** the operator rotates it, **Then** its services use the new value, the old value is refused where that can be checked, and the command reports success naming each service it restarted.
2. **Given** the gateway's login to the secret store, **When** it is rotated, **Then** a new login is issued and the gateway switches to it before the old login is revoked, so stored credentials stay reachable throughout.
3. **Given** any rotation, **When** it starts, **Then** a timestamped backup of the secrets file is written first, readable only by the operator.
4. **Given** a rotation that fails partway, **When** the command stops, **Then** either the old value still works everywhere, or the command names each service that has the new value, each that doesn't, and the one command to finish or undo the rotation.
5. **Given** `sesh secret list`, **When** it runs, **Then** it shows each secret's name, what uses it, whether it can be rotated, and when it was last rotated (or "never"). It shows no value.
6. **Given** a secret whose rotation signs people out (for example the chat's session key), **When** it is rotated, **Then** the command says so before it starts. The operator confirms with a flag, so a script can run it without a prompt.
7. **Given** an unknown name, **When** it is asked to rotate, **Then** the command refuses, lists the known names, and changes nothing.

---

### Edge Cases

- **The stack is down:** rotation refuses, naming the services that aren't running and saying to run `sesh up` first. A rotation doesn't start the stack itself, so it never runs against a half-started stack.
- **Two rotations at once:** the second is refused while the first runs.
- **The secrets file was edited by hand mid-rotation:** the rotation detects that it changed since the backup, and stops without overwriting it.
- **A disk full while writing the secrets file:** the old file stays whole (writes are atomic, as today), and the rotation stops before changing any service.
- **A rotated value is in an agent runtime's files** (for example a router key): those files are rewritten and the runtime restarted, like any other consumer.
- **Router keys made for agents and the eval:** rotating the router's master key keeps the existing client keys working, or replaces them and updates every place that holds them.
- **Backups pile up:** keep the newest ten backups of the secrets file, readable only by the operator.
- **The secret store is unreachable during a rotation of the gateway's login:** the old login stays valid, and the command says so.

## Requirements *(mandatory)*

### Functional Requirements

**Setup**

- **FR-001**: Each value the secret store returns during setup MUST be saved to the secrets file before the next setup step starts.
- **FR-002**: Each setup step MUST first look for what it would create (the project, the gateway identity, its login) and reuse it, so a rerun creates no duplicate.
- **FR-003**: When setup is already complete, `sesh up` MUST make no setup calls.
- **FR-004**: When setup needs a value that is gone and can't be issued again (the admin token), `sesh up` MUST stop and name the value and the recovery paths. It must not fail with an unrelated error later.
- **FR-005**: `sesh doctor` MUST report whether the gateway can sign in to the secret store, naming the cause when it can't.

**Data-encrypting keys**

- **FR-006**: Every generated secret MUST be classified as one of:
  - rotatable;
  - rotatable, but signs people out;
  - never rotatable, because it encrypts stored data;
  - setup only: used once at setup, or changed only inside the service itself, so `sesh secret list` says where to change it.

  A test MUST fail when a generated secret has no class.
- **FR-007**: On a stack that already has data, `sesh up` MUST NOT generate a value for a key the install already had and has lost. A key a newer sesh adds is still generated, so upgrading stays `sesh up` alone; sesh tells the two apart from its record of the install's keys (names and times only). A never-rotatable key is guarded whenever the stack has data, record or not. For a lost key, `sesh up` MUST stop before changing any service, name each missing key, point to the newest backup that holds it, and, for a rotatable key, name `sesh secret rotate`. The one exception is a derived key, one that `sesh up` fills from a value already in the file (such as a new salt key taken from the key that encrypted until now). That is filled, not refused.
- **FR-008**: `sesh secret rotate` MUST refuse a never-rotatable key, explaining what it protects, and change nothing.

**Rotation**

- **FR-009**: `sesh secret rotate <NAME>` MUST:
  - generate a new value;
  - apply it in every place that holds or checks it;
  - restart only the services that read it;
  - check each of them works with the new value.
- **FR-010**: Before changing anything, a rotation MUST write a timestamped backup of the secrets file, private to the operator. The newest ten are kept.
- **FR-011**: A rotation that fails partway MUST either leave the old value working everywhere, or report which services have the new value and which don't, and how to finish or undo it.
- **FR-012**: Rotating the gateway's login to the secret store MUST issue the new login, switch the gateway to it and check it signs in, and only then revoke the old one.
- **FR-013**: A rotation that signs people out MUST say so and need a confirming flag.
- **FR-014**: `sesh secret list` MUST show, for every secret:
  - its name;
  - what uses it;
  - its class;
  - when it was last rotated.

  It MUST show no value.
- **FR-015**: Only one rotation MUST run at a time. A rotation MUST stop, rather than overwrite, if the secrets file changed since its backup.
- **FR-018**: `sesh secret reset-store --yes` MUST rebuild a secret store that can't be recovered. It MUST say plainly that every stored credential is deleted, back up the secrets file first, set the store up again, and list what has to be connected again. Without `--yes` it MUST refuse and change nothing.
- **FR-019**: A rotation MUST refuse when any service that reads the secret isn't running, naming those services and `sesh up`, and change nothing.
- **FR-016**: No value MUST be printed, logged, written to the audit log, or put in a test fixture by setup, rotation, listing or the doctor (constitution III).
- **FR-017**: Every place a rotatable secret is used MUST be recorded once, in one table that rotation, the listing and the tests all read. A test MUST fail when a secret is used somewhere the table doesn't list.

### Key Entities

- **Secret**: a named value in the secrets file. It has one of four classes (FR-006), the services that read it, where it is applied (a service's settings, a database login, a cache, a notification account, an admin account, or the secret store's identity), and when it was last rotated.
- **Secrets backup**: a timestamped, private copy of the secrets file, written before each rotation. The newest ten are kept.
- **Setup progress**: the setup values saved so far (admin token, organisation, project, gateway identity, its login). Together they show which setup step comes next.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each setup step, a run that fails at that step followed by a rerun leaves exactly one project and one gateway identity, and a gateway that signs in.
- **SC-002**: With the secret store's encryption key removed on a stack holding a credential, `sesh up` stops with no service changed. With the key restored, the credential reads back unchanged.
- **SC-003**: Every rotatable secret can be rotated on a running stack. Afterwards every service that uses it passes its health check, and the old value is refused wherever a refusal can be checked.
- **SC-004**: A rotation of one secret takes under two minutes on the household server, and restarts only the services that read it: every other container keeps its start time.
- **SC-005**: No secret value appears in any command's output, any service log sesh writes, the audit log, or any saved backup's name, in any test.
- **SC-006**: The doctor's secret-store check fails within one run when the gateway's login is revoked, and passes again after a rotation.

## Assumptions

- **Infisical stays the secret store** (ADR 0007). This feature makes its setup durable and adds rotation; it doesn't change what the store holds or who reads it.
- **Classes, to confirm while planning:**
  - The secret store's encryption key is never rotatable.
  - Session-signing keys (the chat's, Infisical's auth secret, Paperless's, Open WebUI's header-signing secret) are rotatable but sign people out. Infisical's auth secret also signs the setup's admin token, so sesh keeps its own admin login for the store, which a new auth secret leaves working (research R4a).
  - Database, cache, notification and admin passwords, the gateway's admin token, and router keys are rotatable.
  - If the router's master key also encrypts stored data, it gets a separate encryption key first, so the master key can be rotated.
- **The admin token can't be reissued** by the secret store without its other recovery mechanisms, so losing it after setup is reported, not repaired. The recovery paths are restoring the secrets-file backup, or resetting the store (which deletes stored credentials, and says so).
- **Rotation restarts services** and briefly interrupts the chat and agents. That is acceptable on a household server; no zero-downtime rotation is attempted except for the gateway's secret-store login.
- **Backups of the secrets file stay on the same machine.** Off-machine backup of the whole stack is a separate operations item.
- **Out of scope:**
  - scheduled or automatic rotation;
  - rotating credentials the household stored (mail tokens, site logins), which are replaced by connecting again;
  - the other operations items in #17 (stack backups, schema versions, `/admin` port).
- **The operator works from mobile:** each command is one line, and its output says what happened and what to do next.
