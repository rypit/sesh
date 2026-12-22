# 0104. Each person has a folder

- **Status**: Proposed
- **Date**: 2026-12-22
- **Feature**: specs/108-folder-store
- **Supersedes / Amends**: amends ADR 0034 (memory is files in the
  person's folder, found through the index, not rows of `memories`) and
  ADR 0102 (a file's bytes are kept in the person's folder, under
  `files/`, outside its history)

## Context

A person's memory was short facts in Postgres; their skills (recipes)
and schedules were rows too; their files' bytes were on the gateway's
volume. The owner asked for one place per person that holds what sesh
knows and keeps for them, readable as files, with history, and with a
forget that leaves nothing behind. It had to be measured against main
before it replaced anything (specs/108 US1, merged first as PR 263).

## Decision

1. **A volume per person.** `sesh user add` adds a named volume for the
   person, named by the digest of their id (the first 32 hex digits of
   its SHA-256, as `core/blobs.rs` names a folder); the compose file the
   CLI renders mounts it into the gateway at `/folders/<digest>`. Only
   the gateway mounts it. `sesh user remove` asks, then drops it.
   Backups take it with every data volume.
2. **A git repository, written by gix alone.** Each volume holds a bare
   repository (`.git`) for its text folders (`memory/`, later `skills/`,
   `schedules/`, `topics/`), written by gitoxide through one module,
   `core/folders/git.rs`, named in the component map. No C library, no
   `git` binary. History is one branch of first-parent commits; objects
   stay loose and there is no reflog. A commit's message is fixed words
   the core writes (action, who, place), never text or a path.
3. **`cx.folder`.** A feature reaches the folder only through a handle
   bound to the transaction's owner and to the top folders it declares
   (`Feature::folders`). Paths are checked before the disk (segments of
   `[a-z0-9_-]`, at most four, no `..`, no link). An edit names the
   version it read; a stale one is refused with the current text.
4. **A change is recorded before the disk.** `folder_changes` (owner,
   path digest, from and to version, state) is written and committed
   first, then the objects and the branch, then the index, the audit
   and the row's settling in one transaction. On start, a started row
   whose file is at its `to` is finished; one at its `from` is failed.
   No path or text is in any table but the index.
5. **A forget rewrites history.** From the first commit whose file held
   the text to the tip, each commit is written again with that file's
   blob edited, the same time and message; the branch moves once; the
   replaced commits, trees and blobs are deleted as loose objects. Other
   files keep their blobs, so their versions stand. A backup taken
   before a forget can still hold the text; a restore says how many
   forgets it predates.
6. **Memory is Markdown files, found through the index.** `memory/`
   holds `profile.md` (loaded every turn, under a word cap) and files of
   the agent's choosing. Each file is one index item of kind `memory`.
   Before each turn the core adds the profile, the recalled passages and
   the memory files' names, newest first, cut from the end within 4,000
   characters; nobody keeps an index file. A change to the profile asks
   in a chat and is refused in a background run; other memory is the
   agent's own to keep.
7. **Files' bytes live in the folder, outside git.** `core/blobs.rs`
   keeps its interface; its root is the person's `files/`. Before a file
   is indexed, gitleaks's rules (vendored data, read only by
   `core/secret_scan.rs`) look for a key; a file with one is kept but
   not indexed, and its card names the file and the kind of key, never
   the value.

## Consequences

- Adding a person recreates the gateway (`sesh up`), seconds of
  downtime; the owner chose a volume per person over one volume.
- gix adds about 900 lines to `Cargo.lock`; its unsafe code is its own,
  not the trusted plane's crates.
- The benchmark (`sesh eval --only bench`) compares the branch with main
  before it merges; nothing passes or fails on a number.
- Sharing a folder (specs/108 US9) amends constitution principle IV and
  has its own ADR (0105).
