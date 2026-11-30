# Quickstart: Memory

Agents remember facts per owner in the gateway's database (ADR 0015).
Before each chat turn, related facts are recalled into a block marked as
untrusted. Embeddings come from a local CPU model (`embed`).

```sh
scripts/dev-images.sh embed             # the embedding image, once
sesh agent add household-agent --owner household \
  --connectors search,memory --runtime <runtime>
sesh up
sesh doctor            # memory: ok
```

In Open WebUI (http://127.0.0.1:3000), tell `household-agent`:

- "Remember that the spare key is under the blue flowerpot."
- In a new chat: "Where's the spare key?" The fact is recalled.

A personal agent (`--owner ana`) remembers for Ana only. Saving to the
household's memory waits for Ana's approval.

See and forget, as the operator:

```sh
sesh memory list household
sesh memory forget household <id>
sesh memory forget household --all
```

In development, stub mode uses the stub's embeddings.
`SESH_REAL_EMBED=1 sesh up` runs the real model, as
`make stack-test STACK_TESTS=memory_stack` does.
