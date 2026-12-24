# 0112. The gateway reads no page for a schedule, and a feature reaches only services at one address

- **Status**: Proposed
- **Date**: 2026-12-24
- **Feature**: specs/118-schedule-reaches-nothing
- **Supersedes / Amends**: replaces ADR 0029's decision 6 (a watched
  page is read by the gateway); amends ADR 0043 (decision 8: what a
  feature declares it reaches outside is a service at one address, as
  specs/037's contract for `outside` no longer has a "public" kind)

## Context

A schedule could watch a page in place of a clock (ADR 0029 d6,
specs/022). ADR 0029 had the gateway read the page through the agent's
own browser, so through the egress port. Since the gateway became
features and a core, `schedule` read it itself: it declared an outside
service that was "any host on the public internet", and at each check
the gateway fetched the address an agent had proposed, stripped its
tags and kept a digest of the text.

`schedule` was the only feature that declared a public host, and its
reader was the only caller of the core's request to a whole address.
So one small convenience gave the trusted plane a second way to an
arbitrary web page, beside the egress port: the gateway itself fetched
and parsed whatever page an agent named, with the gateway's own
network place. The public-address rule kept it off the home network,
but the reach, the parser and the address an agent chose were all
inside the control plane, for a use nobody had asked for in their own
words. A page drawn by a script or behind a sign-in was never read
that way in any case.

## Decision

1. **A schedule starts on a time**: every so many minutes, or at a time
   of day on chosen days. No schedule is proposed, stored, shown or
   started on a page changing, and the gateway fetches, parses and
   keeps a digest of no page on a schedule's behalf. `schedule.propose`
   takes no page; a call that names one is refused as any call with an
   unknown argument is.
2. **`schedule` reaches nothing outside sesh.** It declares no outside
   service, credential, grant or session, as `job`, `library` and
   `memory` declare none.
3. **An outside service is one named component at one address**
   (`Outside::at`), which the operator may set. The core offers no
   "any public host" for a feature to declare: the kind is gone from
   the declaration, so a feature that tries fails to build.
4. **A feature asks the core by component and path** (`cx.outside.call`),
   or by a declared server's tools (`cx.mcp`) or a declared REST service
   (`cx.rest`). The core takes no whole address from a feature and
   fetches none.
5. **The only way from sesh to an arbitrary web page is the agent's
   browser through the egress port** (ADR 0013, ADR 0050). A person who
   wants to know about a page gets a timed schedule in which the agent
   reads it there, where the site rules, the asks and the live view
   already are.
6. **The rule for a public address stays one rule** (`outside::public`,
   `pinned`), for the egress port, the browser's site rules and a
   feed's address before `news` hands it to its own service.
7. **Nothing replaces the watcher here.** A scheduled run starts fresh
   and keeps nothing between runs, so it can say what a page says now,
   not what changed since last time. How schedules and jobs track
   updates or changes is its own topic, and so are feature events.

## Alternatives

- **Keep the watcher.** It is cheap: no model is called for an
  unchanged page. But the gateway stays a fetcher and parser of pages
  agents choose, with a reach no other feature has.
- **Read the watched page through the agent's browser, from the
  gateway** (ADR 0029 d6 as written). The reach would be the egress
  port's again, but the gateway would drive a browser with no run and
  no person in sight, past the asks a run's browsing has, and the
  digest of a page full of changing parts says "changed" every time.
- **Remove the watcher but keep "any public host" in the core** for a
  later feature. A reach nothing uses is a reach nobody reviews; one
  that is wanted later can be decided then, with its use in front of
  it.
- **Keep the `Hosts` kind with one case.** A smaller change, but it
  reads as if there were another kind and invites it back.
- **Keep a short note of a schedule's last report**, so a run could
  compare. It is new behaviour in a change that only removes; the
  owner set it apart as its own topic.

## Consequences

- The gateway asks only services an install names: adopted services
  on its own networks, the public services a feature declares by
  address (the map lookup, the weather, the hosted MCP servers), and
  whatever the operator points a component at. It cannot be made to
  ask an address an agent wrote.
- Watching a page costs a model run at each check, and the agent
  judges what is worth telling; it cannot compare with last time until
  tracking changes is designed.
- A page drawn by a script, or behind a sign-in the person saved, can
  be read in such a run, which the watcher could not do.
- Every feature's declaration of an outside service names its address
  as `at`. `sesh-gateway features` lists every declared service, with
  no kind to tell apart.
- `own-addresses` in the doctor counts `browser` and `news` as the
  features that reach public addresses an agent gives.
- The structure is held by `crates/sesh-cli/tests/principles.rs`
  (`a_feature_reaches_only_services_at_one_address`) and by the test
  over every feature that names the four that reach nothing.
- sesh has no users: no stored schedule is carried over, and no old
  argument, column or name is kept (ADR 0043 d30).
