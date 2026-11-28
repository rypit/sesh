# 0016. The audit log and push notifications carry no personal content

- **Status**: Accepted
- **Date**: 2026-11-28
- **Supersedes / Amends**: ADR 0007 (the approval notification's text); the audit entry's `args_summary` (specs/002 data-model.md)

## Context

The audit log kept the first 40 characters of every string argument, so
it held the start of mail bodies, subjects and recipients, search and
document queries, text the browser typed into forms, and full URLs.
Feature 011 hid memory facts and queries by connector; every other
connector still logged content. Failed calls stored the upstream error
text in full.

Approval notifications carried the request's shown text: each argument,
up to 200 characters, so a mail body or a household fact. The household
document notice carried the document's title. ntfy is local, but the
notification travels on to a phone, and constitution VII names
"content-free push wake-ups" as the only kind allowed out.

## Decision

- **Audit summaries hide content by default.** Every string argument is
  logged as its length, `"(N chars)"`, unless its field is on a short
  list of non-personal fields, kept as before (at most 40 characters):
  `id`, `ref`, `kind`, `site`, `name` (a feed's name), `since`, `start`,
  `end`. A `url` is logged as its host. `latitude` and `longitude` are
  redacted. Other numbers and true/false values are kept. A field added
  later is private until someone adds it to the list. The rule is in
  `crates/sesh-gateway/src/redact.rs`, for every connector; memory's
  special case goes.
- **Failure reasons are cut** to 120 characters.
- **Push notifications are content-free.** An approval says who wants
  what, "Agent house wants to run mail.send. Tap to review.", and links
  to the approval page. The arguments stay on that page, which needs the
  one-time secret. The household document notice says only that a
  document was filed.
- The approval row keeps the shown text, which the page displays; the
  database is local, in the gateway's own Postgres (ADR 0010).

## Alternatives

- **A per-method list of sensitive fields** (the 011 approach). Every
  new connector or field would leak until someone remembered to list
  it.
- **Hash string arguments.** A hash of a short value (a recipient, a
  search) is easy to guess, and adds nothing an investigator needs that
  the length, the method and the time don't give.
- **Keep content in notifications, but shorter.** Still content on the
  phone and in any push relay.

## Consequences

- The audit log answers who called what, when, with what outcome, and
  on which sites, but no longer what was written or searched. An
  investigation that needs the content looks at the upstream service
  (the sent mail in Gmail, the document in Paperless).
- On a phone, a person sees only the request's kind, and taps through
  to read the details before deciding. The details page already
  needed the tap.
- The 004 approvals contract and the 002 audit data model change with
  this ADR.
