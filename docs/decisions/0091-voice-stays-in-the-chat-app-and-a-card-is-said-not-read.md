# 0091. Voice stays in the chat app, speech goes through the router, and a card is said, not read

- **Status**: Proposed
- **Date**: 2026-12-18
- **Feature**: specs/095-voice
- **Supersedes / Amends**: amends ADR 0025 (one more Open WebUI way out
  is pinned off, and Open WebUI's audio engines are now set by sesh);
  ADR 0068 is unchanged and restated in d7

## Context

Voice was deferred on 2026-12-03. The owner's research of 2026-12-18
compared five routes and picked one: keep voice in Open WebUI, and send
speech through the alias router to the inference server, so no new
service joins the stack and the gateway never holds audio. He asked
for that route to be built, and added one requirement: with voice on,
the agent must know what a card holds at a summary level, so it can
tell a listening person what happened and what is shown, without
reading out anything sensitive such as a password prompt.

Three things on main bear on it:

- Open WebUI's router key reaches chat and the model list only, so it
  can't reach the router's audio routes.
- Open WebUI can do speech three other ways, none of which passes the
  router: a speech model inside its own container, the person's
  browser (its recogniser may send audio to the browser's vendor), and
  a realtime socket to a hosted speech-to-speech model.
- The core tells the agent, in fixed words, not to describe a card it
  delivered. That suits a person who is looking at the card. A person
  who is listening hears a reply that says nothing of it.

## Decision

1. **Speech is Open WebUI's, the models are the inference server's,
   and the only way between them is the router.** Two optional aliases
   in `sesh.toml`, `voice-in` (speech to text) and `voice-out` (text to
   speech), each name a model on the inference server. `litellm.yaml`
   lists each one set, with the mode `audio_transcription` or
   `audio_speech`. With one set, Open WebUI's engine for it is the
   OpenAI-compatible one at the router's address. sesh names no speech
   model, engine or voice of its own (principle IX). A voice alias is
   not a chat alias: no agent's key, eval key or chat key names it and
   no context limit is asked for it.
2. **The gateway handles no audio.** No recording, clip or transcript
   passes it, is stored by it or is audited. A dictated message is a
   typed message by the time the relay sees it. The principles test
   `speech_goes_from_the_chat_app_to_the_router_and_never_through_the_gateway`
   fails if the gateway, the runtime or the executor names an audio
   route, or if any module but `up/mod.rs`, `doctor/voice.rs` and
   `webui/voice.rs` does.
3. **Open WebUI has a second router key, for voice only.**
   `VOICE_ROUTER_KEY` reaches exactly the voice aliases that are set
   and exactly their audio routes. The chat key is unchanged and
   reaches no audio route; the voice key reaches no chat and no model
   list. `sesh up` makes it before Open WebUI first starts with voice
   on, keeps it in step with the aliases, and deletes it when no voice
   alias is set (never empties it: the router reads an empty model list
   as every model). It has a row in `SECRETS` and is rotated like the
   other router keys.
4. **One install has one voice.** `[voice] name` is required with
   `voice-out`, and is set both as Open WebUI's default voice and as a
   request parameter that overrides whatever a person's settings name.
5. **Three of Open WebUI's speech settings are fixed whether or not
   voice is on.** Realtime voice is pinned off (a row of `webui::PINS`):
   it is a way from Open WebUI to a model that passes neither the relay
   nor the router's aliases (principle II). Hands-free calls are off
   for people. A person's own speech-to-text and text-to-speech engine
   controls are hidden. Dictate and Read Aloud stay allowed. Every
   setting has a row in `switches.txt` and is read back by the doctor.
6. **The voice settings live in one generated Compose file**,
   `compose/voice.yaml`, present only while a voice alias is set. The
   doctor's `voice` check passes with voice off; with it on it sends a
   recording and a sentence through the router with the voice key,
   checks that the voice key is refused chat and the chat key refused
   audio, and reads Open WebUI's engines back. It prints no key.
7. **Nothing said approves anything.** An ask is decided only by a
   press on its card (ADR 0068). A dictated "yes" is a message like a
   typed one, and approves nothing. This change adds no way to answer a
   card by voice, and a test holds that an ask stays open through one.
8. **Where a reply may be heard, the core tells the agent to say what a
   card is, in place of telling it not to.** The gateway has one
   setting, `spoken`, which `sesh up` turns on when `voice-out` is set.
   With it on:
   - a live chat's identity block says the person may be listening,
     that a card is never read aloud, that the agent says in a sentence
     what a card shows and says when one is waiting and what for, that
     it never reads out or asks for a password, a code or anything
     typed into a card, and that nothing the person says approves a
     change;
   - the core's fixed words on each card it delivers (`core/spoken.rs`)
     say the same for that card: a shown card is summed up in a
     sentence; an ask, a login, a connect and a service's confirmation
     are announced as waiting, with what they are for and nothing of
     what they hold.
   With it off, every word is what it was.
9. **`spoken` changes words, never content.** What the agent knows of a
   card is what it knew before: a show action's bounded result with
   every secret-shaped field dropped (`core/shown.rs`), its own call
   for an ask, and the host for a login. The login card, the connect
   card and a service's confirmation still give the agent nothing of
   what the person types or is shown. The words are the core's; no
   feature, agent or outside text supplies them (principle VI).

## Consequences

- A new install has no voice until its operator names the two models
  and a voice. Nothing asks about voice in `sesh setup` yet.
- Open WebUI holds one more secret, limited to audio.
- Each spoken reply and each dictation is one more request to the
  inference server, and the speech models take memory there (about
  2 GB for Whisper large-v3-turbo and Kokoro-82M by the research's
  arithmetic, not measured).
- Open WebUI keeps recordings and clips in its own data volume. sesh
  stores none; when Open WebUI clears them was not checked.
- With `voice-out` set, the agent's words about cards change for every
  chat of that install, read aloud or not: it says in a sentence what a
  card shows. A reader sees a line of text beside a card that used to
  stand alone.
- A card a hook adds after the reply (memory's count, a job's rest
  card) is unknown to the agent when it writes, so it can't speak of
  it.
- Hiding the engine controls is not a lock. Open WebUI's admin still
  sees them, and a person who writes their own settings through Open
  WebUI's API can still choose the browser's recogniser.
- Nothing here has met a real speech model. The stack test runs the
  whole route against the stub server, which answers the two audio
  routes with fixed text and a fixed clip.

## Alternatives considered

- **Widen Open WebUI's chat key** to the audio routes and the two
  aliases (what the research proposed). One key fewer. But the voice
  aliases would then show in the chat's model list, and one leaked key
  would reach both chat and audio.
- **Let each person pick a voice.** Open WebUI asks the speech server
  for its voices at a route LiteLLM doesn't have, and falls back to
  another vendor's six names, so a person would be offered voices a
  local model doesn't have. Possible later with a voice list sesh
  serves or a list in `sesh.toml`.
- **Hands-free calls on.** In a call whatever the microphone hears is
  sent as a message, turn after turn, and no one has seen how an
  approval card behaves in one. The switch is one line once someone has
  tried it.
- **Hide the engine controls only when voice is on.** Then an install
  without voice would still offer the browser's recogniser, which is
  the one way speech leaves the house without sesh's say.
- **`spoken` always on.** Simpler, and a browser's own voice can read
  replies in any install. It changes the agent's words for every
  install, including ones where no one listens.
- **`spoken` for each person**, in the users file. Right when two
  people in one install want different things; needs a place to keep
  it and a way to change it. The gateway's one setting can become the
  default for it.
- **`spoken` only for a turn that was dictated.** The gateway can't
  tell: a dictated message reaches the relay as text, and Read Aloud is
  pressed after the reply is written.
- **Give the agent more of a card when voice is on** (the ask card's
  rows, a login's fields). The agent already holds enough to say what
  a card is for: it made the call. More would move what the person is
  shown into the model's context, where the rules that keep secrets and
  outside text out of it would each need a second look.
- **Speech models in Open WebUI's container** (its built-in Whisper).
  No router change, but a model sesh's operator didn't name, running
  on the CPU of a Linux container on a Mac.
- **The gateway owns voice** (its own speech seam, a phone channel).
  The route for spoken notifications or a phone channel later; far more
  than Dictate and Read Aloud need.
