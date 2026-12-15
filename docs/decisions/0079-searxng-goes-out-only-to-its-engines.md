# 0079. SearXNG goes out only to its engines

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/083-searxng-engine-domains
- **Supersedes / Amends**: amends ADR 0071 (`searxng-out` opens only the
  configured engines' domains, not any public address)

## Context

ADR 0071 gave SearXNG one way out, `searxng-out`, which opens any public
address on ports 80 and 443, and left narrowing it as a later choice.
SearXNG holds every person's queries, and a compromised SearXNG could
send them to any public server (#198, a follow-up of #162). The operator
already names the engines SearXNG asks (ADR 0068), and each engine's
code names the site it asks.

## Decision

1. The gateway's proxy takes `public:<domain>`: that domain and its
   subdomains, at public addresses only (checked as `public` is, the
   home's own addresses included), on ports 80 and 443. Anything else is
   refused before it is looked up.
2. `deploy/searxng/engines.txt` lists the hosts each engine's code and
   settings name, read from the pinned image by
   `scripts/searxng-engines.sh`.
3. `sesh up` opens `searxng-out` to the domains the configured engines'
   hosts register, by the public suffix list, and nothing else;
   `compose.yaml` opens the default engines' domains.
4. An engine that names no host can't be configured.

## Consequences

- A SearXNG turned against the household reaches only the search sites
  it already asks.
- An engine that also reaches a site its code doesn't name in an address
  (a country's own Google domain, say) finds that site refused and
  returns less. The default engines are checked; another engine is the
  operator's choice and may need a look at its results.
- Changing the SearXNG image means running the script again, as before;
  a test fails until `engines.txt` is from the pinned image.
- Miniflux's way out (`feeds-out`) still opens any public address: a
  person may add any feed.
