# Quickstart: checking the turn module

Prerequisites: the tests' Postgres (`make test-db`), one `cargo test`
process at a time.

## 1. The turn, alone

```sh
cargo test -p sesh-gateway --lib runs::turn
```

Expect its tests to pass: the opening lines for a chat's and a
background run's turn (same lines, same order, notices told once and
not to another owner's agent); a reply streamed and read to the end;
one reply three ways with the same text; dropped kinds and a cut reply
audited; the after-steps once, also when the runtime is unreachable or
refuses; a chat's turn dropped ends its run failed.

## 2. Every ending forgets

```sh
cargo test -p sesh-gateway --lib runs::ending
```

Expect one test per ending (finished, waiting, failed, limit, made
way, cancelled, a source's runs cancelled, cut off): an address the
run read no longer counts as read.

## 3. What stays around it

```sh
cargo test -p sesh-gateway --lib relay
cargo test -p sesh-gateway --lib runs
cargo test -p sesh-gateway --lib seams::runtime
cargo test -p sesh-gateway --lib commands
```

The relay's tests cover the chat app's side; the scheduler's a
background run's rules; the seam's the reduction, the splitter and
the ask; the commands' the test stack's chat as a turn (the harness
is handed the notices; its reply comes back checked).

## 4. The structure

```sh
cargo test -p sesh-cli --test principles a_turn_is_put_together_in_one_place
cargo test -p sesh-cli --test specs
```

The first fails on a planted second place for each rule of plan D11.

## 5. Everything

```sh
make check
```

## 6. In CI

The stack groups, `eval_stack` and `eval_failing_stack` among them:
the eval's scripted conversations run through the test stack's chat
as turns. They cannot be run in a session without the images; the
pull request's `ci-ok` is their result.

## What a person would notice

Nothing. For a look by hand on a stub stack (`sesh setup --stub`):
chat with the agent, have it ask for a change, decline it on the
card, and write again; the agent says it was declined (specs/111's
behaviour, now from the turn).
