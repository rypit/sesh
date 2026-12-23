# Contract: the runtime seam

`core/seams/runtime/` is the only module that knows how an agent's
runtime is asked for a turn and how its reply reads. It imports
nothing from the relay.

```text
trait Runtime {
    turn(&RunRequest) -> Result<Heard, Failed>
}
```

- **Asked** at `POST {upstream}/v1/chat/completions` with the request's
  body and headers ([request.md](request.md)).
- **`Failed::Unreachable`**: no key for a background run's agent, or
  the request could not be sent.
- **`Failed::Refused { status, message }`**: any status that is no
  success; `message` is the runtime's own error message cut to 500
  characters, or `the agent couldn't answer`; at most 64 KiB of the
  answer is read for it.
- **`Failed::Cut`** is never the seam's own answer: it is what the
  turn says of a reply that began and then broke or passed a bound.
- **`Heard`**: `streamed` is true for `text/event-stream`. Its events,
  in order:
  - `Chunk(object)`: one chat-completion chunk rebuilt from the
    allowlist (`id`, `object`, `model`, `system_fingerprint`,
    `created`, `choices[].index`, `choices[].finish_reason` with
    `tool_calls` and `function_call` read as `stop`,
    `choices[].delta.role|content|reasoning_content`, `usage`'s
    numbers, `error.message`);
  - `Dropped(kind)`: something outside the allowlist, by kind, never
    content;
  - `Comment(line)`: an event of comment lines only;
  - `Done`: the `[DONE]` marker.
- **A whole answer** (`application/json`, at most 2 MiB): reduced by
  the same allowlist and given as one `Chunk` whose `delta` is each
  choice's `message`, then the end; no `Done`.
- **Bounds**: an event over 1 MiB, or a reply over its total (64 MiB
  for a chat, 4 MiB for a reply that is kept), ends the events with
  `Cut::TooLong`; a connection that breaks, with `Cut::Broke`. Nothing
  more is taken after either.
- **`Runtimes::models`** is unchanged: the model list for the chat
  app.

## In the test kit

- `FakeRuntime::then(agent, script)` and `reply(agent, text)`: a
  script from a `RunRequest` to a text or a failure, heard as one
  chunk carrying the finish, then `Done`.
- `FakeRuntime::hears(agent, script)`: a script that answers a `Heard`
  of its own events (pieces split mid address, dropped kinds, a cut).
- `Handed`: a turn it holds answers a `Heard` that waits for the
  harness's text.
