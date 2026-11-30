# Feature Specification: Operations: backup, restore, upgrades, the admin port and the phone check

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Feature 017, operations (from issue #17's open Operations items). Backup and restore: `sesh backup` writes one archive of everything a household's sesh holds (each service's Postgres database, the secrets and key record, sesh.toml and the gateway's config files, and the volumes that hold data: Paperless documents, Open WebUI uploads, agent runtimes' data, browser profiles), and `sesh restore <archive>` rebuilds a working stack from it on a clean machine; no secret value is printed. Upgrades: sesh's own Postgres schema gets a version, `sesh up` migrates forward and refuses to run a gateway image older than the schema; `sesh doctor` checks the CLI and the gateway image versions match. The admin API moves off the approvals listener (the phone's port, :7002) to its own listener reachable only from the host's loopback, so the phone's port serves only approval pages, cards, forms and the live view. `sesh doctor` checks the phone path: the approval link base isn't loopback, Tailscale serves the approvals and ntfy ports, and ntfy has an upstream base URL for iOS push. Out of scope: the hardening items of #17 (reply size limits, feeds private ranges, audit reader and retention, login flood, principle checks), which become a later feature; replacing Infisical (decided in 014). Operator works from mobile: sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **The operator:** runs `sesh` on the home server.
- **A person:** approves their agents' actions from their phone.

Today:
- Nothing backs up the household's data. A dead disk loses every person's documents, memories, rules, chats and connected accounts.
- Upgrading is `git pull` and `sesh up`, with nothing to say whether the new gateway matches the stored data.
- The operator's admin API answers on the same port the phone uses for approvals, so anyone who can reach the approval links can reach the admin API. Only a static token stands in the way.
- And approvals that never reach the phone go unnoticed: the default link points at the server's own loopback, which a phone can't open, and `sesh doctor` doesn't look.

### User Story 1 - Back up everything, restore it on a clean machine (Priority: P1) 🎯 MVP

The operator runs `sesh backup`. It writes one archive, in a backups folder, holding everything the household's sesh holds:
- every service's database;
- the secrets and their key record;
- sesh's configuration;
- each user's and agent's files;
- the services' stored files: documents, chat uploads, agent runtimes' data and browser profiles.

On a new machine, with sesh installed and nothing else, the operator runs `sesh restore <archive>`, then `sesh up`. Everyone's agents, documents, memories, rules, feeds, chats and connected accounts are back, and the stored credentials still decrypt.

**Why this priority**: Every other protection in sesh is worthless if a disk failure loses the household's data. It's the first thing #17 lists as missing for running sesh for real.

**Independent Test**:
1. On a stack with a user, an agent, a document, a memory, a rule, a feed, a stored credential and a chat, run `sesh backup`.
2. Remove the whole stack and its data.
3. Run `sesh restore` with the archive, then `sesh up`.

Each of those items is back, and the agent can use the credential.

**Acceptance Scenarios**:

1. **Given** a running stack, **When** the operator runs `sesh backup`, **Then** one archive is written, readable by the operator only, and the report names it and its size. No secret value is printed.
2. **Given** an archive and a machine with no sesh data, **When** the operator runs `sesh restore <archive>` and then `sesh up`, **Then**:
   - every service starts with its data;
   - the users, agents, links, rules, memories, documents, feeds and chats are as they were;
   - a stored credential still works.
3. **Given** a machine that already has sesh data, **When** the operator runs `sesh restore`, **Then** it stops before changing anything, and names how to restore over it on purpose (`--replace`). With `--replace`, it first backs up what is there.
4. **Given** an archive from a newer sesh than the one installed, **When** the operator restores it, **Then** it stops, naming both versions.
5. **Given** a stack that is down, **When** the operator runs `sesh backup`, **Then** it starts only what it needs to read the data, writes the archive, and leaves the stack as it found it.
6. **Given** a damaged or truncated archive, **When** the operator restores it, **Then** it stops before changing anything, saying it is damaged.

---

### User Story 2 - Upgrades that check themselves (Priority: P1)

sesh's own stored data carries a schema version.
- `sesh up` brings an older schema forward, and records each step.
- A gateway older than the stored schema doesn't start against it: `sesh up` stops and names the versions.
- `sesh doctor` reports when the CLI and the running gateway are different versions.
- `sesh backup` runs before any schema step, so an upgrade that goes wrong can be undone with `sesh restore`.

**Why this priority**: Today nothing stops an old gateway from writing to a newer schema, or a new CLI from driving an old gateway. Upgrades are where data gets lost.

**Independent Test**:
- On a stack from before this feature, `sesh up` records the current schema version and keeps every row.
- A gateway image older than the recorded version is refused, naming both.
- A CLI and gateway of different versions make `sesh doctor` warn.

**Acceptance Scenarios**:

1. **Given** a stack from before this feature, **When** the operator runs `sesh up`, **Then** the schema is recorded at its current version, a backup is written first, and no data changes.
2. **Given** a schema at version N and a newer sesh with version N+1, **When** `sesh up` runs, **Then** it backs up, applies the step, records N+1, and the report says so.
3. **Given** a schema at N+1 and a gateway image built for N, **When** `sesh up` runs, **Then** it stops before starting the gateway, naming both versions and the fix (use the matching image, or restore the backup).
4. **Given** a CLI and a running gateway of different versions, **When** `sesh doctor` runs, **Then** it warns, naming both.

---

### User Story 3 - The admin API isn't on the phone's port (Priority: P1)

The operator's admin API answers only on the server itself. The port the phone reaches, and that Tailscale serves, carries only:
- approval pages and cards;
- credential and site-login forms;
- the Google consent pages;
- the live browser view.

**Why this priority**: The admin API can make standing rules, issue credential forms and remove memories. It shouldn't be reachable from the tailnet at all, whatever the token.

**Independent Test**:
- From another container, or through the approvals port, every `/admin` path answers "not found".
- From the server's own loopback, `sesh` commands work as before.

**Acceptance Scenarios**:

1. **Given** the upgraded stack, **When** anything requests an `/admin` path on the approvals port, **Then** it gets "not found", with or without the admin token.
2. **Given** the upgraded stack, **When** the operator runs any `sesh` command that uses the admin API, **Then** it works as before.
3. **Given** the admin listener, **When** anything but the server's loopback tries to reach it, **Then** it can't connect.

---

### User Story 4 - The doctor checks the phone path (Priority: P2)

`sesh doctor` tells the operator when approvals can't reach a phone:
- the approval link base points at loopback, so a phone can't open it;
- Tailscale doesn't serve the approvals or ntfy ports;
- ntfy has no upstream base URL, so iOS push is late or missing.

Each warning names the fix.

**Why this priority**: An approval nobody sees looks exactly like an agent that's stuck. The default install fails silently today.

**Independent Test**: On a default stub install, the doctor warns about the loopback link base and the missing upstream base URL, with fixes. Once they're fixed, those checks pass.

**Acceptance Scenarios**:

1. **Given** the default approval link base (`127.0.0.1`), **When** the doctor runs, **Then** it warns that phones can't open approval links, and names the setting and the Tailscale command.
2. **Given** Tailscale that doesn't serve the approvals or ntfy port, **When** the doctor runs, **Then** it warns for each, with the command.
3. **Given** no ntfy upstream base URL, **When** the doctor runs, **Then** it warns that iOS push needs one, with the setting.
4. **Given** all of these set, **When** the doctor runs, **Then** the phone checks pass.

---

### Edge Cases

- **A backup while agents are working:** the databases are read consistently. A file being written as it's copied may be the version just before or after the copy, never a torn one.
- **Not enough disk for the archive:** stop before writing a partial archive, saying how much is needed.
- **Many backups:** sesh keeps the newest few automatically made before upgrades, and never deletes one the operator made.
- **An archive copied to another machine:** it holds every secret. It's written for the operator only, and the report says to keep it as safe as the server.
- **A restore on a machine whose Docker already has sesh volumes but no sesh data folder:** that counts as existing data, so restore stops.
- **A schema step that fails halfway:** the step runs as one transaction where it can. Where it can't, the version isn't recorded, and the report names the backup to restore.
- **A gateway built before schema versions existed:** treated as the oldest version.

## Requirements *(mandatory)*

### Functional Requirements

**Backup and restore**

- **FR-001**: `sesh backup` MUST write one archive holding every service's database, the secrets file and key record, sesh's configuration files, users' and agents' files, and every volume that holds data. Caches and queues that rebuild themselves are left out.
- **FR-002**: The archive MUST be readable by the operator only, MUST record the sesh version and schema version, and MUST carry a checksum of its contents.
- **FR-003**: No command in this feature may print or log a secret value.
- **FR-004**: `sesh restore <archive>` MUST:
  - refuse when sesh data already exists, unless `--replace` is given, in which case it backs up the existing data first;
  - refuse an archive from a newer sesh, or a damaged one;
  - in either case, stop before changing anything.
- **FR-005**: After `sesh restore` and `sesh up` on a clean machine, the stack MUST hold the same users, agents, links, rules, memories, documents, feeds, chats and credentials. Every stored credential MUST still decrypt.
- **FR-006**: A backup MUST read each database consistently while the stack runs.

**Upgrades**

- **FR-007**: sesh's own schema MUST carry a version, recorded with the time of each step. A stack from before this feature is recorded at the current version without changing data.
- **FR-008**: `sesh up` MUST back up before any schema step, apply steps in order, and record each.
- **FR-009**: The gateway MUST refuse to start against a schema newer than it supports, and `sesh up` MUST report it, naming both versions and the fix.
- **FR-010**: `sesh doctor` MUST warn when the CLI and the running gateway are different versions.

**The admin port**

- **FR-011**: The admin API MUST answer only on its own listener, reachable only from the server's loopback. The approvals port MUST answer "not found" for every `/admin` path.
- **FR-012**: Every `sesh` command that uses the admin API MUST work unchanged for the operator.

**The phone check**

- **FR-013**: `sesh doctor` MUST warn when:
  - the approval link base is a loopback address;
  - Tailscale doesn't serve the approvals port or the ntfy port;
  - ntfy has no upstream base URL.

  Each warning names the fix.
- **FR-014**: The ntfy upstream base URL MUST be configurable in `sesh.toml`, and default to the public ntfy server that iOS push needs.

### Key Entities

- **Archive:** one file. It holds the databases, the secrets and key record, the configuration, users' and agents' files, and the data volumes. It records the sesh version, the schema version, when it was made, and a checksum.
- **Schema version:** the version of sesh's own stored data, with the time of each step.
- **Admin listener:** the operator's API, on the server's loopback only.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a full backup and a restore on a clean machine, every user, agent, rule, memory, document, feed, chat and credential is back, checked by one end-to-end test.
- **SC-002**: A backup of a small household (a few users, hundreds of documents) completes in under 5 minutes, with the stack still serving.
- **SC-003**: No secret value appears in any command's output, log or report in this feature, checked by the tests' secret scan.
- **SC-004**: Every `/admin` path on the approvals port answers "not found", checked from inside the stack.
- **SC-005**: An upgrade with a schema step backs up first, every time, and a gateway older than the schema never starts against it.
- **SC-006**: On a default install, the doctor names every reason a phone wouldn't get approvals, each with its fix, in one run.

## Assumptions

- **The archive is a single compressed file** in a `backups` folder under sesh's data directory. Copying it off the server (to a NAS, a USB disk, cloud storage) is the operator's choice, and is out of scope. Encrypting the archive with a passphrase is a later option. Today it is protected like the secrets file: operator-only permissions.
- **Restoring needs sesh installed** at the same or a newer version, with Docker and the images available. Restore doesn't fetch images.
- **The archive leaves out:**
  - Redis contents (caches and queues that rebuild);
  - the model server and its models (outside sesh);
  - the embedding service (it holds no data);
  - Docker images.
- **What counts as sesh's own schema:** the gateway's database (audit, approvals, forms, memories, rules). The adopted services manage their own schemas on start, as today. Their databases are still in the backup.
- **Automatic backups before upgrades** are kept to the newest 5. Backups the operator makes are never deleted by sesh.
- **The admin listener** is published on the server's loopback only. The CLI already runs on the server.
- **Phone path defaults:** the doctor warns, never fails, on these checks, since a server without phones is valid (tests, evals).
- **Out of scope** (a later hardening feature, from #17):
  - reply size limits;
  - feeds' private-address check in the gateway;
  - the audit reader and retention;
  - the failed-login flood;
  - executable checks for constitution VI and the one-module rule;
  - replacing Infisical (decided in 014);
  - scheduled backups (the operator can use cron);
  - off-site copies.
