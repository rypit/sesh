# 0083. Drive's server is a shared seam; Sheets and Slides cards say who owns the file

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/087-sheets-slides-owner
- **Supersedes / Amends**: ADR 0045 d5 (Drive's server moves from
  `google_docs`' `client.rs` to a core seam, `core/seams/google_drive.rs`),
  ADR 0047 d1 (`google_sheets` and `google_slides` also reach Drive's
  server, only for a file's owner)

## Context

A Docs edit card shows who owns the file (specs/071), so the person sees
when a change would land in someone else's document. Sheets' and
Slides' hosted MCP servers don't say who owns a file, and under ADR 0045
d5 only `google_docs` reaches Drive, the one server that does. Their
change cards show only the title, so a stranger's shared spreadsheet
titled like the person's own works as a drop box (threat model F19,
issue #195).

The person decided on #195: show the owner, and if the person may edit
the file, let sesh edit it for them too.

## Decision

1. **Drive's server is a core seam.** `core/seams/google_drive.rs` holds
   its host, its scopes and one call, `owner`, that asks
   `get_file_metadata` with `excludeContentSnippets` and reads only the
   owner's name. It follows ADR 0051's shared seam: a feature that uses
   it declares the seam's very `Outside`, and the conformance walk
   checks that. `google_docs` keeps mapping Drive's tools, now through
   the seam's host and scopes.
2. **Each feature reaches it with its own grant.** `google_sheets` and
   `google_slides` declare `DRIVE` and add
   `https://www.googleapis.com/auth/drive.metadata.readonly` to their
   own grants: a file's name, type and owner, nothing of its content.
   One feature's grant still gives another nothing (specs/042).
3. **Every change card shows the owner.** Each Sheets and Slides change
   card has an "Owner" row after the title, read in the same call; when
   Drive names no single owner it says so. A failed read refuses the
   ask, as a failed title read does.
4. **Nothing is refused for being someone else's.** The row tells the
   person; their yes decides.

## Consequences

- Connecting Sheets or Slides asks Google for one more permission.
- A Sheets or Slides change card costs one more call to Google.
- If Drive is down, Sheets and Slides changes can't be asked until it is
  back (fail closed, as for a title).
- Not checked against a real account here: that Drive's server answers
  `get_file_metadata` under `drive.metadata.readonly` alone. If it needs
  `drive.readonly`, the grant needs that wider scope, or this change
  waits.

## Alternatives considered

- **Each of Sheets and Slides holds Drive's host in its own
  `client.rs`.** Smallest change, but a component would be reached by
  three modules, against principle VIII's one module per component.
- **Sheets and Slides use `google_docs`' grant.** No new permission for
  the person to give, but one feature's grant would serve another,
  against specs/042, and a person without Docs connected would get no
  owner.
- **Refuse a change to a file the person doesn't own.** Closes the drop
  box outright, but blocks real work in a file shared with them for
  editing; the person chose against it on #195.
- **Ask Sheets' or Slides' own server.** Neither says who owns a file.
- **Show nothing and only warn in the card's note.** No call and no
  scope, but the person can't tell their file from a look-alike, which
  is the finding.
