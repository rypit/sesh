# Quickstart: A chat hears what came of its agent's earlier asks

## See it fail, then pass

```sh
make test-db
cargo test --locked -p sesh-gateway --lib relay::tests::a_chat_tells
```

On main, before the fix, expect
`a_chat_tells_its_agent_what_came_of_an_ask_once_before_what_the_chat_app_sent`
to fail with "no message holds the gateway's notices". With the fix it
passes.

## The three tests of the chat

```sh
cargo test --locked -p sesh-gateway --lib relay::tests
```

Expected to pass, among the relay's others:

- `a_chat_tells_its_agent_what_came_of_an_ask_once_before_what_the_chat_app_sent`
  (User Story 1; FR-001 to FR-004, FR-007)
- `a_chat_tells_its_agent_of_an_unknown_change_and_a_session_given_back`
  (User Story 2)
- `a_chat_with_nothing_to_tell_sends_what_it_sent_before` (User Story 3;
  FR-005)

## The block's one definition

```sh
cargo test --locked -p sesh-gateway --lib effects
cargo test --locked -p sesh-gateway --lib seams::runtime
```

Expected: the block's test passes (no block for no notice; the heading
and one line each otherwise), and a background run's request holds the
same text as before.

## Everything

```sh
make check
```

See [contracts/chat-request.md](contracts/chat-request.md) for the
request and [data-model.md](data-model.md) for what a notice is.
