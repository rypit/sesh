# 0071. One way out per service, encrypted backups, and the images sesh names

- **Status**: Proposed; amended by 0079, 0080, 0081
- **Date**: 2026-12-13
- **Feature**: specs/073-stack-backups
- **Supersedes / Amends**: amends ADR 0024 (backups are encrypted and leave the secret store's key out), ADR 0026 (its host egress follow-up), ADR 0052 (no way out for four more services) and ADR 0063 (the operator's shell reaches Compose only through an allowlist)

## Context

The threat model found that LiteLLM, ntfy, SearXNG and Miniflux had a
full route to the internet, the household's network and the tailnet
(F13), with Miniflux following redirects after the gateway's check
(F25); that backups were plain archives holding
`INFISICAL_ENCRYPTION_KEY` beside the database it opens (F14); that
Compose inherited the operator's whole shell, image overrides included
(F22); that every router key could call every route of the router, and
the router fetched any image URL a message named (F23); that Open WebUI's
page policy allows inline scripts (F24); and that Actions were pinned by
tag, npm install scripts ran in image builds, and nothing rebuilt or
aged the browser image (F27).

## Decision

1. **One way out per service.** LiteLLM, ntfy, SearXNG and Miniflux are
   on internal networks only. Forwarders hold the router's and ntfy's
   loopback ports, as Open WebUI's (ADR 0052). Each way out is one
   small process, the gateway's binary, on the service's only
   non-internal network:
   - `router-out` forwards to the household's inference server as
     `sesh.toml` names it. The host keeps its name
     (`host.docker.internal`, carried by `router-out` as an alias); any
     other server becomes `router-out` in the router's config, so only
     plain http is accepted for a server on another machine.
   - `sesh-gateway proxy` is ntfy's (`ntfy-out`: its upstream's host and
     port, or nothing), SearXNG's and Miniflux's (`searxng-out`,
     `feeds-out`: public addresses on ports 80 and 443, resolved once
     and connected to as checked, the gateway's own rule). Every fetch,
     redirects included, is checked as it connects.
   - `sesh up` writes the parts `sesh.toml` decides to
     `compose/ways-out.yaml`. A test stack's fake publisher is opened by
     `feeds-out` only in `compose.relax.yaml`.
2. **Backups are encrypted.** An archive is `sesh-<time>.tar.gz.age`,
   age's passphrase recipient over the same tar. The passphrase is in
   `~/.config/sesh/backup-passphrase` (or `--passphrase-file`), outside
   the data folder, private, and at least 16 characters; the first
   backup makes one and says to keep a copy elsewhere. The archive holds
   no `INFISICAL_ENCRYPTION_KEY`: restore keeps this machine's, and says
   what to do when there is none (`sesh secret reset-store` now makes a
   new one).
3. **Compose gets only what sesh names.** Docker's own settings and the
   variables sesh passes; an image override is a test stack's only, and
   a household refuses one. The gateway's image is resolved to its id
   once a `sesh up`. `sesh doctor` fails when a running service's image
   isn't the one named (`images`) and warns when sesh's own images are
   old (`image-age`: the browser after 14 days, the others after 30).
4. **Router keys are limited to their routes.** A chat key reaches
   `/v1/chat/completions` and `/v1/models`; the gateway's key its
   channel's routes. The router fetches no image a message names by URL.
5. **Open WebUI's policy is unchanged.** specs/018 R5's reason holds:
   its page needs its inline scripts.
6. **The supply chain is pinned.** Every Action by commit SHA; `npm ci
   --ignore-scripts` in every build; Dependabot for `runtime/`; a weekly
   CI job builds the browser image from fresh layers, and `make images`
   always does.

## Consequences

- An inference server on another machine reached over https is refused
  until a way to keep its name is chosen (ADR 0080 chose one).
- A lost backup passphrase loses the backups. A restore onto a new
  machine needs the old `INFISICAL_ENCRYPTION_KEY` from the operator's
  own copy, or a fresh secret store.
- A test stack's `SESH_*_IMAGE` overrides no longer reach a household
  stack; a `sesh up` with one set refuses.
- SearXNG and Miniflux reach any public web server, not only their
  engines or feeds; narrowing that is a later choice (SearXNG's: ADR
  0079).
