# Spec: The core's leftovers from the threat model

- **Feature**: 081-core-leftovers
- **Date**: 2026-12-15
- **Threat model**: Part of [#162](https://github.com/rypit/sesh/issues/162):
  F25 (edge cases in what counts as a public address) and F28 (small
  gaps between people's data), and a run's late calls found beside them
- **Decision**: ADR 0078 (a tool call names its run)
- **Builds on**: specs/072 (own addresses), specs/073 (the proxies),
  specs/037 (runs), specs/038 (the agent's tools)

## Why

- **Teredo (F25).** The public-address rule refuses NAT64
  (64:ff9b::/32) and 6to4 (2002::/16), whose addresses carry an IPv4
  one, but took Teredo (2001:0000::/32) as public. A Teredo address
  carries an IPv4 server and a client address too; nothing in sesh
  needs to reach one.
- **The proxies and the home's own address (F25).** `[gateway]
  own_addresses` (specs/072) names the home's addresses on the
  internet, which are not public to sesh. The gateway reads it, but
  `sesh-gateway proxy` reads no setting, so `searxng-out` and
  `feeds-out` let a search engine or a feed reach the router's outside
  face.
- **A run's late calls.** A tool call ran in whatever run its agent had
  in progress when it came. A background run that timed out could still
  have calls in flight in the runtime; they landed in the agent's next
  run, a chat's included, were judged by its kind and counted in its
  record.
- **Same-named uploads (F28).** Paperless versions that finish a task
  without naming its document leave the gateway to find the document by
  its title and file name among the admin's own. It took the newest
  match: two people's uploads with the same title and file name, read
  at the same time, could each be given to the other.

## What the person sees

1. Nothing new. A search engine or a feed on the home's own address, or
   on a Teredo address, is refused as the home network is.
2. A document whose owner can't be told apart from another upload's
   stays in the document service unassigned until it can be; the
   upload's reply says it is still being read, as it does for a slow
   one.

## Requirements

- FR-001 A Teredo address (2001:0000::/32) is not public, as NAT64 and
  6to4 aren't. Other 2001::/16 addresses stay public.
- FR-002 `sesh up` starts each proxy (`ntfy-out`, `searxng-out`,
  `feeds-out`) with one `--own <address>` for each of `[gateway]
  own_addresses`. The proxy takes them before or after what it opens,
  refuses one that isn't an address, and sets them as the home's own
  before it listens, so `public` refuses them.
- FR-003 The gateway names the run when it asks a runtime for a turn: a
  background run's request and a chat's forwarded request carry the
  header `x-sesh-run` with the run's id.
- FR-004 The runtime sends that id back on every tool call of the turn,
  in the call's `_meta` (`sesh/run`). `execute`'s script capability is
  bound to that run, as before.
- FR-005 A tool call or `execute` that names a run runs in that run
  only if it is the agent's and still running; otherwise it is refused
  ("that run has ended; nothing was run") and nothing runs. A call that
  names none runs in the agent's run in progress, as before (a client
  other than the runtime: the eval's harness, the stack tests).
- FR-006 When Paperless doesn't name an upload's document, the gateway
  gives it its owner only if exactly one of the admin's documents has
  the upload's title and file name. With more than one, none is given:
  the upload stays waiting, is tried again later, and the deferred work
  reports it stuck once its tries run out.

## Out of scope

- A unique mark on each upload (a custom field or a serial number):
  Paperless's versions differ in what `post_document` takes, and the
  fallback is only for versions that name no document.
- The tools listed (`tools/list`) still follow the run in progress: the
  SDK lists tools without `_meta`, and the kernel judges each call by
  its own run's kind (FR-005).
- A stub stack's proxies keep `compose.yaml`'s commands, so its relaxed
  `feeds-out` still opens the fake publisher: `own_addresses` is a
  household's setting.
