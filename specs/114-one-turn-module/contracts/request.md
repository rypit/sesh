# Contract: what a runtime is sent for a turn

`RunRequest::body()` is the only writer. Every message the gateway adds
is a `system` message; they come first, in this order, each only when
it has something to say:

1. the identity block (always);
2. the line with the time (`sesh_core::NOW_PREFIX…`);
3. the features' context, under `sesh_core::CONTEXT_HEADER`;
4. a background run's fixed words (the source's, or the core's for an
   answer's follow-up);
5. the notices' block (`effects::notices_block`: `Notices from the
   gateway:` and a line each).

Then:

- **a chat**: the chat app's own messages, as the relay cleaned them.
  The body's other fields (`model`, `stream`, sampling settings) are
  the chat app's, untouched; its tool fields are gone.
- **a background run**: one `user` message, the stored request (or
  `Carry on.` when it is empty), then a blank line and the record so
  far when there is one. The body is `{"model": <agent id>, "stream":
  true, "messages": […]}`.

## Unchanged from main

- A chat with nothing to tell: byte for byte what `forwarded_body`
  wrote from the identity, the time and the context.
- A chat with notices: what specs/111's `chat-request.md` says.
- A background run: message for message what `run_messages` wrote.

## Headers (the seam's, see runtime-seam.md)

`x-sesh-run: <run id>` on every turn. `x-sesh-tools: <JSON list>` when
tools are named. A chat: the passed headers. A background run: the
runtime's own key as a bearer token.
