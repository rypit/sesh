# 0103. The stack follows what its agents use

- **Status**: Proposed
- **Date**: 2026-12-22
- **Feature**: specs/107-install-profiles
- **Supersedes / Amends**: amends ADR 0043 d10 (the gateway's feature
  list also says each feature's install profile and what it reaches);
  amends ADR 0049 (`sesh setup` offers the profiles)

## Context

Every install ran every service, whether an agent used it or not:
SearXNG and its proxy where no agent searches the web, Miniflux and its
proxy where none reads news, the file converter (1 GB) where none keeps
files. Both architectural reviews of main at b382f46 called the stack
heavy for one Mac; Astra's proposed three install profiles (Essential,
Personal, Complete) and "optional dependencies follow enabled
capabilities". No container had a log limit.

## Decision

1. **A feature declares its profile.** `Feature.profile` is Essential,
   Personal or Complete, ordered; a profile holds the smaller ones'
   features. Essential: memory, library, weather, places, directions,
   schedule. Personal adds job, browser, web, files, google_mail,
   google_calendar, google_contacts. Complete adds news, wiki,
   google_docs, google_sheets, google_slides. The test-only features
   are in none.
2. **The gateway's list says it; the CLI reads it.**
   `sesh-gateway features` gains `profiles` (each with its features)
   and `reaches` (each feature's components at one address, and
   `converter` for one that reads the person's files). The CLI names no
   feature.
3. **Optional services follow features.** `layout::OPTIONAL` maps a
   component to the services that run for it: `searxng` (with
   `searxng-out`), `miniflux` (with `feeds-out`), `converter`. `sesh up`
   names only those some agent's features reach and removes the rest
   (`rm --stop --force`). Compose profiles were not used: every one of
   sesh's Compose calls would have had to carry them. The gateway
   depends on none of the three. `sesh doctor`'s `services-healthy`
   expects the same set.
4. **What is kept.** Miniflux's role, database and secrets are made
   whether it runs or not. A secret only settings apply is rotated for
   a left-out service; one applied through the service is refused until
   an agent uses it.
5. **Profiles are per agent.** `sesh agent add --profile` grants a
   profile's features, with any `--features` added; `sesh setup` shows
   the profiles and takes one. Its default answer is unchanged.
6. **Logs are capped.** Every container keeps at most three files of
   10 MB (`json-file`), in every Compose file sesh ships or writes.

## Consequences

- An all-Essential install runs five containers fewer (about 1.9 GB of
  memory limits); an all-Personal one two fewer.
- The network table is unchanged: a left-out service's networks hold
  only the gateway (and Postgres for `feeds-db`).
- An agent added with a feature whose service isn't running gets
  "could not be reached" from that feature until the next `sesh up`.
- sesh's own sign-in, which the reviews put beside this, waits for the
  owner's decision on leaving Open WebUI.
