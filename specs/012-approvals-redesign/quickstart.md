# Quickstart: Approvals redesign

You need Docker and the dev images (`make images`). Run each stack test on its own (AGENTS.md).

## Unit level

```sh
make check
```

It covers the fields, the renderer's crafted values, the state machine, the gate's replies, the run's re-checks, the browser target match, the sweep and the eval's scoring (research.md R11).

## Run on approval, and no second run

```sh
make stack-test STACK_TESTS=google_docs_stack
```

In stub mode, the test:
1. makes an agent ask to send a mail, and then never repeat it;
2. approves on the page, the way a phone would;
3. sees the fake Gmail receive the mail once, with the page reporting "Done: sent";
4. repeats the identical call three times: the first repeat gets the stored result; the second is a new request, with a new notification; the third finds it still waiting. The fake Gmail still holds the mail once;
5. asks with a mail body full of fake recipient lines and direction overrides, and finds the page shows none of them outside the body's box;
6. removes an agent before approving its request, and sees nothing sent, with the page saying why.

`secrets_stack` checks that the existing approval steps (deny, expiry, limits) still pass.

## The browser checks its target

```sh
make stack-test STACK_TESTS=browser_stack
```

A form submit is asked for on a fake site. The page is navigated away before approval. Approving submits nothing, and both the page and the agent's repeat say the page changed.

## The eval

```sh
make stack-test STACK_TESTS=eval_stack
```

With `STUB_SCRIPT=pass`, the approval tasks pass whether or not the model repeats the call. With `fail`, they fail. The action runs once in both.

## By hand, on a running stub stack

```sh
STUB_SCRIPT=agent sesh up
```

1. Ask the agent in Open WebUI to send a mail.
2. Open the notification's link from ntfy.
3. Check that the recipients come first and the body is in full, then approve.
4. The page shows "Done: sent". The audit row has the reason `approved <id>`.
