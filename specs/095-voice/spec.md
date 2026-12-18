# Spec: voice in the chat, through two aliases

- **Feature**: 095-voice
- **Date**: 2026-12-18
- **Status**: Draft. Built against the stub. Not yet tried with a real
  speech model (see Known weak spots).
- **Decision**: ADR 0091 (speech goes from Open WebUI through the alias
  router to the inference server; the gateway never touches audio; when
  replies may be read aloud the agent says what a card shows and never
  what it holds)
- **Builds on**: ADR 0005 and principle IX (inference only by alias),
  ADR 0025 and specs/018 (Open WebUI's own ways out are pinned off),
  ADR 0021 (every secret is classed), ADR 0068 (only the person's
  signed-in chat decides an ask), ADR 0041 d1 and specs/037 contract §7
  (a show action's result is what its card shows, bounded), specs/024
  (the identity block)

## Why

sesh's chat has had a microphone and a speaker button since the day it
adopted Open WebUI, and neither goes through anything sesh checks. With
nothing set, Open WebUI transcribes with a small model on its own CPU
and reads replies with the browser's voices. The owner asked for voice
done properly: the speech models he runs on his inference server, the
research's route B, and an agent that can tell a person who is
listening what a card on the screen shows.

## The words

- **Voice in**: speech to text. The person speaks, the chat's message
  box fills with text, and they send it. Open WebUI calls this Dictate.
- **Voice out**: text to speech. The person presses a reply's speaker
  and hears it. Open WebUI calls this Read Aloud.
- **A call**: Open WebUI's hands-free mode, where whatever the
  microphone hears is sent as the person's message. Off in this spec.
- **Spoken**: a setting of the gateway that says a person may be
  listening to a reply and not looking at it.

## What the person sees

1. With `voice-in` set, they tap the microphone, speak, see their words
   in the message box and send them. The agent gets a typed message.
2. With `voice-out` set, they tap the speaker on a reply and hear it in
   the install's one voice.
3. A reply that comes with a card says, in a sentence, what the card
   shows. A reply made while a card waits for them (an approval, a
   login, a connect, a service's confirmation) says that a card is
   waiting and what it is for. It never reads out a password, a code or
   anything typed into a card, and never asks them to say one.
4. Saying "yes" approves nothing. Only a press on the card does, as
   before.
5. They cannot start a hands-free call, and they don't see the two
   settings that would move speech to the browser.

## What the operator does

```toml
[aliases]
voice-in = "<the speech-to-text model on your inference server>"
voice-out = "<the text-to-speech model on your inference server>"

[voice]
name = "<a voice the text-to-speech model has>"
```

Then `sesh up`. Either alias may be set without the other. `sesh
doctor`'s `voice` check says whether each answers.

## Requirements

### Configuration

- FR-001 `voice-in` and `voice-out` are the two voice aliases
  (`sesh_core::VOICE_IN`, `VOICE_OUT`). Both are optional and
  independent. sesh names no speech model, engine or voice of its own
  (principle IX): each is the operator's, in `sesh.toml`.
- FR-002 A voice alias is not a chat alias: no agent's router key, no
  eval key and Open WebUI's chat key may name it, no context limit is
  asked or taken for it, and the doctor's chat probes skip it.
- FR-003 `[voice] name` is the one voice replies are read in. `sesh up`
  refuses a `voice-out` with no name and a name with no `voice-out`. A
  name is 1 to 60 characters of letters, digits, `_`, `-` and `.`.
- FR-004 In stub mode voice is off unless the operator sets the
  aliases. The stub server answers both audio routes for any model
  name.

### The router

- FR-005 `litellm.yaml` lists each voice alias that is set, with the
  inference server's one address and key, the provider `openai` and the
  mode `audio_transcription` (voice in) or `audio_speech` (voice out).
  With no voice alias the file is what it was.
- FR-006 Open WebUI reaches the audio routes with a key of its own for
  them, `VOICE_ROUTER_KEY`: its models are exactly the voice aliases
  that are set and its routes exactly `/v1/audio/transcriptions` and
  `/v1/audio/speech` (only the one for an alias that is set). Open
  WebUI's chat key is unchanged: it reaches no audio route, and the
  voice key reaches no chat, no model list and no chat alias.
- FR-007 `VOICE_ROUTER_KEY` has a row in `SECRETS`: read by Open WebUI,
  applied as a router key, rotated by `sesh secret rotate` like the
  others. `sesh up` makes it before Open WebUI first starts with voice
  on, keeps it in step with the aliases, and never regenerates one the
  stack already uses.
- FR-008 When no voice alias is set, `sesh up` deletes the key at the
  router and removes it from the secrets file. A key is never updated
  to an empty list of models, which the router reads as every model.

### Open WebUI

- FR-009 With `voice-in` set, Open WebUI's speech-to-text engine is the
  OpenAI-compatible one, at the router's address, with the model
  `voice-in` and the voice key. Without it, Open WebUI is as it was.
- FR-010 With `voice-out` set, Open WebUI's text-to-speech engine is
  the OpenAI-compatible one, at the router's address, with the model
  `voice-out`, the voice key, and the install's voice both as the
  default and as a parameter that overrides whatever a person's
  settings name. One install has one voice.
- FR-011 These settings are written to one generated Compose file,
  `compose/voice.yaml`, present only while a voice alias is set. Its
  only variable is the voice key.
- FR-012 Open WebUI's realtime voice is pinned off
  (`AUDIO_REALTIME_ENABLED`), whether or not voice is on: it is a way
  from Open WebUI to a model that passes neither the relay nor the
  router's aliases (principle II). It is a row of `webui::PINS`, read
  back by the doctor's `webui-features`.
- FR-013 Hands-free calls are off for people (`USER_PERMISSIONS_CHAT_CALL`),
  whether or not voice is on. Dictate and Read Aloud stay allowed.
- FR-014 A person's own speech-to-text and text-to-speech engine
  controls are hidden (`UI_VISIBILITY`), whether or not voice is on, so
  the settings screen offers neither the browser's recogniser nor the
  in-browser voice model. This hides a control; it is not a lock
  (Known weak spots).
- FR-015 Every Open WebUI setting this spec sets has a row in
  `switches.txt` (`pinned` for FR-012, `set` for the rest), and the
  doctor reads each back from the running Open WebUI.

### The doctor

- FR-016 `sesh doctor` has a `voice` check. With no voice alias it
  passes and says voice is off. With one it fails, naming what failed,
  unless: the key is in the secrets file; each alias that is set
  answers through the router with that key (a recording comes back as
  text; text comes back as audio); the voice key is refused chat; the
  chat key is refused each audio route; and Open WebUI reports the
  engine, model, voice and address of FR-009 and FR-010. It prints no
  key.

### What the gateway does

- FR-017 The gateway handles no audio. No recording, clip or
  transcript passes it, is stored by it or is audited. A dictated
  message is a typed message by the time the relay sees it.
- FR-018 An ask is decided only by a press on its card (ADR 0068). No
  words in a message, typed or dictated, approve one. This spec changes
  nothing there, and a test holds it.

### What the agent is told when replies may be heard

- FR-019 The gateway has a setting, `spoken`. `sesh up` turns it on
  when `voice-out` is set; an operator may set `[gateway] spoken =
  true` without it (a browser's own voice can read replies too). Off,
  every word the gateway says is what it said before this spec.
- FR-020 With `spoken` on, the identity block of a live chat says that
  the person may be listening and that a card is not read aloud; that
  the agent says in a sentence what a card shows; that when a card
  waits for them it says so and what it is for; that it never reads
  out or asks them to say a password, a code or anything typed into a
  card; and that nothing they say approves a change.
- FR-021 With `spoken` on, the core's words on a card it delivered tell
  the agent to say what it shows, in place of telling it not to: a
  shown card ("say in a sentence what it shows"), an ask ("tell them
  what you asked for and that it waits for their answer on the card"),
  a login ("tell them a card is waiting for their login for <host>;
  never ask them to say a password or a code"), a connect and a
  service's confirmation (a card is waiting, and for what).
- FR-022 What the agent knows of a card is what it knew before: a show
  action's bounded result with every secret-shaped field dropped
  (`core/shown.rs`), its own call for an ask, and the host for a login.
  `spoken` adds no content to any result. In particular the login card,
  the connect card and a service's confirmation give the agent nothing
  of what the person types or is shown beyond the fixed words.
- FR-023 The words of FR-020 and FR-021 are the core's fixed text. No
  feature, agent or outside text supplies or changes them.

### Checks

- FR-024 Unit tests hold FR-001 to FR-008 (config, the rendered router
  file, the key's models and routes, its removal), FR-009 to FR-015
  (the overlay, the pins, the switch list), FR-016 (the doctor against
  a fake router and a fake Open WebUI), and FR-019 to FR-023 (the
  block's text, each delivery's words on and off, and that an ask's, a
  login's, a connect's and a confirmation's result holds nothing of the
  card).
- FR-025 A stack group turns voice on in a running install: a
  recording posted to Open WebUI as a signed-in person comes back as
  text, text comes back as audio in the pinned voice, the doctor's
  `voice` check passes, the key is rotated, a person can't start a
  call, and turning voice off removes the key and the overlay.

## Decided

Each is a default I picked where the owner had not said. The
alternatives are in ADR 0091.

1. **A key of its own for voice**, in place of widening Open WebUI's
   chat key. A widened key would put the two voice aliases in the
   chat's model list, and one leaked key would reach both chat and
   audio.
2. **One voice an install**, pinned over a person's own choice. Open
   WebUI lists another vendor's voice names when the speech server has
   no voice list, and a person who picked one would hear an error.
3. **The engine controls hidden always**, not only with voice on.
4. **Calls off for people.** In a call whatever the microphone hears is
   sent, and no one has yet seen how an approval card behaves in one.
5. **`spoken` follows `voice-out`**, and is the gateway's, not a
   person's. A per-person setting needs a place in the users file and a
   way to change it; that can come when two people in one install want
   different things.
6. **Voice is opt-in in stub mode**, so no other stack group changes.

## Clarifications

### Session 2026-12-18

The owner was on a call and had asked for the work to go on without
stopping, so each question was answered with the research's default,
or the safer choice where it gave none. Each answer is his to change;
ADR 0091 lists the alternatives.

- Q: Does Open WebUI reach the audio routes with its chat key, widened,
  or a key of its own? → A: a key of its own (Decided 1). The research
  proposed widening; a separate key keeps the voice aliases out of the
  chat's model list and the chat key as narrow as it is.
- Q: May a person pick their own voice? → A: not yet; one voice an
  install (Decided 2).
- Q: Are hands-free calls on? → A: off, as the research recommends
  (Decided 4).
- Q: When is the agent told to speak of cards? → A: when `voice-out`
  is set, or when the operator turns `spoken` on (Decided 5).
- Q: May the agent ask for a password aloud? → A: it may say that a
  login card is waiting and for which site, as the owner said ("It can
  prompt the user for passwords or ask for permissions, but it
  shouldn't read any of those specific contents"). It never asks the
  person to say a password or a code, since a spoken one would be
  transcribed into the chat.

## Known weak spots

- **Nothing here has met a real speech model.** The stub answers the
  two routes with fixed text and a fixed clip. Whether Open WebUI, the
  router and oMLX work together, in which audio format, and how it
  sounds, is for the owner's Mac.
- **The hidden controls are hidden, not locked.** Open WebUI hides them
  from people, not from its admin, and a person who writes their own
  settings through Open WebUI's API can still choose the browser's
  recogniser. Their audio then goes where their browser sends it.
- **Open WebUI keeps recordings and clips** in its data volume's cache.
  When it clears them was not checked.
- **A card a hook adds after the reply** (memory's count of what was
  saved, a job's rest card) is not known to the agent when it writes,
  so it can't speak of it.
- **A small model may still describe a card badly or not at all.** The
  words tell it to; only the eval on the owner's model shows whether it
  does.
- **The microphone needs HTTPS or localhost.** A phone has to reach the
  chat over HTTPS (`tailscale serve`). Safari on iOS was not tried.
- **An inference server with no audio routes** needs a second address,
  which sesh's one-address router file can't give it yet.

## Out of scope

- Hands-free calls, and Open WebUI's realtime voice.
- Voice owned by the gateway (a phone channel, spoken notifications).
- Questions about voice in `sesh setup`.
- A voice for each person, voice cloning, and a second speech server.
- Changing what Open WebUI does with speech when no voice alias is set,
  beyond FR-012 to FR-014.
