# 0045. Google returns, through its hosted MCP servers

- **Status**: Proposed
- **Date**: 2026-12-08
- **Feature**: specs/039-calendar (then `mail` and `googledocs`, a spec each)
- **Supersedes / Amends**: ADR 0042 (decision 2: nothing in sesh's code reaches Google; decision 5: the constitution), ADR 0043 (decision 29: nothing of Google is carried into the new code; the recipient scope returns with `mail`)

## Context

ADR 0042 removed the `mail`, `calendar` and `contacts` connectors before
the gateway became features and a core, and said mail and calendar
"come back later as features of the new shape, with the vendor in one
place". That reorganisation is done (ADR 0043, ADR 0044).

Since 24 November 2026 Google hosts MCP servers for Workspace, one per
product, each at its own host under `googleapis.com` with the path
`/mcp/v1`: Gmail (`gmailmcp`), Calendar (`calendarmcp`), Drive
(`drivemcp`) and Docs (`docsmcp`). A client authenticates with OAuth 2.0
using its own Google Cloud project and OAuth client, with scopes per
server. Personal Google accounts are admitted; a client made in
"personal mode" is reported to work for one Google account only. The
household's accounts are personal ones.

These facts come from secondary reports of Google's documentation,
which this change's author could not open. Decision 11 makes confirming
them the first task.

## Decision

1. **Google is a named exception to local-first again.** The gateway
   reaches Google's hosted MCP servers for Calendar, Gmail, Drive and
   Docs, and Google's OAuth endpoints, and nothing else of Google.
   Constitution VII names them (version 3.0.0).
2. **The gateway is the MCP client, and an agent never sees Google's
   tools.** A feature maps a pinned set of Google's tools to its own
   typed actions, which run through the kernel like any other. What a
   server's `tools/list` says (names, descriptions, schemas) is content
   from outside: it never reaches a model and never configures the
   gateway (constitution VI). A tool the feature doesn't map is never
   called.
3. **Three features: `calendar`, `mail` and `googledocs`.** `calendar`
   and `mail` are named for what they do. `googledocs` is an exception
   to the rule that a feature is never named for the service behind it:
   `docs` is the person's archive of papers (Paperless), and this
   feature is one vendor's document format and nothing else. Contacts
   do not return.
4. **Each host is reached through one module.** A feature's `client.rs`
   is the only module holding its server's host; `googledocs` holds two
   (Drive to find a document, Docs to read and edit it). The component
   map's "Google (removed)" row becomes one row per host, and a row for
   the OAuth endpoints, held by one seam of the core.
5. **A grant is a kind of credential the core owns.** A feature
   declares the scopes it needs; the core runs the consent (its own
   routes and a card in the chat), keeps the refresh token in the
   secret store under the feature's name and the owner, and hands the
   feature's seam a short-lived access token in memory. No token is
   logged, audited, returned or shown. A feature asks for the least
   scope its actions need, and each feature has its own grant: granting
   `calendar` gives nothing to `mail`.
6. **Each person has their own OAuth client.** The operator sets a
   person's client id and secret with a command that reads the secret
   from standard input; it lives in the secret store and in no file.
   One shared client would need Google's verification for Gmail's
   scopes, or lose its refresh tokens weekly while unverified.
7. **Reads never ask; what leaves the person's account asks.**
   `mail.send` asks every time and offers standing rules by recipient
   (the scope ADR 0043 d29 dropped). A change to a calendar asks, and
   one that invites or notifies someone else is a send. Creating or
   editing a Google document asks. A mail draft asks nobody: it stays
   in the person's account until they or an approved send sends it.
8. **What Google returns is untrusted, stays local, and is not
   indexed.** Every result is `Outside`; each feature has its
   adversarial eval task. Mail, events and documents reach only the
   install's own models. They are not put in the index in these specs.
9. **Built as fresh.** A Google grant left in the secret store from
   before ADR 0042 is still neither read nor listed.
10. **Tests reach no Google.** The stub serves a fake MCP server per
    feature and a fake OAuth endpoint; a test stack points the
    components at them (`[outside]`).
11. **A spike against the live servers comes first.** With a test
    account, a person records each server's `tools/list`. It settles
    what this ADR assumes: whether Gmail offers a send tool (if not,
    `mail` stops at drafts and decision 7's send has no action),
    Docs' tools and their schema, the scopes each tool needs, and
    whether a personal-mode client is one account's. The recorded lists
    become the specs' contracts.
12. **Three specs, in this order:** the grant with `calendar`
    (specs/039), `mail`, `googledocs`. Calendar proves the grant on the
    smallest surface.

## Alternatives

- **Call Google's REST APIs from the gateway,** as before ADR 0042. More
  code of sesh's own per product, and Google is reported to require its
  managed interfaces for agents' access from February 2027.
- **Give the agent runtime Google's MCP servers directly.** The agent
  would hold a token and have a second way out (constitution II, III),
  and nothing would ask the person or audit a send.
- **Run a community Workspace MCP server in the stack.** One more
  adopted component holding every person's tokens, with no gain over
  the gateway holding them.
- **Pass Google's tool list through the gateway to the agent.** The
  agent's tools would be whatever Google's servers say they are today:
  unpinned, unreviewed text in the model's instructions, with no typed
  arguments for the kernel to check or to show the person.
- **One `google` feature.** It ties what an agent calls "mail" to a
  vendor (ADR 0042's objection) and makes one grant cover everything.

## Consequences

- Constitution VII is weakened by a named exception: a MAJOR version.
- `AGENTS.md`'s hard rule and the `create-feature` skill's "nothing of
  Google" change with specs/039's first task, in the same change as the
  component map, so the check and the rule move together.
- The core gains a credential kind, consent routes, a card and an
  OAuth seam; the contracts (`core.md`, `feature.md`) gain them.
- The operator needs a Google Cloud project per person with the MCP
  services enabled, and Google may bill for calls from April 2027.
- A person's mail, events and documents pass through the gateway's
  memory and the local model. Nothing of them is written to the audit
  log, which keeps ids only.
- The architecture document, its catalog and the diagram gain Google.
