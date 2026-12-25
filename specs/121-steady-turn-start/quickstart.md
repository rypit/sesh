# Quickstart: checking that a long chat starts the same way each time

## In this repository

```sh
cd runtime && npm test
```

Proves the stepped cut, where the context, the time and the notices
go, and SC-001 over a simulated chat of 200 messages (at least 9 turns
in 10 keep the request before the last exchange).

```sh
make test-db
cargo test -p sesh-feature-memory
cargo test -p sesh-gateway-core
cargo test -p sesh-stub-llm
cargo test -p sesh-features
cargo test -p sesh-cli --test principles --test specs
make check
```

Proves memory's before-a-turn text holds no found lines and its words
say to recall, that the runtime's notices heading is the core's, and
that the stub still reads the person's words.

The stack groups run in CI as they do today.

## On the owner's install (SC-004)

1. `sesh up` with the new images.
2. In a chat of 60 or more messages, send a short message and watch the
   inference server's log for the cached part of the prompt (oMLX and
   llama.cpp both log how many prompt tokens were reused).
3. Send another. Expected: nearly all of the prompt reused on most
   turns; a turn that reads it all again only when memory changed or
   the history passed its share again.
4. Compare the time to the first word with a short chat's.

Optionally, `sesh eval --only <memory task>` on his model, before and
after, to see whether the agent recalls when it should now that nothing
is searched for it.
