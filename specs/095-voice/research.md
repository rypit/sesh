# Research: voice in the chat

What the spec rests on. The route was chosen in the owner's research
document of 2026-12-18 (route B of five: Open WebUI to the alias router
to the inference server). This file holds what was read again against
main at 57f1c3b, the pinned Open WebUI (v0.14.0) and the pinned LiteLLM
(1.113.4), and what stays unknown. Nothing below was run against a real
speech model.

## R1. What Open WebUI does with speech (v0.14.0, source)

- Speech to text: `AUDIO_STT_ENGINE` empty means faster-whisper inside
  its own container. `openai` posts the recording as a multipart form
  (`model`, `file`, a `language` if set) to
  `<AUDIO_STT_OPENAI_API_BASE_URL>/audio/transcriptions` with
  `AUDIO_STT_OPENAI_API_KEY`, and takes `text` from the JSON answer.
- Text to speech: `AUDIO_TTS_ENGINE` empty means the browser's voices.
  `openai` posts `{model, input, voice}` to
  `<AUDIO_TTS_OPENAI_API_BASE_URL>/audio/speech` with
  `AUDIO_TTS_OPENAI_API_KEY`. `AUDIO_TTS_OPENAI_PARAMS` is a JSON
  object laid over that body, so a `voice` in it wins over the voice a
  person's settings name.
- The voice list a person is offered comes from
  `<base>/audio/voices`; when that fails Open WebUI lists OpenAI's six
  names. LiteLLM has no such route, so a person's picker would offer
  voices a local model doesn't have. **Decision**: pin the voice in the
  parameters (FR-010).
- `AUDIO_REALTIME_ENABLED` (off by default) makes a call hold a live
  socket to a speech-to-speech provider, by default a hosted one. It is
  a way to a model outside the relay. **Decision**: pin it off
  (FR-012).
- `USER_PERMISSIONS_CHAT_STT`, `_TTS` and `_CALL` default to allowed.
  An admin passes every permission; sesh's people are not admins.
  **Decision**: `_CALL` off (FR-013).
- `UI_VISIBILITY` is a JSON object of control ids to booleans; the
  settings screen leaves out a control whose id is false, for people
  who are not admins. The ids for the two engine pickers are
  `settings.speech_to_text_engine` and `settings.text_to_speech_engine`.
  It hides, and checks nothing on the server. **Decision**: hide both
  (FR-014), and say plainly it is not a lock.
- `/api/config` shows `audio.stt.engine`, `audio.tts.engine`,
  `audio.tts.voice` and `audio.realtime.enabled`; an admin's
  `/api/v1/audio/config` shows the models and addresses, and the keys,
  which the doctor must not print.
- sesh runs Open WebUI with `ENABLE_PERSISTENT_CONFIG` off, so these
  are read from the environment at each start, as its other pins are.

## R2. What the router does (LiteLLM 1.113.4, package source)

- The proxy serves `/v1/audio/transcriptions` and `/v1/audio/speech`
  and forwards each to an `openai/<model>` entry's `api_base`. An
  entry's `model_info.mode` may be `audio_transcription` or
  `audio_speech`.
- A key's `allowed_routes` and `models` limit it as they do the chat
  keys. An empty `models` list means every model, so a voice key with
  no alias left is deleted, never emptied (FR-008).
- **Unknown**: whether the forwarded form and the audio answer pass
  unchanged. The stack group checks it against the stub.

## R3. How a card reaches the agent today (main)

- A show action returns `core/shown.rs::summary`: the card's rows,
  bounded, with every field whose name could hold a secret, a login or
  an address dropped. Three actions use it; the others that show a
  card (a job started, a schedule made) return their own short result.
- The core then tells the agent, in fixed words, what it did with the
  card. Today each says not to describe it: "Shown to the person with
  this reply. Don't describe or repeat it.", "The person has been
  asked. Don't make the call again, and don't describe what they are
  shown.", and the same for a login, a connect and a service's
  confirmation. That is right for a person who is looking, and wrong
  for one who is listening.
- The login card, the connect card and the confirmation give the agent
  nothing but those words and, for a login, the host.
- **Decision**: change the words, not the content (FR-021, FR-022). The
  agent already knows enough to say what a card is for; it was told not
  to.

## R4. Where the settings go

- A generated Compose overlay per concern exists already (`ways-out`,
  the inference stack). Voice gets one, `compose/voice.yaml`, so the
  base file stays the same for every install and the overlay is absent
  when voice is off.
- Open WebUI must have its voice key when it first starts with voice
  on. `sesh up` already makes Open WebUI's chat key from the router
  before Open WebUI starts; the voice key is made at the same point.

## R5. What only the owner's machine can answer

From the research document's "Not checked", still open after this
change: the route end to end with oMLX; the audio format Open WebUI
gets back (it expects MP3 by default, oMLX's default is WAV); the
owner's oMLX version; other inference servers; how the voices sound and
how fast they are on an M5 Max; a phone's microphone in Safari over
Tailscale; when Open WebUI clears stored audio. Closed by this change:
whether a switch hides the browser's recogniser (it does, for people,
R1), and cards during a call (calls are off).
