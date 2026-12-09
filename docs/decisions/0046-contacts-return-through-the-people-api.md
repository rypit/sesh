# 0046. Contacts return, through the People API

- **Status**: Accepted
- **Date**: 2026-12-08
- **Feature**: specs/043-google-contacts
- **Supersedes / Amends**: ADR 0045 (decision 1: one REST API of Google's is reached; decision 3: contacts return, as a fourth feature; decision 5: its host is one more row), ADR 0042 (contacts come back)

## Context

ADR 0045 brought Google back through its hosted MCP servers only, and
said contacts do not return. The person now asks for them: "I want to
be able to manage my contacts using an agent", with the Google login
they already have.

Read on 2026-12-08:

- **Google's MCP server for contacts only reads.** It is at
  `people.googleapis.com/mcp/v1` with three tools (`search_contacts`,
  `get_user_profile`, `search_directory_people`), each marked
  read-only; a found contact is a name and one address. Nothing adds,
  changes or removes a contact. Google's Workspace command line has the
  same three.
- **The People API does all of it** (`people.googleapis.com/v1`):
  search, list, get, create, update with an optimistic mark, delete,
  with the one scope `contacts`.
- **CardDAV** is offered by Google with OAuth, but its scope is
  undocumented, and no CardDAV MCP server takes a person's Google
  token a request; it would be a new component and a second protocol
  for the same data.
- **Google's rule from 1 February 2027**: external AI agents reaching
  Workspace data use the Workspace MCP servers or the command line;
  one that calls a REST API directly is held to Standard Tier quotas.
  The pages that list the tiered APIs name Gmail, Calendar and Drive;
  the People API is on neither list. The addendum that governs it
  could not be read.

## Decision

1. **`google_contacts` is a fourth Google feature,** named for the
   vendor for ADR 0045 d3's reason, with its own grant (scope
   `contacts` alone) on the person's one client (specs/042). ADR
   0045's "Contacts do not return" ends.
2. **It reaches the People API, a REST API: a named exception to
   "only its hosted MCP servers".** The reason is the one above: the
   server can't write. It is one exception, for this feature's
   `client.rs` and that host. Calendar, mail, Drive and Docs stay on
   their MCP servers, and nothing else of Google's REST surface is
   reached. Constitution VII names it (version 4.0.0).
3. **The exception ends when Google's server can write.** When the
   People MCP server (or its successor) has tools to create, update
   and delete a contact, `google_contacts` moves to it and this ADR is
   superseded. It also ends, the other way, if Google's 2027 rule
   turns out to refuse the People API to an agent: then the feature
   is read-only through the MCP server or is removed. Reads are not
   split onto the MCP server now: its contact is a name and one
   address, too little to change one from, and two protocols for one
   feature is more to trust.
4. **The core carries the token for a REST call too.** `cx.rest` is
   `cx.mcp`'s sibling: one request with the person's grant to a
   service the feature declares at one address. A feature still never
   sees a token; `GrantOf::token` becomes the core's alone. The
   component map holds the host to the feature's `client.rs`, as for
   an MCP server.
5. **sesh asks for every change, with no standing rule** (ADR 0045
   d8): add, change and remove each show the whole change. Google
   asks nothing itself on REST, so sesh's ask is the only one. A
   remove may be for good: the card says sesh can't bring it back.
6. **A change never overwrites what it didn't read.** An update
   carries the contact's source mark from a read in the same call;
   Google refuses a stale one, and the agent is told nothing was
   done. Only the fields given are sent.
7. **Contacts are untrusted and stay local** (ADR 0045 d10): a
   contact may have been synced, shared or imported, so every word of
   one is `Outside`, with its adversarial eval task. Nothing is
   stored or indexed.
8. **Tests reach no Google** (ADR 0045 d12): the stub fakes the six
   requests.
9. **Nothing here ran against Google.** The spec lists what a person
   records with a real account (ADR 0045 d13), with the quota and
   the 2027 rule's reach.

## Alternatives

- **The MCP server, read-only.** What ADR 0045 would allow: it can't
  do what was asked.
- **CardDAV**, direct or through an adopted MCP server. A second
  protocol and, adopted, a new trusted component holding a person's
  token, for less than the People API gives; and none found takes a
  token a request.
- **Reads on the MCP server, writes on REST.** Stays closer to the
  2027 rule for reads, at the cost of two contracts, a second grant
  scope set and a found contact too thin to act on.
- **Wait for Google to add write tools.** Not announced.

## Consequences

- Constitution VII's exception widens: a MAJOR version.
- `AGENTS.md`'s hard rule names the exception; the component map
  gains a row; the core gains `cx.rest` and its contract line.
- A person consents once more on the connect card, typing nothing.
  The People API must be enabled in their client's project.
- After 1 February 2027 the feature may be held to a lower quota, or
  need to move; decision 3 says which way.
- A person's contacts pass through the gateway's memory and the local
  model. The audit log keeps a contact's id only.
