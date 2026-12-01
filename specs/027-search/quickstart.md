# Quickstart: checking search

## By hand (on the reference machine, real models)

`sesh.toml` names an embedding and a reranking model on the inference
server:

```toml
[aliases]
agent-main = "<chat model>"
sesh-embed = "<embedding model>"
sesh-rerank = "<reranking model>"

[gateway.search]
dimensions = <the embedding model's vector size>
```

```sh
sesh up
sesh doctor            # search: both aliases answer
sesh search check      # the fixed question set against these models
sesh search status
```

1. Have an agent remember two facts, then search: `library.search`
   with words from one finds it; `memory.recall` behaves as before.
2. Search for a sentence of an indexed document in quotes: that passage
   is first, with its place. Ask the same in other words: it is in the
   first three, and `matched` shows `meaning`.
3. Remove the `sesh-rerank` alias and `sesh up`: results still come,
   with `reranked: false`. Remove `sesh-embed`: quoted and word
   searches still work, with `meaning: false`.
4. As another person's agent, search for the same words: nothing.

## In stub mode

`sesh up` with the stub: the stub model answers the `embed` and
`rerank` purposes with made-up but repeatable numbers, enough to test
every mechanism and nothing about quality.

## Automated

```sh
make check
make stack-test STACK_TESTS=search_stack     # every mechanism, stub models
make stack-test STACK_TESTS=memory_stack
make stack-test STACK_TESTS=network_stack
make stack-test STACK_TESTS=eval_stack
```

See research.md R9 for what each covers, and contracts/ for the shapes.
