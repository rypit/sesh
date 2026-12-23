# Data Model: A file of the corpus is found by its words, on every run

No table, no column and no type of the product changes. What changes is
one row of the corpus's manifest and what one of its fields means.

## The manifest's row (`fixtures/files/corpus.toml`)

| Field | Before | After |
|---|---|---|
| `real.found` (every row that has it) | the search for `today.found_by`, within the file, gave any result for it | the search gave a result for it matched by `words` or `phrase` |
| `photo-of-page`: `sha256` | `0579d130…` | the new photo's, written by the script |
| `photo-of-page`: `made_by` | "…first lines, slightly turned, as a phone photo" | the same, "with a page's margin" |
| `photo-of-page`: `real` | `{ chat = "read", words = [], found = true }` | `{ chat = "read", words = ["Invoice 4471"], found = true }` |

Every other row and field is as it is. `today` (what the feature tier
expects with the faked reader) is unchanged for every row: the photo's
`today.words` is already `["Invoice 4471"]` and its `found_by`
"Sjoholm".

## What the stack step keeps for a row (`Found`, test code)

| Field | Meaning | Printed |
|---|---|---|
| `refused`, `chat`, `words`, `found` | as today | in the row's `real = { … }` line, as today |
| the text's start | the first 200 characters of what `files_read` gave, runs of whitespace made one space | only in a difference |
| the search's answers | for each result whose `ref` is the file, its `matched` | only in a difference of `found` |

## Rules

- `found` is true only by `words` or `phrase` (contracts/found.md).
- A row's `real` is compared exactly; a row without `real` is printed
  and not compared, as today.
