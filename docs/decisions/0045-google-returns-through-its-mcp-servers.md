# 0045. Google returns, through its hosted MCP servers

- **Status**: Accepted
- **Date**: 2026-12-08
- **Feature**: specs/039-google-calendar, specs/040-google-docs, specs/041-google-mail, specs/042-one-client-a-person
- **Amended by**: ADR 0046 (decisions 1, 3 and 5: contacts return as `google_contacts`, through the People API); ADR 0047 (decisions 3 and 5: `google_sheets` and `google_slides`, each by its own server); ADR 0069 (a send with a file is never answered by a standing rule; a draft with a file or `reply_to` asks); ADR 0077 (decision 9: a service's confirmation is answered in the person's signed-in chat, not by the card's press); ADR 0092 (decision 7: the person makes their own client, and the connect card says how); ADR 0108 (decisions 6 and 7: a feature declares the tools it calls on a server and the core refuses another; the core answers a grant's status)
- **Supersedes / Amends**: ADR 0042 (decision 2: nothing in sesh's code reaches Google; decision 5: the constitution), ADR 0043 (decision 29: nothing of Google is carried into the new code; the recipient scope returns with `google_mail`), ADR 0044 (decision 1: a feature's id may hold underscores, and a tool's name is looked up, not split)

## Context

ADR 0042 removed the `mail`, `calendar` and `contacts` connectors before
the gateway became features and a core, and said mail and calendar
"come back later as features of the new shape, with the vendor in one
place". That reorganisation is done (ADR 0043, ADR 0044).

Google hosts MCP servers for Workspace, generally available, one per
product, each at its own host with the path `/mcp/v1`: Calendar
(`calendarmcp.googleapis.com`, 9 tools), Gmail (`gmailmcp`, 30 tools,
among them `send_message`, `reply` and `forward`), Drive (`drivemcp`,
18 tools) and Docs (`docsmcp`: `read_doc`, and `update_doc`, which
takes the Docs API's batch-update requests). From Google's
documentation, read on 2026-12-08:

- **Transport**: stateless streamable HTTP, MCP protocol version
  2026-07-28; a reply is JSON or an event stream. `tools/list` needs no
  token; `tools/call` needs an OAuth 2.0 access token with the tool's
  scopes.
  Not in the documentation, seen of the servers the same day
  (specs/044): a request's `Mcp-Method` header must repeat its body's
  method and a call's `Mcp-Name` its tool, or the server answers 400
  "Header mismatch" before it looks at the token.
- **OAuth**: the authorization server is `accounts.google.com`, with no
  dynamic client registration: a client is made by hand in a Google
  Cloud project, with the MCP service and the product's API enabled,
  and marked "Use this client for an AI-powered agent". A web client
  gets a refresh token only when it asks for offline access.
- **Personal accounts**: "Personal mode" makes a client that works for
  one Google account only and needs no verification by Google. The
  household's accounts are personal ones.
- **Google asks the user itself.** A call may come back unfinished
  (`input_required`) with a confirmation for the user: a message, a
  question, a set of choices (allow once, don't allow, and sometimes
  "always allow" for a tool, a resource, a recipient or an owner) and
  an opaque state. The client shows it and repeats the same call with
  the answer. Sends, invitations and changes to shared things ask by
  default; moving to trash asks every time; a private change usually
  doesn't; a read can. A pending confirmation lasts seven days. A
  client must declare that it can do this ("form elicitation") or use
  the smaller `/mcp/v1self` endpoint, which leaves out the tools that
  always ask (`send_message`, `delete_event`, sharing a file).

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
   return. (They do since ADR 0046, as `google_contacts`.)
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
7. **Each person has their own OAuth client,** made in Google's
   personal mode, which admits one account. The operator makes it and
   gives the person its id and secret; the person types them into the
   connect card's one-time form, as a site's login is typed
   (constitution III). They live in the secret store and in no file,
   once a person and an authority (specs/042): typed on the first
   feature's card, the client is there for every feature after it,
   whose card shows Connect alone. The client says who sesh is to
   Google; what a feature may reach is still its own grant, its own
   consent for its own scopes (d6). Forgetting the client disconnects
   every feature connected with it, and says so.
8. **sesh asks nothing for a read, and asks for every change.**
   `google_mail.send` asks every time and offers standing rules by recipient
   (the scope ADR 0043 d29 dropped). A change to a calendar asks every
   time, with no standing rule offered: one that invites or notifies
   someone else is a send, and who an event tells isn't known before
   the call. Creating or
   editing a Google document asks. A mail draft asks nobody: it stays
   in the person's account until they or an approved send sends it.
9. **Google's own confirmation is shown to the person by the gateway,
   and only the person answers it.** The gateway uses `/mcp/v1` and
   declares form elicitation. When a call comes back unfinished, the
   kernel stores a confirmation and shows a card of the core's:
   Google's message as outside text and the gateway's own buttons.
   On the person's answer the same action runs again with the answer.
   The gateway never answers for the person, and the yes they gave to
   sesh's own ask is not passed on as Google's. For a change the
   buttons are allow once and don't allow: what stands for a change is
   the person's standing rule in sesh, where a feature offers one. For a read they are always
   allow and don't allow where the service offers it for the whole
   tool, so reading a calendar doesn't ask each time, and allow once
   and don't allow otherwise (Drive, for a file others shared). Nothing
   is read on a read's answer: the agent's next same call carries it,
   once (specs/040).
   The opaque state is kept by the core and shown to no one. A person
   may so be asked twice for one change, once by sesh and once by
   Google; sesh's ask stays because Google asks nothing for a private
   change and constitution V does.
10. **What Google returns is untrusted, stays local, and is not
   indexed.** Every result is `Outside`; each feature has its
   adversarial eval task. Mail, events and documents reach only the
   install's own models. They are not put in the index in these specs.
11. **Built as fresh.** A Google grant left in the secret store from
   before ADR 0042 is still neither read nor listed.
12. **Tests reach no Google.** The stub serves a fake MCP server per
    feature and a fake OAuth endpoint; a test stack points the
    components at them (`[outside]`).
13. **A spike with a real personal account comes before the code
    that depends on it.** The documentation settles the tools, their
    arguments and the transport (specs/039's contract). It does not
    say, for a personal account: which reads Google wants confirmed and
    how often, how long a personal-mode client's refresh token lives,
    whether one project's client may be used from an address on the
    household's tailnet, or what the quota is. A person records these
    with a test account.
14. **Three specs:** the grant with `google_calendar` (specs/039),
    which proves it on the smallest surface; `google_docs` (specs/040,
    built second: it sends nothing to anyone); `google_mail` last
    (specs/041).
15. **Mail is sent as the person, so a send is theirs to allow.**
    `google_mail`'s draft asks nobody: it stays in the account. A send
    asks every time with the whole message, its recipients and the
    name of each file attached. The one standing rule it offers is for
    exactly the call's recipients (`Kind::Address`: every address in
    to, cc and bcc, each compared whole; never a domain, never a
    widening): a later send to those people, whatever it says, isn't
    asked, and one more address is. Archiving, labelling and trashing
    ask every time with no rule. Its grant is `gmail.modify` alone. It
    makes no filter and no label, forwards nothing as Gmail does,
    reads neither spam nor trash, and deletes nothing for good (Google
    refuses that to an agent as well). An attachment that arrives is
    named and never read; one that leaves is a file the person gave
    the chat, by its reference, bounded.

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
- **Use `/mcp/v1self` and answer no confirmation.** No send, no
  delete, and searches that silently leave out what would have asked.
- **Answer Google's confirmation with the yes sesh's ask got.** One
  question fewer, but the gateway would be answering a question the
  person never saw, and Google's may say what sesh's didn't (a
  recipient outside, a shared file).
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
- The operator needs a Google Cloud project per person, in personal
  mode, with a web client whose redirect address is the install's.
- The card model gains one button target, a window of the gateway's
  own, because Google's consent page can't be framed.
- The core gains an ask that comes from outside: Google's message is
  outside text on a card of the core's, with fixed buttons.
- A person's mail, events and documents pass through the gateway's
  memory and the local model. Nothing of them is written to the audit
  log, which keeps ids only.
- The architecture document, its catalog and the diagram gain Google.
