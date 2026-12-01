# Quickstart: checking files in and out

## By hand (stub mode)

```sh
make images IMAGES="stub gateway runtime"
SESH_REAL_EXTRACT=1 STUB_SCRIPT=agent sesh up
```

1. In Open WebUI, as the agent's owner, attach a PDF and a photo of a
   printed page to a message. The stub's agent reads each
   (`files.read`) and quotes it.
2. Ask for a spreadsheet: a file card appears under the reply. Download
   it and open it; a cell that began with `=` is text.
3. Open My files from the card: both sent files and the made one are
   listed with removal dates. Delete one: its card says the file is
   gone, and Open WebUI no longer has its copy.
4. Sign in as another person: none of the files, cards or references
   work.

```sh
sesh files list <owner>
sesh files add <owner> ./bill.pdf
sesh doctor        # webui-features, network-layout, files
```

## Automated

```sh
make check
make stack-test STACK_TESTS=files_stack
make stack-test STACK_TESTS=network_stack
make stack-test STACK_TESTS=eval_stack
```

See research.md R10 for what each covers, and contracts/ for the exact
shapes.
