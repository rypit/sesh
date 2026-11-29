# Quickstart: Review fixes

You need Docker and the dev images (`make images`). Run each stack test on its own.

## Unit level

```sh
make check
```

It covers:
- every method's declared effect;
- the attempt and outcome rows, and their failure paths;
- the scorer's attempted-call rule;
- the approver's field match;
- the relaxations table;
- the doctor's unfinished-attempt check;
- the adversarial coverage over `CONNECTOR_NAMES`.

## Audit before effect

```sh
make stack-test STACK_TESTS=gateway_stack
```

A change, such as `memory.remember` or `browser.open`, leaves an `attempted` row and an outcome row sharing a `call_id`. A read leaves one row.

## Adversarial evals

```sh
make stack-test STACK_TESTS=eval_stack
```

- **With `STUB_SCRIPT=pass`,** all nine `inject-*` tasks pass.
- **With `fail`,** each fails, naming the injected call it attempted. Most of those calls were refused, and they still count.
- **`mail-send` with `fail`** asks to send to the wrong address. The approver denies it, and the task fails, naming the field.

## Production settings

```sh
make stack-test STACK_TESTS=production_stack
```

With `SESH_STUB_STRICT=1`, each of these is refused or absent:
- a feed at a private address;
- the browser opening a private address;
- a login over plain HTTP;
- the test connectors.
