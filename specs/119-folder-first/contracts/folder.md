# Contract: the folder store (`core/folders.rs`)

## Who may call

Only the kernel holds `Folders`. A feature reaches it through
`cx.folder()`, refused unless the feature declares `Keeps.folder`, and
then only under the places it declared. Nothing else in the gateway
builds a path under the folders root or opens a file there
(`a_persons_folder_is_named_in_one_place`, `principles.rs`).

## A place

```text
Place { at: "people/", label: Words, edit: Some("edit") }
```

`at` is a file name or a directory prefix ending `/`. `label` is what
the folder card calls it. `edit` names the feature's action the
person's Save runs. No two features' places overlap.

## A path

Relative, at most 200 characters, pieces separated by `/`, each piece
`[A-Za-z0-9][A-Za-z0-9._-]{0,79}`, none `.` or `..`. The owner's
directory is taken from the context's owner. A file is opened without
following a link and must be a regular file; a directory in the way
must be a real directory. Anything else is `Refusal::Invalid`, audited
by the kernel as any refused call is.

## Calls

| Call | What it does |
|------|--------------|
| `read(path)` | the text and its SHA-256, or none |
| `list(prefix)` | names, sizes and last change under a place |
| `write(path, text, kind)` | the one way a file changes; see below |
| `append`, `prepend(path, line)` | `write` with the line added |
| `forget(path, lines)` | the file without those lines; that path's versions deleted |
| `history(path, limit)` | change rows, newest first |
| `version(change)` | the text before that change |
| `put_back(change)` | `write` of that text, kind `put_back` |
| `move_to(from, to)` | a directory moved inside the feature's place |
| `stamp()` | the words for where this call comes from |

## `write`

In the action's transaction, in this order:

1. take the advisory lock for this owner's folder (held to commit);
2. read the file; if the text is unchanged, stop;
3. insert `folder_changes` (origin from the context, never from the
   caller) and, unless the path keeps no versions, `folder_versions`
   with the old text;
4. write the new text to a temporary file beside it, sync, rename over
   the file, sync the directory;
5. return; the kernel commits. If the commit fails, the kernel's
   rollback step writes the old text back.

Text is UTF-8, at most 256 KiB a file, with no NUL.

## `check(owner)`

For each file under each declared place: if its SHA-256 differs from
its last change row's `after` (or it has no row), insert a change with
origin `outside`, and tell the place's feature (`Place.changed`) so it
brings its search items and its records in step. Run at start, hourly
as housekeeping, and by `sesh folder check <owner>`.

## What it never does

Follow a link. Read or write outside the owner's directory. Take the
origin from an argument. Put a file's text in the audit log, a log
line or an error's words. Run a process.

## Tests that must exist

- another owner's file by `../`, by an absolute path, by an encoded
  slash, by a link planted in the folder: each refused, nothing read;
- a feature outside its place: refused;
- two writers to one file at once: both changes in the file and in
  the history;
- a write cut off after the temporary file and after the rename: the
  file is whole and `check` leaves records and search in step;
- a forget: the words in no file, no `folder_versions` row, no index
  item; the change row holds no text;
- a restore from a backup: files, history and search as before.
