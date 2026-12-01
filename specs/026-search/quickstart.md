# Quickstart: checking search

## By hand (stub mode, real search models)

```sh
make images IMAGES="stub gateway embed rerank"
SESH_REAL_EMBED=1 SESH_REAL_RERANK=1 sesh up
sesh search status
```

1. Have an agent remember two facts, then search: `library.search`
   with words from one finds it; `memory.recall` behaves as before.
2. Load the fixture manual (the stack test's helper does this through
   the index's test kind) and search for a sentence from it in quotes:
   that passage is first, with its place.
3. Ask the same in other words: the passage is in the first three,
   `matched` shows `meaning`.
4. Stop the `rerank` service and search again: results still come, with
   `reranked: false`. Stop `embed`: quoted and word searches still
   work, with `meaning: false`.
5. As another person's agent, search for the same words: nothing.

## Automated

```sh
make check
make stack-test STACK_TESTS=search_stack     # the fixture set, real models
make stack-test STACK_TESTS=memory_stack
make stack-test STACK_TESTS=network_stack
make stack-test STACK_TESTS=eval_stack
```

See research.md R9 for what each covers, and contracts/ for the shapes.
