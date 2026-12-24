# Quickstart: A file of the corpus is found by its words, on every run

How to see that the change does what the spec says. The rule and the
lines are in [contracts/found.md](contracts/found.md); the rows in
[data-model.md](data-model.md).

## 1. The rule, with no Docker

```sh
cargo test --locked -p sesh-cli --test stack found_by
```

Expected: the rule's test passes: words and phrases find a file,
meaning alone and another file's result do not. Before the rule is
written (the step's rule as on main, any result for the file), the same
test fails at the meaning-only case.

## 2. The feature tier's corpus, with the faked reader

```sh
make test-db
cargo test --locked -p sesh-gateway --lib corpus
```

Expected: every row is found by the same rule, and the manifest's
checksums match the fixtures (the photo's new one among them).

## 3. The photo is made by the script

```sh
python3 -m pip install pillow pillow-heif python-docx openpyxl python-pptx
python3 scripts/file-corpus.py photo-of-page.jpg
git status --short fixtures/files
```

Expected: nothing changed: the script makes the committed bytes and
writes the committed checksum.

## 4. The step on the real services

```sh
make images
make stack-test STACK_TESTS=household_stack
```

or, where the images cannot be built, the pull request's
`stack (household_stack)` job.

Expected, with the rule and the old photo (the commit before the
photo's): the job fails every time with

```text
photo-of-page: found Some(false) where Some(true); the search gave … for the file…; its text starts "Et“ eC 5joholm Marine Service invoice 4471 Engine service, sjark Terna"
```

Expected, with the new photo: the job passes, and its steps show

```text
specs/106 [real] photo-of-page: real = { chat = "read", words = ["Invoice 4471"], found = true }
```

on every run of the same commit.

## 5. Everything else

```sh
make check
```

Expected: passes, with no other fixture's bytes and no other row
changed (`git diff --stat main -- fixtures/files`: two files).
