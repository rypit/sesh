# Spec: SearXNG goes out only to its engines

- **Feature**: 083-searxng-engine-domains
- **Date**: 2026-12-15
- **Issue**: #198 ([rypit/sesh#198](https://github.com/rypit/sesh/issues/198)),
  a follow-up of the threat model (#162)
- **Decision**: ADR 0079 (amends ADR 0071: `searxng-out` opens only the
  configured engines' domains)
- **Builds on**: specs/073 (one way out per service), specs/070 and ADR
  0068 (the operator picks SearXNG's engines), specs/081 (the home's own
  addresses)

## Why

Since specs/073 SearXNG reaches the internet only through its proxy,
`searxng-out`, but that proxy opens any public address on ports 80 and
443. A SearXNG turned by a crafted result or a bug in an engine could
still send what it holds (every query of every person) to any public
server. The operator already names the few engines SearXNG asks
(`[searxng] engines`), and each engine reaches a known site, so its way
out can open only those sites.

## What the operator sees

1. Nothing changes for the default engines (DuckDuckGo, Brave and
   Wikipedia): `searxng-out` opens `duckduckgo.com`, `brave.com` and
   `wikipedia.org`, each with its subdomains, and nothing else.
2. Naming other engines in `sesh.toml` opens their domains instead, at
   the next `sesh up`.
3. An engine whose code names no host (one that needs an address set up
   for it, such as a Torznab indexer) is refused by `sesh.toml`'s check,
   with a sentence that says why.

## Requirements

- FR-001 The proxy takes `public:<domain>`: that domain and its
  subdomains, only at public addresses (the `public` rule's check, the
  home's own addresses included) and only on ports 80 and 443. A host
  outside every listed domain is refused (403) before it is looked up.
  A domain is two or more labels of letters, digits and hyphens, not an
  address; a `*`, a port or an empty label is refused.
- FR-002 `deploy/searxng/engines.txt` lists, beside each engine's name
  and how it ships, the hosts its code and settings name. The script
  that writes it (`scripts/searxng-engines.sh`) reads them inside the
  pinned image, offline, from each engine module's base, search and API
  addresses, its settings' addresses and its website; a placeholder
  label (`{language}.wikipedia.org`) leaves the domain after it.
- FR-003 `sesh up` writes `searxng-out`'s command with one
  `public:<domain>` for each domain the configured engines' hosts
  register (by the public suffix list: `html.duckduckgo.com` is
  `duckduckgo.com`), sorted and each once, after the home's own
  addresses.
- FR-004 `[searxng] engines` refuses an engine that names no host.
- FR-005 `deploy/compose.yaml`'s `searxng-out` opens the default
  engines' domains, as `sesh up` writes them, so a stub stack keeps to
  them too.
- FR-006 The strict stack asks `searxng-out`, from SearXNG's own
  network, for a public host no engine names (refused, before any
  lookup) and for a default engine's host (not refused by the rule).

## Out of scope

- Proving every engine works through its domains: the hosts come from
  each engine's code, and an engine that also reaches another site (a
  country's own Google domain, say) finds that site refused and returns
  less. The defaults are the ones checked.
- Feeds (`feeds-out`): a person adds any feed, so Miniflux still opens
  any public address.
- A setting for extra hosts: an operator who needs one can name another
  engine; a setting can come when someone does.
