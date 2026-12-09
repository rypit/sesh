# Contract: the People API, as google_contacts uses it

Read on 2026-12-08 from Google's reference
(`developers.google.com/people/api/rest/v1/…`) and the discovery
document (revision 20261206). Nothing here ran against Google; what
the documentation leaves open is in the spec's Assumptions.

## The service

- Component `google-contacts`, at `https://people.googleapis.com`
  (a test stack: the stub).
- Every request carries the person's access token as a bearer, put
  there by the core (`cx.rest`). Scope:
  `https://www.googleapis.com/auth/contacts`, alone. It covers every
  request below. It does not cover "Other contacts" or a directory.
- A reply is JSON. An error is
  `{"error": {"code", "message", "status", "details"}}`; only `code`
  (the HTTP status) and `status` (an enum) are read.

## A contact's id

Google names a contact `people/c<digits>`. An agent's id is the part
after `people/`: `c` and 1 to 30 digits. Nothing else is a contact's
id: not `me`, not a profile's number, not `otherContacts/…`.

## The field mask

`READ = names,nicknames,emailAddresses,phoneNumbers,addresses,organizations,birthdays,biographies,metadata`
`LIST = names,emailAddresses,phoneNumbers,organizations`

## Requests

| Action | Request | Query | Body |
| --- | --- | --- | --- |
| `find` with words | `GET /v1/people:searchContacts` | `query`, `readMask=LIST`, `pageSize` (1 to 20) | none |
| its warm-up | `GET /v1/people:searchContacts` | `query=` (empty), `readMask=LIST`, `pageSize=1` | none |
| `find` without | `GET /v1/people/me/connections` | `personFields=LIST`, `pageSize`, `sortOrder=FIRST_NAME_ASCENDING`, `sources=READ_SOURCE_TYPE_CONTACT`, `pageToken` if given | none |
| `get`, and the read of `change`, and the cards of `change` and `remove` | `GET /v1/people/<id>` | `personFields=READ`, `sources=READ_SOURCE_TYPE_CONTACT` | none |
| `add` | `POST /v1/people:createContact` | `personFields=LIST` | a Person |
| `change` | `PATCH /v1/people/<id>:updateContact` | `updatePersonFields` (the changed fields), `personFields=LIST` | a Person |
| `remove` | `DELETE /v1/people/<id>:deleteContact` | none | none |

A search has no pages (30 at most, Google's bound). Google asks for
the warm-up before a search because its cache fills lazily: `find`
sends it only when a search found nothing, then searches once more.

## What is sent of a Person

Only these, and only when the action's arguments give them:

| Argument | Field |
| --- | --- |
| `given`, `family` | `names[0].givenName`, `.familyName` |
| `emails` | `emailAddresses[].value` |
| `phones` | `phoneNumbers[].value` |
| `addresses` | `addresses[].formattedValue` |
| `organization`, `title` | `organizations[0].name`, `.title` |
| `birthday` | `birthdays[0].date` (`year` left out for `--MM-DD`) |
| `notes` | `biographies[0]` (`value`, `contentType: TEXT_PLAIN`) |

- `add` also sends `memberships: [{contactGroupMembership:
  {contactGroupResourceName: "contactGroups/myContacts"}}]`.
- `change` sends `resourceName`, the top-level `etag` and
  `metadata.sources` exactly as its read returned them, and in
  `updatePersonFields` one name for each field its arguments touch
  (`names`, `emailAddresses`, `phoneNumbers`, `addresses`,
  `organizations`, `birthdays`, `biographies`). A field in the mask
  replaces that whole field at Google, so:
  - a single value (`names`, `organizations`, `birthdays`,
    `biographies`) starts from the item the read returned, less
    what Google computes (`metadata`, `displayName`,
    `displayNameLastFirst`, `unstructuredName`, `formattedType`),
    with the given parts set; an empty string takes a part out, and
    an item left with nothing is sent as an empty list;
  - a list (`emailAddresses`, `phoneNumbers`, `addresses`) is the
    given values in order; one whose value the contact already holds
    keeps that item's `type`.

## What is read of a Person

| Result | From | Made safe by |
| --- | --- | --- |
| `id` | `resourceName` | the id's shape, else the contact is left out |
| `name` | `names[0].displayName` | one plain line, cut to 300 |
| `given`, `family` (`get`) | `names[0]` | the same |
| `nickname` (`get`) | `nicknames[0].value` | the same |
| `emails` | `emailAddresses[].value`, `.type` | an address shaped like one, else left out; the kind from `home`, `work`, `other` |
| `phones` | `phoneNumbers[].value`, `.type` | a line cut to 60; the kind from `home`, `work`, `mobile`, `main`, `other` |
| `addresses` (`get`) | `addresses[].formattedValue`, `.type` | lines kept, cut to 500; `home`, `work`, `other` |
| `organization`, `title` | `organizations[0].name`, `.title` | a line, cut to 300 |
| `birthday` (`get`) | `birthdays[0].date` | numbers only, written `YYYY-MM-DD` or `--MM-DD` |
| `notes` (`get`) | `biographies[0].value` | cut to 2000 |

`find` gives lists of plain values (ten of each at most); `get` gives
each with its kind. A contact with no source of type `CONTACT` is
not one: not found. `nextPageToken` is passed on as `next` only when
shaped like a token.

## Replies

| Status | Is |
| --- | --- |
| 2xx | the result |
| 404 | not found |
| 400 with `error.status` `FAILED_PRECONDITION` | on `change`: the contact changed since it was read; nothing was done |
| any other 4xx | Google Contacts refused; nothing was done |
| 401, 403, 429, 5xx | the core's fixed words (`cx.rest`) |
