# Contract: the folder store (`core/folders/`)

## Who may call

Only the kernel holds `Folders`. A feature reaches it through
`cx.folder()`, refused unless the feature declares `Keeps.folder`, and
then only under the places it declared. Nothing else in the gateway
builds a path under the folders root or opens a file there
(`a_persons_folder_is_named_in_one_place`, `principles.rs`), and only
`core/folders/git.rs` names `gix` (the component map).

## A folder

`<root>/<owner_folder>/`: plain files, and `.git/` beside them. Made
with its repository on first use. One branch of first-parent commits;
no merge, no reflog, no remote; never rewritten and never pruned by
sesh.

## A place

```text
Place { at: "memory/", label: Words, edit: Some("edit"), changed: Some(fn) }
```

`at` is a directory prefix ending `/`. `label` is what the folder card
calls it. `edit` names the feature's action the person's Save runs.
`changed` is what the feature does when the check finds a file of its
place changed outside sesh. No two features' places overlap.

## A path

Relative, at most 200 characters and five pieces separated by `/`,
each piece `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`, none `.` or `..`. No
piece starts with a dot, so `.git` is never a path. Checked before the
disk. The owner's directory is taken from the context's owner. A file
is opened without following a link and must be a regular file; a
directory in the way must be a real directory. Anything else is
`Refusal::Invalid`, audited by the kernel as any refused call is.

## A version

A file's version is its git blob id (40 hex digits). `read` gives it;
a write may name the version it was made against.

## Calls

| Call | What it does |
|------|--------------|
| `read(path)` | the text and its version, or none |
| `list(prefix)` | names, sizes and last change under a place |
| `write(kind, writes)` | the one way files change; one commit; see below |
| `update(path, kind, f)` | under the lock: read, `f(text)`, write; for a caller that names no version |
| `history(path, limit)` | the settled changes to a path, newest first |
| `kept(version)` | the text of a version, from git |
| `put_back(path, version)` | a `write` of that text, kind `put_back` |
| `move_to(from, to)` | a directory moved inside the feature's place, one commit |
| `remove(path)` | a file taken out, one commit; history keeps it |
| `stamp()` | the words for where this call comes from |

There is no call that forgets: a forget is the owning feature's
`update` of the file without the entry's line, kind `forgot`.

## `write`

Each `Write { path, text, from }`: `from` is the version the caller
read, or none for a new file. In this order:

1. take the owner's lock (one change at a time in a folder);
2. read the tip; a new file that exists, or a file not at `from`, is
   `Refusal::Conflict` with the current version, and nothing is
   written; text equal to what is there writes nothing;
3. insert a `started` row in `folder_changes` for each file (origin
   from the context, never from the caller) and commit those rows on
   their own;
4. write each file: a temporary file beside it, sync, rename over the
   file, sync the directory;
5. write the commit from the tip's tree with those paths replaced, its
   message the fixed words for `kind` and the origin;
6. in the action's transaction: settle the rows with the commit, tell
   the caller the new versions (the caller updates search), audit.

If step 4 or 5 fails, the rows are marked failed and any file written
is put back from the tip. If the action's transaction fails after
step 5, the change stands: recovery settles it.

Text is UTF-8, at most 256 KiB a file, with no NUL.

## Recovery

On start, and before the next change to a folder, each `started` row:
the file at `to_version` is settled (the commit written if the tip
does not hold it; the place's feature told, so search follows;
audited); the file at `from_version` is failed.

## `check(owner)`

For each file under each declared place: if its version differs from
the tip's tree and no started row explains it, commit what is there as
one change, `changed, from outside sesh`, insert its settled rows with
origin `outside`, and tell the place's feature (`Place.changed`) so it
brings its search items and its records in step. Run at start, hourly
as housekeeping, and by `sesh folder check <owner>`. Files outside
every declared place are left alone.

## What it never does

Follow a link. Read or write outside the owner's directory, or inside
`.git` by a path. Take the origin from an argument. Put a file's text
or a path in the audit log, a commit's message, a table, a log line
or an error's words. Rewrite, squash or prune history. Fetch, push or
name a remote. Run a process.

## Tests that must exist

- another owner's file by `../`, by an absolute path, by an encoded
  slash, by a link planted in the folder: each refused, nothing read;
  a path into `.git`: refused;
- a feature outside its place: refused;
- two writers to one file at once: both changes in the file and in
  the history;
- a write naming a stale version: refused with the current one,
  nothing written;
- a write cut off after the started row, after the file and after the
  commit: the file is whole and recovery leaves the history, the
  records and search in step;
- a file changed by hand: `check` commits it as from outside sesh;
- an ordinary git's log and show in the folder read every change;
  no commit's message holds a file's text or a path;
- after a forget: the words in no file as it stands and no index
  item; the history holds the version before;
- a restore from a backup: files, history and search as before.
