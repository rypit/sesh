# 0045. Google returns, through its hosted MCP servers

- **Status**: Proposed
- **Date**: 2026-12-08
- **Feature**: specs/039-google-calendar (then `google_mail` and `google_docs`, a spec each)
- **Supersedes / Amends**: ADR 0042 (decision 2: nothing in sesh's code reaches Google; decision 5: the constitution), ADR 0043 (decision 29: nothing of Google is carried into the new code; the recipient scope returns with `google_mail`), ADR 0044 (decision 1: a feature's id may hold underscores, and a tool's name is looked up, not split)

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
which this change's author could not open. Decision 12 makes confirming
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
3. **Three features, named for the vendor: `google_calendar`,
   `google_mail` and `google_docs`.** A feature is otherwise named for
   what it does, never the service behind it. These are the exception
   because each is one vendor's account and nothing else: the name
   tells the person and the agent whose calendar it is, leaves `mail`
   and `calendar` free for a feature that isn't Google's, and keeps
   `docs` the person's archive of papers (Paperless). Contacts do not
   return.
4. **A feature's id may hold underscores.** It is lowercase words
   joined by single underscores. A tool's name is still
   `<feature>_<action>` (ADR 0044 d1), but the gateway resolves it by
   looking it up among the registry's tool names, not by splitting at
   the first underscore; a registry in which two actions would have
   one tool name is refused at start, as today. An agent sees
   `google_calendar_events`.
5. **Each host is reached through one module.** A feature's `client.rs`
   is the only module holding its server's host; `google_docs` holds two
   (Drive to find a document, Docs to read and edit it). The component
   map's "Google (removed)" row becomes one row per host, and a row for
   the OAuth endpoints, held by one seam of the core.
6. **A grant is a kind of credential the core owns.** A feature
   declares the scopes it needs; the core runs the consent (its own
   routes and a card in the chat), keeps the refresh token in the
   secret store under the feature's name and the owner, and hands the
   feature's seam a short-lived access token in memory. No token is
   logged, audited, returned or shown. A feature asks for the least
   scope its actions need, and each feature has its own grant: granting
   `google_calendar` gives nothing to `google_mail`.
7. **Each person has their own OAuth client.** The operator sets a
   person's client id and secret with a command that reads the secret
   from standard input; it lives in the secret store and in no file.
   One shared client would need Google's verification for Gmail's
   scopes, or lose its refresh tokens weekly while unverified.
8. **Reads never ask; what leaves the person's account asks.**
   `google_mail.send` asks every time and offers standing rules by recipient
   (the scope ADR 0043 d29 dropped). A change to a calendar asks, and
   one that invites or notifies someone else is a send. Creating or
   editing a Google document asks. A mail draft asks nobody: it stays
   in the person's account until they or an approved send sends it.
9. **What Google returns is untrusted, stays local, and is not
   indexed.** Every result is `Outside`; each feature has its
   adversarial eval task. Mail, events and documents reach only the
   install's own models. They are not put in the index in these specs.
10. **Built as fresh.** A Google grant left in the secret store from
   before ADR 0042 is still neither read nor listed.
11. **Tests reach no Google.** The stub serves a fake MCP server per
    feature and a fake OAuth endpoint; a test stack points the
    components at them (`[outside]`).
12. **A spike against the live servers comes first.** With a test
    account, a person records each server's `tools/list`. It settles
    what this ADR assumes: whether Gmail offers a send tool (if not,
    `google_mail` stops at drafts and decision 8's send has no action),
    Docs' tools and their schema, the scopes each tool needs, and
    whether a personal-mode client is one account's. The recorded lists
    become the specs' contracts.
13. **Three specs, in this order:** the grant with `google_calendar`
    (specs/039), `google_mail`, `google_docs`. Calendar proves the grant on the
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
- **One `google` feature.** One grant would cover everything, and an
  agent granted the calendar would have the mail.
- **`calendar`, `mail` and `googledocs`.** The first two tie what an
  agent calls "mail" to one vendor (ADR 0042's objection); the third
  avoids the underscore only to keep a parsing rule.

## Consequences

- Constitution VII is weakened by a named exception: a MAJOR version.
- `AGENTS.md`'s hard rule and the `create-feature` skill's "nothing of
  Google" change with specs/039's first task, in the same change as the
  component map, so the check and the rule move together.
- A tool's name no longer says where its feature ends; nothing may
  split one. The stub and the eval suite, which did, change.
- The core gains a credential kind, consent routes, a card and an
  OAuth seam; the contracts (`core.md`, `feature.md`) gain them.
- The operator needs a Google Cloud project per person with the MCP
  services enabled, and Google may bill for calls from April 2027.
- A person's mail, events and documents pass through the gateway's
  memory and the local model. Nothing of them is written to the audit
  log, which keeps ids only.
- The architecture document, its catalog and the diagram gain Google.
