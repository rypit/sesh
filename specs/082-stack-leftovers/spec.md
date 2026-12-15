# Spec: The threat model's leftovers in mail, the doctor and the stack tests

- **Feature**: 082-stack-leftovers
- **Date**: 2026-12-15
- **Threat model**: Part of #162
  ([rypit/sesh#162](https://github.com/rypit/sesh/issues/162)): what
  was still open of findings F14, F16, F25 and F26
- **Decision**: none. No principle, component boundary, approval rule
  or scope changes: a plain draft still asks nobody; the doctor only
  reads; a stack test only probes.
- **Builds on**: specs/041, specs/054, specs/071, specs/072, specs/073

## Why

- **F16 (plain drafts).** `google_mail.draft` asks only when a draft
  carries a file or answers a message (specs/071 FR-008). A plain draft
  stays in the person's account and asks nobody, and nothing bounded
  how many an agent could leave: an agent turned by what it read could
  fill the person's drafts folder, and every draft is a message one
  press from being sent.
- **F14 (the data folder).** Backups are encrypted (specs/073), but the
  data folder itself is not: `secrets.env` holds every secret. Only
  `sesh backup` says to leave the folder out of Time Machine, and only
  when it runs.
- **F25 (the router's address).** `[gateway] own_addresses` keeps the
  browser and the outside handle off the router's public face
  (specs/072 FR-006), but only when the operator names it by hand.
  Nothing said when it was empty.
- **F26 (names).** The strict stack proves a container with no way out
  reaches no address, by IP only. Engine 26 stopped such a container
  resolving outside names (CVE-2024-29018), and nothing checked it.

## What the person sees

1. An agent's plain drafts stop at 20 an hour (the operator may set
   it). The next one is refused with a plain sentence; the agent is told
   to wait or to ask the person. A draft that asks is the person's yes
   and is never refused by the bound.
2. `sesh doctor` warns when Time Machine backs up the data folder, and
   when `own_addresses` is empty while an agent has the browser, news or
   schedule.

## Requirements

- FR-001 `google_mail` counts each plain draft (no file, answering no
  message) it leaves for an owner, in a table of its own under the
  owner's row-level security, and keeps a row only for the last hour.
- FR-002 A plain draft past the bound in the last hour is refused
  (409) before anything is sent to Gmail, with a fixed sentence that
  names the bound's period and says what to do. The check refuses it
  before the gate; the handler checks again.
- FR-003 The bound is the setting `[gateway.features.google_mail]
  drafts_per_hour`: 20 by default, from 1 to 500.
- FR-004 A draft that asked (with a file or in a thread) is neither
  counted nor refused by the bound: the person said yes to it.
- FR-005 `sesh doctor`'s `time-machine` runs `tmutil isexcluded` on the
  data folder, on macOS only. It passes when the folder is excluded,
  warns with the command that excludes it when it is not, and passes as
  skipped off macOS, without `tmutil`, or when its answer can't be read.
  It changes nothing.
- FR-006 `sesh doctor`'s `own-addresses` warns when `[gateway]
  own_addresses` is empty and any agent has the `browser`, `news` or
  `schedule` feature, naming the setting; it passes otherwise. These
  are the features that refuse the home's own addresses where an agent
  names a public one (the egress port, a feed, a watched page). `web`
  reaches only SearXNG, so it doesn't count.
- FR-007 The strict stack's reachability step also looks up an outside
  name (`example.com`) from every container with no edge network, and
  fails if one resolves. The lookup first proves it can resolve
  something (`localhost`), so a missing tool can't pass it.

## Out of scope

- An exact bound under concurrent drafts: the count is read before
  Gmail is called and the row written after (a handler holds no changed
  rows across an outside call, contract §4), so calls made at the same
  moment may pass the bound by as many as run at once.
- Bounding other unasked changes in the kernel: the gate counts asks,
  not what runs unasked, and a general bound is a core change of its
  own.
- Excluding the folder from Time Machine: the doctor only reads; the
  operator runs the command it names.
- Finding the router's public address: the operator still names it.
- Running the strict stack on Docker Desktop on a Mac (F11, F26): the
  stack tests run in CI, on Linux.
