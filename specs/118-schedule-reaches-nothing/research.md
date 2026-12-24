# Research: A schedule starts on a time, and the gateway reads no page for it

Nothing in the Technical Context needed clarifying; these are the
choices the removal forced, read from main at `2e40160`.

## R1. What an outside service's declaration looks like once "public" goes

- **Decision**: `Outside.hosts: Hosts` becomes `Outside.at: &'static
  str`, and the `Hosts` enum is deleted.
- **Rationale**: with `Hosts::Public` gone the enum has one case, which
  says nothing a field's name doesn't. sesh is built as if fresh (ADR
  0043 d30), so a shape kept only because it was there is a leftover.
  A feature that writes `Hosts::Public` then fails to build (FR-005),
  and so does one that writes `Hosts` at all.
- **Alternatives considered**: keep `Hosts` with the one case `At`: a
  smaller diff (no feature's declaration changes), but it reads as if
  there were another kind, and invites the second case back. Keep
  `Hosts::Public` in the core and only stop `schedule` using it: the
  person chose to remove it (clarification, 2026-12-23).

## R2. Who else asks the core for a whole address

- **Finding**: `Http::get` has three callers: `schedule`'s `watch.rs`,
  the test kit's `get` action (`core/testing/handles.rs`) and the
  probe's `fetch` with `public` (`core/testing/probe.rs`). `Http::send`
  is called only by `get`. Every other feature asks by
  `cx.outside.call(component, path, …)`, `cx.mcp` or `cx.rest`.
- **Decision**: `get`, `send` and `service()` go. The handle's one
  request is `call`: a declared component, a path under its address.
- **Rationale**: once no service is "any public host", a whole address
  can only name a declared service again, which `call` already does
  with less to check.
- **What stays**: `outside::public`, `addresses`, `pinned`, `Unpinned`
  are called by `core/egress.rs`, `features/browser/src/sites.rs` and
  `features/news/src/client.rs`; they are the one rule for a public
  address and do not change (FR-006). `news` hands a feed's address to
  its own service (FreshRSS) after checking it; it fetches nothing
  itself.

## R3. What refuses a call that still names a page

- **Finding**: `Propose` is `#[serde(deny_unknown_fields)]`; the kernel
  refuses a call whose arguments don't read, before the gate, so nobody
  is asked and nothing is stored.
- **Decision**: no word is written for it. The two cases in
  `a_bad_proposal_is_refused_before_anyone_is_asked` that named a bad
  page become one that names any page, and assert the same refusal an
  unknown argument gets.

## R4. Who drove the scripted watch

- **Finding**: the stub's `schedule-watch` script and its stored
  request are named only in `sesh-stub-llm` (its table and its own
  tests). No stack group (`crates/sesh-cli/tests/stack/`), eval task
  (`crates/sesh-cli/src/eval/`) or other test names them, or the fake's
  `/pier` page. The eval's `suite.rs` reads a different fake page
  (`/notice`) through the browser, which stays.
- **Decision**: the script, the stored request and `/pier` are deleted
  with nothing to rewire.

## R5. What the digest brought with it

- **Finding**: `watch.rs` hashes with `sesh_core::util::sha256_hex`,
  which others use, and strips tags with the core's
  `text::strip_tags`. No crate in a manifest is there for the watcher
  alone.
- **Decision**: no manifest changes. `text::strip_tags` stays: the
  Google features, `news`, `wiki` and the Drive seam call it.

## R6. The pictures

- **Finding**: the gallery draws one picture set for each sample of an
  asking action. `propose` has two samples: `weekly` (a time of day,
  asked in a chat) and `watch` (a page, asked elsewhere, so only the
  main chat is offered). The list card's fixtures hold a paused
  schedule that watches a parcel's page, whose row says "checks a
  page".
- **Decision**: the `watch` sample becomes `every`: the same card
  asked elsewhere, on an interval, so the ask's two places and the
  interval's line are still pictured. Its four pictures are renamed
  with it and redrawn. The list's paused schedule runs every four
  hours; the list card's pictures are redrawn. `make screenshots` must
  leave every picture that isn't `schedule`'s byte for byte as it is.

## R7. Where the decision is recorded

- **Finding**: ADR 0029 d6 says a watched page is read by the gateway
  through the agent's browser; the code since the features-and-core
  rework reads it directly. ADR 0043 d8 has the core own what a feature declares into,
  and specs/037's contract gave an outside service its two kinds.
- **Decision**: one ADR, 0112, replaces 0029 d6 and amends 0043 d8; it
  names this spec, and the plan and tasks name it (ADR 0106).
