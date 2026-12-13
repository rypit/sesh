# Spec: The agent asks before using a site the person was on

- **Feature**: 058-takeover-sites
- **Date**: 2026-12-13
- **Threat model**: finding F10 (browser group)
- **Decision**: ADR 0056
- **Builds on**: specs/049 (the person drives the browser), specs/055 (a new site asks once a chat)

## Why

When the person takes over to sign in somewhere (their mail, their bank)
and hands back, that sign-in stays in the agent's browser profile. Until
now the agent could then read and act there with no further yes, in this
chat and every later one: one takeover became standing access.

## What changes

1. While the person drives, every host the page is on is kept as one of
   the person's sites (the page they typed on, and where their input took
   it).
2. After they hand back, the agent's calls that act on the page
   (snapshot, click, type, submit, send, login, upload) are refused while
   the page is on one of those sites, or a subdomain or parent of one,
   and the agent is told to open it again.
3. `browser.open` of such a site asks, even when this chat already
   opened it: **"Open this site?"**, saying the person was in control on
   it and that the agent can use what they're signed in to there.
4. A yes (or a standing rule for the site) lets the agent use that site
   from then on; the person's other sites stay held. Taking over again
   holds them again.
5. The sites are kept in the agent's rows (`browser_person_sites`), so a
   later chat or a restart of the gateway asks too. `browser.read` uses a
   fresh browser with no sign-ins and is not affected.
6. The live view's window says the agent asks before it uses a site the
   person was on.

## Requirements

- FR-001 A host the page is on while the person's input drives it is kept.
- FR-002 Page calls other than `browser.open` and `browser.read` are refused on a kept site.
- FR-003 `browser.open` of a kept site asks, whatever this chat opened.
- FR-004 A yes or a standing rule clears the sites related to that host only.
- FR-005 The kept sites outlive the chat and the gateway's memory.

## Not covered

Sites the browser was signed in to before this change, and cookies a site
sets for a sibling domain the person never visited (a sign-in on
`accounts.example` that also signs in `other-example`).
