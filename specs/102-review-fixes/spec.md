# Spec 102: Fixes from the architectural reviews

- **Status**: Draft
- **Date**: 2026-12-21
- **ADR**: 0099
- **Input**: two architectural reviews of main at b382f46 (2026-12-19),
  one by Claude in the owner's channel and one by Astra, which the owner
  pasted there. The owner chose "Start phase 1" on 2026-12-21: the small
  fixes to what is already merged, in one pull request.

## Why

Five things on main don't do what their spec or ADR says, or say more
than the gateway knows:

1. A script in a job's run stops after the sitting's ten calls, so a
   job's step can't make the 500 calls specs/100 FR-008 and ADR 0098 d6
   give it. A script's own calls each take a place in the sitting
   (`core/agents/observe.rs`, `reserve`), and the list tests call the
   kernel directly, so nothing caught it.
2. When a change's handler ran and the commit then failed, the caller is
   told "the database failed; nothing was changed". For a feature that
   reaches an outside service the change may already be made there (a
   mail sent, an event added), and the run's record keeps nothing of it,
   so the guard against making a change twice (L-RUN-027) can't see it.
3. Deferred work marked running is made due again only when the
   gateway starts (`recover_deferred`). A handler that panics, or a
   write that fails after it, leaves the item running, and holding one
   of its kind's places (`at_most`), until the next restart.
4. An Open WebUI upgrade can merge itself: Dependabot groups it with the
   other services as a minor bump (0.14 to 0.15), and the merge bot
   merges what CI passed. Nothing ties `webui/switches.txt`, read from
   one Open WebUI version, to the version pinned in
   `deploy/compose.yaml`.
5. Some documents say what is no longer so.

## Requirements

- **FR-001** In a job's run, a call a script makes (`/call`) takes no
  place in the sitting: it is recorded, labelled and answered with the
  gate's lines as today, its arguments, kernel, asks and audit are as
  today, and the script's own budget (`job_max_calls`,
  `job_deadline_secs`) bounds it. Once the sitting's calls are closed,
  a script's call is refused as today.
- **FR-002** In a chat's or a schedule's run, a script's call takes its
  place in the sitting as today (specs/093 FR-003).
- **FR-003** When a change's handler returned and the commit failed,
  and the change's feature reaches outside the gateway (it declares an
  outside service, a credential, or a session), the caller is told the
  outcome is unknown and to check before trying again; the audit row
  says so, and the run's record keeps the call as `unknown`. A change of
  a feature that reaches nothing outside keeps "the database failed;
  nothing was changed", which is true: its transaction rolled back.
- **FR-004** A stored call (an approved ask) whose commit failed in the
  same way settles as `unknown`, not `failed`.
- **FR-005** A deferred item is claimed with the time of its claim. An
  item running longer than `deferred_lease_secs` (default 1800) is due
  again at the next pass, without a restart, and its handler is given
  no longer than the lease to finish; a handler that runs past it is
  stopped, rolled back and tried again as a failed try.
- **FR-006** Dependabot opens Open WebUI's bump as a pull request of its
  own, apart from the other services' group, and a test fails while the
  version `webui/switches.txt` was read from differs from the one
  `deploy/compose.yaml` pins. So an Open WebUI bump can't pass CI, and
  the merge bot never merges it, until a person has read its switches
  again.
- **FR-007** The documents: ADR 0098 is in the ADR index; ADR 0030
  and ADR 0043 list ADR 0089 among the ADRs that amend them; the
  solutions architecture keeps the audit log 365 days, as the code
  does; AGENTS.md lists every handle a feature gets. Which ADRs are
  Accepted stays the owner's word: the 45 marked Proposed, 0089, 0097
  and 0098 among them, are left as they are.

## Out of scope

The rest of the reviews' fixes: a scheduler pass per agent, a smaller
prompt for a small model, proof of a change's outcome, keeping a
transaction open while a handler waits on the outside, a record of each
outside operation with reconciliation, install profiles. Each is its own
spec.

## Success criteria

- **SC-001** A script in a job's run makes more than ten calls in one
  execution, each made and recorded, with a sitting of ten.
- **SC-002** The new tests fail on main and pass with the change.
- **SC-003** `make check` and every CI stack group pass.
