# Quickstart: checking the runs group

Prerequisites: Docker running, `make test-db` (the tests' Postgres on
127.0.0.1:55432). Run one `cargo test` process at a time.

## 1. The places

```sh
cargo test --locked -p sesh-gateway --lib runs::slot
```

Expect: a chat claims an idle agent; a second chat waits for the first
and starts when it ends; a chat with a wait makes three background runs
give way and starts when the last has ended, woken (the test's look
interval is set long, so a start proves the wake-up); with no wait it
is refused `409` and nothing gave way; a background claim is refused
while a chat waits, at the limit, and for a piece of work already in
progress; another owner's runs are not counted.

## 2. Several runs at once, and one pass

```sh
cargo test --locked -p sesh-gateway --lib runs::tests
```

Expect, among the scheduler's tests: three pieces of work due for one
agent are in progress together after one pass and a fourth starts after
one ends (see [contracts/scheduler.md](contracts/scheduler.md)); with
`runs_at_once = 1` they take turns; a job's sitting in progress keeps
its next sitting from starting; a run that panics with two siblings in
progress ends failed as interrupted alone; runs in progress at
`recover` end failed, once.

## 3. The gate

```sh
cargo test --locked -p sesh-gateway --lib agents
```

Expect: the same call with the same result made directly, by a script's
call and as a look gets the same label, the same `run_calls` row and
the same lines (see [contracts/gate.md](contracts/gate.md)); a call
that names no run with two runs in progress is refused and nothing is
recorded in either.

## 4. Waiting

```sh
cargo test --locked -p sesh-gateway --lib channel
cargo test --locked -p sesh-gateway --lib relay
```

Expect: background model work goes on when the chat's run ends, having
read the runs at most twice; a card delivered during a streamed reply
reaches the chat without a timer.

## 5. The features that drove `tick`

```sh
cargo test --locked -p sesh-gateway --lib features::schedule
cargo test --locked -p sesh-gateway --lib features::job
```

Expect: all pass, through `pass().await.settled().await`.

## 6. The setting, the structure, the runtime

```sh
cargo test --locked -p sesh-core
cargo test --locked -p sesh-cli --test principles
(cd runtime && npm ci && node --test)
```

Expect: `runs_at_once` defaults to 3 and is refused at 0 and 9; the
four structure checks pass and each fails on its planted case; the
runtime's turns at once each call in their own run and connect once.

## 7. Everything

```sh
make check
```

The stack groups run in CI; `household_work_stack` has the step with
two runs of one agent at once in the real runtime.
