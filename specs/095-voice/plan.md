# Plan: voice in the chat, through two aliases

To be built from `tasks.md`. The paths are main's as read at commit
57f1c3b.

## Constitution Check

- I (the control plane is the only trusted zone): no trust moves. The
  router and Open WebUI were already between the person and the
  inference server. Complies.
- II (one way out): no new network, port or service. Audio takes the
  router's existing way to the inference server's one address. Open
  WebUI's realtime voice, a way to a model outside the relay, is pinned
  off. Strengthened.
- III (agents never see secrets): the voice key is Open WebUI's, never
  an agent's, and is never printed. When replies may be heard the
  agent is told never to read out or ask for a password or a code; a
  login still reaches sesh only by its card. Strengthened.
- IV (per-user isolation): the gateway stores nothing new. Open WebUI's
  audio cache is its own, per account, as its chats are. No change.
- V (side effects need approval): a spoken yes approves nothing (ADR
  0068); a test says so. Calls, where anything heard is sent, are off.
  Complies.
- VI (agent-authored content never becomes trusted implicitly): the
  new words are the core's fixed text. A dictated message is the
  person's message, as a typed one is. Complies.
- VII (local-first): speech runs on the operator's inference server.
  The browser's recogniser, which may send audio to a vendor, is no
  longer offered. Strengthened.
- VIII (adopt before build): no new component. Open WebUI's audio
  client, LiteLLM's audio routes and the inference server's speech
  models are used as they are. The component map does not change.
- IX (swappable inference): two more aliases; sesh names no engine,
  model or voice. Complies.
- X (every guarantee is executable): each requirement has a test
  written first (`tasks.md`), and the stack group has the negative
  tests: the voice key refused chat, the chat key refused audio, a
  person refused a call.

No violation to justify.

## Where it lands

### Shared types (`crates/sesh-core`)

- `lib.rs`: `VOICE_IN`, `VOICE_OUT`, `is_voice_alias`; `GatewaySettings.spoken`.
- `identity.rs`: `Kind::SpokenChat`, a live chat whose replies may be
  heard, with the listening line (FR-020).

### The CLI (`crates/sesh-cli`)

- `config.rs`: `[voice]` (`Voice { name }`), its rules, `chat_aliases`
  without the voice aliases, `voice_aliases()`.
- `render.rs`: the voice entries and their modes (FR-005).
- `webui/voice.rs` (new): everything that knows Open WebUI's audio
  settings: the overlay's text, the static rows, the routes and the
  read-back the doctor compares.
- `webui.rs`, `webui/switches.txt`: the realtime pin and its source
  (`/api/config`), the `set` rows.
- `up/compose.rs`: writes or removes `compose/voice.yaml`; turns
  `spoken` on in `gateway.toml` when `voice-out` is set.
- `up/mod.rs`: the voice key (made before Open WebUI starts, kept in
  step, removed), the overlay in the Compose file list.
- `secrets.rs`: the `VOICE_ROUTER_KEY` row.
- `host/http.rs`, `host/fake.rs`: a multipart post, for the doctor's
  transcription probe.
- `doctor/voice.rs` (new): the `voice` check.
- `deploy/compose.yaml`: the three settings that hold with voice off.

### The gateway (`crates/sesh-gateway`)

- `main.rs`, `core/kernel/mod.rs`: `Settings.spoken`.
- `core/spoken.rs` (new): the core's words about a card, written
  (today's) and spoken, in one place.
- `core/effects.rs`, `core/kernel/mod.rs`: take their words from it.
- `core/relay/mod.rs`: the chat's block is `SpokenChat` when spoken.

### The stub (`crates/sesh-stub-llm`)

- `main.rs`: `/v1/audio/transcriptions` and `/v1/audio/speech`.

### Docs

- ADR 0091 and its row; `AGENTS.md`; the README's deferred line and a
  short "Voice" section; `docs/architecture/solutions-architecture.md`.
  The diagram does not change: Open WebUI already talks to the router,
  and the router to the inference server.

## Order

Tests come first in each step. 1 config and shared names; 2 the router
file; 3 the key; 4 Open WebUI's settings and pins; 5 the doctor; 6 the
stub; 7 the gateway's words; 8 the stack group; 9 docs and the ADR.

## What is not built

A `sesh setup` question, a voice per person, and any change to the
gateway's handling of a message. See the spec's Out of scope.
