# Contract: when a file of the corpus is found, and what a difference says

For the corpus's two tests: the stack tier's step
(`crates/sesh-cli/tests/stack/files_corpus.rs`) and the feature tier's
(`crates/sesh-gateway/src/features/files/corpus_tests.rs`).

## Found

Both tests ask `library.search` with
`{"query": <the row's today.found_by>, "kind": "file", "in": <the file's id>}`.

A file is **found** when the reply's `results` hold at least one result
with

- `ref` equal to the file's id, and
- `matched` holding `"words"` or `"phrase"`.

A result whose `matched` is `["meaning"]` alone does not count, whatever
its place in the list. A result for another file does not count.

| `results` for the file | Found |
|---|---|
| `matched: ["words"]` | yes |
| `matched: ["phrase", "words"]` | yes |
| `matched: ["words", "meaning"]` | yes |
| `matched: ["meaning"]` | no |
| none | no |

`found_by` in quotes (`"\"photo.gif\""`) is a phrase to the search, so a
file found by its name is matched by `phrase`.

## A difference's line (stack tier)

A passing row prints its line as today and nothing more:

```text
specs/106 [real] photo-of-page: real = { chat = "read", words = ["Invoice 4471"], found = true }
```

A row that differs from its `real` adds to the failure, one line a
difference, each ending with the start of the file's text (at most 200
characters, on one line):

```text
<id>: read: <chat> where <real.chat>; its text starts "<start>"
<id>: its text lacks "<word>"; its text starts "<start>"
<id>: found Some(false) where Some(true); the search gave 0 for the file; its text starts "<start>"
<id>: found Some(false) where Some(true); the search gave 2 for the file, matched ["meaning"], ["meaning"]; its text starts "<start>"
```

The text is a fixture's: made-up content of this repository.
