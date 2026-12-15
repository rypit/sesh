# Spec: Sheets and Slides cards say who owns the file

- **Feature**: 087-sheets-slides-owner
- **Date**: 2026-12-15
- **Issue**: #195 ([rypit/sesh#195](https://github.com/rypit/sesh/issues/195)),
  a follow-up of the threat model (#162, finding F19)
- **Decision**: ADR 0083 (amends ADR 0045 d5 and ADR 0047 d1: Drive's
  server moves into a core seam that `google_docs`, `google_sheets` and
  `google_slides` use, each with its own grant)
- **Builds on**: specs/040 (Drive and Docs), specs/045 (Sheets), specs/046
  (Slides), specs/071 (a Docs edit card shows the owner Drive names),
  ADR 0051 (a shared core seam, for Nominatim)

## Why

A Docs edit card shows who owns the file (specs/071), so the person sees
when a change would land in someone else's document. Sheets' and Slides'
hosted servers don't say who owns a file, and only `google_docs` reaches
Drive, so their cards show the title alone. A stranger's shared
spreadsheet titled like one of the person's own works as a drop box: an
agent writes the person's figures into it, and the card looks the same
as for their own.

The person decided (comment on #195): show the owner; if the person
may edit the file, sesh may edit it for them too. So nothing is refused
for being someone else's.

## What the person sees

1. Every Sheets change card (write, append, clear, add a tab, insert rows
   or columns) and every Slides change card (add a slide, set a box's
   text, replace text, move or remove a slide) has an "Owner" row under
   the file's title, with the owner as Drive names them.
2. When Drive names no single owner (a file in a shared drive), the row
   says so.
3. Connecting Sheets or Slides asks Google for one more permission:
   seeing a Drive file's name, type and owner (`drive.metadata.readonly`),
   nothing of what any file holds.

## Requirements

- FR-001 Drive's server is the core's shared seam
  (`core/seams/google_drive.rs`): its host, its scopes and `owner`, which
  asks `get_file_metadata` (with `excludeContentSnippets`) and reads only
  the owner's name, made plain, one line and cut. `google_docs` keeps
  mapping Drive's tools through it.
- FR-002 `google_sheets` and `google_slides` declare the seam's `DRIVE`
  among their outside services and add `drive.metadata.readonly` to
  their own grants. Each reaches Drive with its own grant; no feature's
  grant is used by another.
- FR-003 Each change card of both features shows an "Owner" row after the
  title, read in the same call as the title; when Drive names no owner it
  shows a fixed sentence. A failed read refuses the ask, as a failed
  title read does.
- FR-004 No change is refused because the person doesn't own the file.
- FR-005 The owner's name is outside text: drawn only through the card's
  escape, never as a label.

## Not in this change

- How widely a Docs file is shared (the issue's last sentence): the
  person's decision asked only for the owner. Drive's metadata may carry
  sharing; showing it is left for a later spec.
