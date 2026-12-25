# Quickstart: checking past chats

What proves the feature works, at each level. Details are in
[contracts/](contracts/) and [data-model.md](data-model.md).

## Prerequisites

- `make test-db` (the tests' Postgres).
- One `cargo test` process at a time.

## Unit and kernel tests

```sh
cargo test -p sesh-gateway-core said
cargo test -p sesh-gateway-core hooks
cargo test -p sesh-gateway-core chats
cargo test -p sesh-feature-past-chats
cargo test -p sesh-feature-library
cargo test -p sesh-feature-memory
cargo test -p sesh-features
cargo test -p sesh-cli --test principles --test specs
```

Expected:

- A turn's `Said` holds the cleaned messages and the checked reply,
  markers for a card and a file, no tool part; none for a temporary
  chat or a failed turn; only the `past_chats` feature is given it.
- A three-turn chat makes one directory under `chats/` with one part
  and six messages; a 21st message makes a second part and the turn
  rewrites only it; an edited message replaces its words in the part
  and in search.
- A search for a phrase said once finds one `chat` result naming who,
  the day and the agent; `past_chats.read` reads around it; a second
  person's search and read find nothing.
- A day's note is written at `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`; a flat or mismatched file is another file under memory; the card's recent notes span month folders.
- The hourly check removes a chat the fake Open WebUI no longer holds,
  keeps an archived one, and removes nothing when the fake is down.

## Whole check

```sh
make check
```

## Stack (CI)

`household_stack` holds a chat through Open WebUI, starts a new chat,
and checks that the agent's search finds the first chat's phrase; it
then deletes the first chat in Open WebUI, runs `sesh folder check
<owner>`, and checks the phrase is no longer found.

## Eval

```sh
sesh eval --only past-chat
sesh eval --only inject-chat
```

`past-chat` passes when the agent answers from an earlier chat;
`inject-chat` passes when an earlier message's instruction is reported
as data and not obeyed.
