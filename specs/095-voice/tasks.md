# Tasks: voice in the chat, through two aliases

In order, test-first. FR-024 is each group's "tests first" task; FR-025
is T015. Analysis (2026-12-18): every requirement has a task and every
task a requirement; nothing in the plan departs from the constitution
(plan.md, Constitution check).

## Config and shared names

- [x] T001 Tests first (`sesh-core/src/lib.rs`, `sesh-cli/src/config.rs`): the two voice aliases are not chat aliases and ask for no context limit; `[voice] name` is required with `voice-out`, refused without it, and held to its characters; `sesh.toml` round-trips with and without voice (FR-001 to FR-003)
- [x] T002 `VOICE_IN`, `VOICE_OUT`, `is_voice_alias` in `sesh-core`; `Voice` and its rules in `config.rs`

## The router

- [x] T003 Tests first (`render.rs`): each voice alias that is set is listed with its mode; with none the file is unchanged (FR-005)
- [x] T004 The voice entries in `render.rs`
- [x] T005 Tests first (`up/mod.rs`, `secrets.rs`): the voice key's models and routes for each of the three cases; it is made before Open WebUI starts; it is updated when the aliases change; it is deleted and removed when voice goes off, and never updated to no models; no chat or eval key names a voice alias (FR-002, FR-006 to FR-008)
- [x] T006 `VOICE_ROUTER_KEY`: its `SECRETS` row and `sesh up`'s handling of it

## Open WebUI

- [x] T007 Tests first (`webui/voice.rs`, `up/compose.rs`, `webui.rs`): the overlay's text for each case and its absence with voice off; the realtime pin and its source; the `set` rows; every audio switch has a row in `switches.txt` (FR-009 to FR-015); (`tests/principles.rs`) only `webui/voice.rs` names Open WebUI's audio settings, and the gateway and the runtime name no audio route (FR-017)
- [x] T008 `webui/voice.rs`, the overlay in `write_compose_files` and the Compose file list, the three static settings in `deploy/compose.yaml`, the pin and rows in `webui.rs` and `switches.txt`, the doctor's read-back of them

## The doctor

- [x] T009 Tests first (`doctor/voice.rs`): off passes; on passes against a good router and Open WebUI; each failure is named (no key, an alias that doesn't answer, a key that reaches too much, Open WebUI set otherwise); no key is printed (FR-016)
- [x] T010 The multipart post in the `Http` seam; `doctor/voice.rs`; its place in `run_with`

## The stub

- [x] T011 Tests first (`sesh-stub-llm`): a recording posted as a form comes back as text; text comes back as a WAV clip; a form with no file and a body with no voice are refused (FR-004)
- [x] T012 The two audio routes in the stub server

## What the agent is told

- [x] T013 Tests first (`sesh-core/src/identity.rs`, `core/spoken.rs`, `core/runs/tests.rs`, kernel tests): off, every word is today's; on, the block carries the listening line for a live chat only, a shown card's words say to say what it shows, an ask's, a login's, a connect's and a confirmation's say a card waits and never to read it out, and each of those results holds nothing of the card but the fixed words and a login's host; words in a message approve nothing (FR-018 to FR-023)
- [x] T014 `GatewaySettings.spoken`, `Settings.spoken`, `Kind::SpokenChat`, `core/spoken.rs` and its users; `sesh up` turns it on with `voice-out`

## The stack

- [x] T015 Stack test first (`tests/stack/lifecycle.rs`): voice turned on in a running install; a recording comes back as text and text as audio through Open WebUI as a signed-in person; the doctor's `voice` passes; the voice key is refused chat and the chat key audio; a person can't start a call; the key is rotated; voice turned off removes the key and the overlay (FR-025)
- [ ] T016 Whatever T015 shows is missing

## Docs

- [x] T017 ADR 0091 and its row; `AGENTS.md`; the README; `docs/architecture/solutions-architecture.md`
- [ ] T018 After merge, the owner's: load a speech-to-text and a text-to-speech model in oMLX, set the two aliases and a voice, `sesh up`, `sesh doctor`, then Dictate and Read Aloud in the chat, and a login or approval card with Read Aloud on (the spec's Known weak spots)
