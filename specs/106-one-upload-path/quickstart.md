# Quickstart: One path for every file in sesh

1. `make test-db`, then `cargo test -p sesh-converter` (its own tests
   over the corpus: office text, RTF, picture limits, kind sniffing) and
   `cargo test -p sesh-gateway files` (the feature's tests and the
   corpus with a fake converter).
2. `make images IMAGES="gateway converter"` and `make stack-test
   STACK_TESTS=household_stack`: the real converter reads every corpus
   file; the log prints `specs/106 [real] <id>: real = {...}` for each.
3. On an install: attach a scan and a phone photo in a chat, ask the
   agent what the scan says and when the photo was taken; ask it to keep
   the scan as "Boat insurance". `sesh files list <owner>` shows both,
   with no name.
