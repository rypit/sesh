# 0054. The browser holds what a page sends until the person says yes

- **Status**: Proposed; amended by 0070, 0072
- **Date**: 2026-12-13
- **Feature**: specs/056-browser-holds-sends
- **Supersedes / Amends**: ADR 0053 and the browser's asks (specs/010, specs/049): "a form is sent only by submit" becomes "a page sends only with a yes"

## Context

The threat model (F1) found that only a native submit asked. Script
buttons, autosaving settings and beacons sent freely, and clicks went to
coordinates with no check of what was there.

## Decision

1. The gateway pauses every request of the agent's page at its start
   (CDP `Fetch`). A request that only fetches goes on. One that sends is
   held unless the page may send to its host just then.
2. The page may send while an approved `browser.submit` or `browser.login`
   runs, to its own host, and for 30 seconds after each of the person's
   own inputs in a takeover.
3. The agent is told what was held and may ask with `browser.send`; the
   person sees the site and where it sends. Any other call drops what the
   agent was told of.
4. A click is made only where `elementFromPoint` lands on the element.

## Consequences

- Sites that save as you go, or send analytics, show held sends in the
  agent's replies. Analytics are dropped when the agent moves on, and the
  page sees a network error.
- Every request now pauses once at its start, which costs a round trip to
  the gateway each.
- WebSocket messages aren't seen by `Fetch` and are not held.
