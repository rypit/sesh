# Contract: what the turn gives the past_chats feature

## Who gets it

- `Keeps::chats: bool` on a feature's declaration. The conformance walk
  fails a registry with more than one feature that declares it.
- `TurnEnded::said: Option<Said>` is `Some` only for that feature's
  after-turn hook, and only when all of these hold:
  - the run is a chat (`TurnKind::Chat`);
  - the relay passed a stored chat id (`stored_chat` gave one: never a
    temporary chat);
  - the turn ended with a reply (not failed, not cut short by the
    person leaving before any of it arrived);
  - the agent is granted the feature (as for every hook).
- Every other feature's `TurnEnded::said` is `None`.

## What it holds

```rust
pub struct Said {
    pub chat: String,         // the stored chat id
    pub agent: AgentId,
    pub at: i64,              // the turn's time, seconds
    pub messages: Vec<SaidMessage>,
}

pub struct SaidMessage {
    pub who: Who,             // Person | Agent | Post { called: Words }
    pub text: String,         // text parts joined; never a tool part
    pub markers: Vec<Marker>, // Card { kind } | File { name }
}
```

- From the request the relay cleaned: each message with role `user` is
  `Person`; with role `assistant` is `Agent`, or `Post` when its text's
  digest is in `posted`. Messages with role `system`, `tool` or
  `developer`, and an assistant message with only tool calls, are left
  out. A text part is kept; every other part is left out, a removed
  file becoming `File { name }` where its name is known.
- A card removed by the relay becomes `Card { kind }` on the message it
  rode on, the kind being the card's declared id read from its address's
  path (never the address itself); where no kind can be read, `Card {
  kind: None }`, written `[card shown]`.
- An answer to an ask's card is never there (the relay strips it).
- Last, the reply: `Agent`, its text as the person saw it after the
  turn's link check, and a `Card { kind }` for each card delivered with
  it.
- A text longer than 128 KiB is cut there; the feature adds the `[cut]`
  line.

## Guarantees

- Built once, at `Turn::close`, from what the turn already holds; no
  request to Open WebUI.
- Not in any audit row, log or status. The hook's own audit names the
  feature and a count of messages.
- The hook runs before the run ends and after the reply's text has
  reached the person; a failure is recorded without content and does
  not change the reply or the run's end.
