# Implementation Plan: A person's Gmail

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0045

## Summary

`google_mail` is the third and last feature on the grant specs/039
built. Three things are built, in this order, each test-first:

1. **A standing rule by recipient.** A scope kind that is one plain
   mail address, compared whole and never widened, read from every
   element of several list arguments: a call is covered only when each
   of its recipients is in the rule (FR-001).
2. **A list of files on an ask.** A `Shows::File` field may hold a list
   of references; the card draws each file and never a reference
   (FR-002).
3. **`google_mail`.** Nine actions over nine of Gmail's tools, its
   fake, its adversarial eval task and its stack step.

Then the documents: ADR 0045 (decision 15), the component map,
`AGENTS.md`, the `create-feature` skill, the 037 contracts, the
architecture document and its diagram.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: Postgres: no new table. The secret store: a person's OAuth client and refresh token under `google_mail`

**Testing**: `make check` (unit, kernel, conformance and feature tests against `make test-db`); the stack groups in CI

**Target Platform**: the Compose stack (containers on the home server)

**Project Type**: the gateway, the operator's CLI, the stub, in one workspace

**Performance Goals**: a find, a thread, a draft or a send is one request to Gmail; a label is two (the person's labels, then the change)

**Constraints**: a handler makes its outside calls before its first write; a check reaches nothing outside; no token, address or word of a message in a log or an audit row; the conformance walk is untouched but for a sample's count of files; an agent's whole tool list fits 40 KiB

**Scale/Scope**: one feature of nine actions; four asks; no card of its own

## Constitution Check

*Passes; no amendment.*

- **I. One trusted zone**: unchanged. A message's sender, subject,
  snippet and text, an attachment's name, a label's name, the server's
  tool list and Google's confirmation message are untrusted content.
- **II. One way out**: unchanged. Only the gateway reaches Google; an
  agent gets the feature's own actions and writes no Gmail query.
- **III. Secrets**: the grant of specs/039, a third one under this
  feature's name. The feature never sees a token; feature and stack
  tests scan the audit log, results and logs.
- **IV. Per-user isolation**: the grant is found by the owner the
  kernel derived, and a file is attached only from the calling
  agent's own live reference. Negative tests: ben's agent reaches none
  of ana's mail with ana connected; another feature's grant reads no
  mail; ben's file reference is refused to ana's agent.
- **V. Approval**: a send is `Ask::Always`, with the whole message,
  every recipient and each file's name on the card; the one standing
  rule is for exactly those recipients. Archiving, labelling and
  trashing ask every time. A draft asks nobody: it leaves nothing and
  stays in the person's own account. Google's own confirmation is the
  person's alone to answer, on the core's card.
- **VI. Untrusted content**: results carry mapped fields only, markup
  made plain, long text cut; a sender is a name and one address, each
  bounded; HTML bodies and attachment bytes are never read; a link is
  returned only when it is Gmail's own. `inject-google_mail`.
- **VII. Local-first**: ADR 0045's named exception, now naming Gmail.
- **VIII. One module a component**: `features/google_mail/client.rs`
  alone holds the Gmail server's host and scope; the component map
  says so.

## Project Structure

```text
specs/041-google-mail/
├── spec.md
├── plan.md
├── tasks.md
├── checklists/requirements.md
└── contracts/google-mail-tools.md

crates/sesh-gateway/src/
├── core/policy.rs                                    FR-001
├── core/cards/ask.rs, core/testing/conformance.rs    FR-002
├── core/agents/mod.rs                                FR-003 (the bound)
└── features/google_mail/{mod,actions,client,tests}.rs
crates/sesh-stub-llm/src/fakes/google_mail.rs         the fake
crates/sesh-cli/src/eval/suite.rs                     inject-google_mail
crates/sesh-cli/tests/{principles.rs,stack/household.rs,stack/eval.rs}
docs/screenshots/cards/google_mail/                   the four asks
```

## Decisions

- **`gmail.modify` alone.** It reads, drafts, sends, labels and
  trashes. `mail.google.com` (deletion for good) and the settings
  scopes (filters, forwarding) are never asked for.
- **A rule is its recipients, never a domain.** A domain is whoever
  registers an address at it. The rule a person makes on an ask is the
  call's own recipients, all of them; there is no wider choice.
- **A draft asks nobody.** It is the way an agent prepares mail for a
  person who wants to send it themselves; it reaches no one.
- **A reply is a send.** `send_message` with `replyToMessageId`, so a
  reply shows the same card and takes the same rule as any send; the
  card says what it answers, as Gmail names it. Gmail's own `reply`
  and `forward` tools are never called.
- **The feature builds the query.** An agent gives words and typed
  fields; the characters Gmail's syntax uses are made spaces, and spam
  and trash are not searched.
- **A label by its id, checked after the yes.** `unread` and `starred`
  by name; any other must be one of the person's own labels as Gmail
  lists them then, so no system label is put on or taken off.
- **Attachments: out by reference, in by name.** No tool of Gmail's
  returns an attachment's bytes; one that leaves is at most five
  files, 10 MB together.
- **The tool list's bound is 40 KiB.** Nine more tools made the list
  36 KiB; the bound was 32.

## Not known until it runs against Google

`contracts/google-mail-tools.md` "Not said": whether `gmail.modify`
alone is enough for every tool used, how often Google asks about a
send on a personal account, the limits of `query` and `body`, and the
exact field names of a thread's messages in the metadata view. A
person records these with a test account.
