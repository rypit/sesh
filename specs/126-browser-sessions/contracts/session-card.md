# Contract: the session's card, its socket and its buttons

The card is the core's `core/live`, at `/c/core/live/<grant>`; the
grant's `about` is `<feature>/<session id>`. Everything below is for
the grant's owner alone: a grant whose session row isn't its owner's,
or whose agent is no longer theirs, draws "This live view has ended."
(404) and its socket says the same and closes.

## The card, by the session's state

| State | Heading | Picture frame | Line | Note | Buttons |
| --- | --- | --- | --- | --- | --- |
| live, a run's | `<Name>'s <noun>` | live pictures | the stream's: "Live: <Name> is at work", "You have taken over", "Someone has taken over" | "Open it to watch closely or take over." | **Open** (main), **Stop** |
| live, the person's | same | live pictures | the stream's: "Live: nobody is driving", or "You have taken over" | same | **Open** (main), **Stop** |
| ended, finished or unwatched | same | the kept picture, or empty | "Ended {time} on {site}" / "Ended {time}" | none | **Start again** if an address is kept |
| ended, stopped | same | same | "You stopped it {time} on {site}" / "You stopped it {time}" | none | same |
| ended, restarted | same | empty | "Ended when sesh restarted" | none | same |
| ended, lost | same | empty | "Ended: the browser stopped" | none | none |

- `{time}` is a `Slot::Time`; `{site}` a `Slot::Host`. `<Name>` is the
  agent's display name as `Outside`, as today. Every other word is
  fixed.
- The ended line is a `Block::State` drawn by the gateway; the
  stream's line (`#result`) stays empty on an ended card.
- No address is on any card. No button is a link.
- Every state fits one phone screen (the committed mobile pictures are
  at most 600 points high).

## Buttons (`POST /c/core/live/<grant>/act`, `{secret, action}`)

| Action | From | Does | Answers |
| --- | --- | --- | --- |
| `open` | a small card's grant, session live | issues the larger window's control grant (unchanged) | `{"control": {"address"}}` |
| `stop` | a small card's grant | audits, ends the session as `stopped` (control handed back, last picture taken, page closed) | the ended card (`html`) |
| `again` | a small card's grant, session ended with an address | starts it again as the person's (R9) | `{"replace": {"address"}}`: the same session's card under a new grant |

Refusals, in the gateway's words: `open` on an ended session, 404
"This session has ended."; `again` while the page is in use, 409 "Your
agent's browser is in use right now."; `again` where the address is
refused, 409 with the feature's words; `again` with no address kept,
400 "This card has no such button."; any action from a control grant,
400 as today.

A second `stop`, or a `stop` on an ended session, changes nothing and
answers the ended card.

## The socket (`GET /c/core/live/<grant>/ws`, first message `{secret}`)

To the window, in order:

| Session | Messages |
| --- | --- |
| live | `name`; the first picture (binary); `place` (control grant only); `status` every 2 s and after each of the person's acts; pictures and marks as they come: unchanged |
| ends while the window is open | the kept picture (binary), if one was kept; `{"type":"ended"}`; the socket closes |
| already ended | `name`; the kept picture (binary), if any; `{"type":"ended"}`; the socket closes |
| its container has no page | the session is ended as `lost`, then as "ends while the window is open" |

From the larger window (a control grant) only: `take`, `give`, the
input messages (unchanged), and `{"type":"stop"}`, which does what the
card's `stop` does.

The small card's script, on `ended`: asks for the card again and puts
the picture it holds into the new frame; writes nothing over the
card's own line when the socket then closes. The larger window, on
`ended`: shows "This session has ended", takes no more input.

## What the agent is told (the gateway's fixed words)

- Its call after the person stopped the session, same run: refused
  (409), "Your owner stopped this browser session; they can start it
  again from its card."
- The first call of a run that starts a session: as today ("A live
  view of this session is shown in the chat."), once a session.
- Nothing when a session ends by itself, and never what the person
  did, saw or typed.
