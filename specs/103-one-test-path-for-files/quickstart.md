# Quickstart: One test path for every kind of file

## Run the one test

```sh
make test-db
cargo test --locked -p sesh-gateway --lib corpus
```

Expected: `the_committed_corpus_is_whole` and
`every_file_in_the_corpus_takes_the_same_path` pass.

## See a difference

Change one row's `today.chat` in `fixtures/files/corpus.toml` (for
`photo-heic`, `"read"`), run the test again, and expect one line:

```text
photo-heic | read | read | unread: sesh doesn't read files of this kind
```

Change it back.

## Add a kind of file

1. Make it in `scripts/file-corpus.py` from made-up content.
2. Add its row to `corpus.toml` (see [data-model.md](data-model.md)),
   with `sha256 = ""`.
3. `python3 scripts/file-corpus.py <its file name>` writes it and its
   hash, and leaves the other fixtures as they are (some aren't
   byte-stable between runs).
4. Run the test; set the row's `today` from what it reports.

## Record the real services

```sh
make images
SESH_CORPUS_RECORD=1 make stack-test STACK_TESTS=household_stack
```

Each row prints `specs/103 [real] <id>: real = { … }`; put that line
in its row. Without `SESH_CORPUS_RECORD`, rows with `real` are checked
and rows without one are printed.
