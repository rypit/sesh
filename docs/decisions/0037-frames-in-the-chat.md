# 0037. The chat shows only sesh's frames, and only the chat shows them; a person's memories are a card there

- **Status**: Accepted; amended by 0117
- **Date**: 2026-12-03
- **Feature**: specs/031-memory-cards
- **Supersedes / Amends**: ADR 0025 (Open WebUI's content policy: item 5 is replaced by the policy here); ADR 0031 (the note under a reply opens the card in its place, and its grant lasts an hour)
- **Amended by**: ADR 0041 (decision 7: `memory.show()` returns a summary of the memories the card shows; the memory card and note are built from the one card model in `pages/card/` and follow Open WebUI's theme; who may frame a card is unchanged); ADR 0043 (decisions 11, 20: `memory.show()` works in any run, and its card is an effect the core delivers, not the relay's `memory_embed`)

## Context

sesh puts pages of its own in frames inside an Open WebUI chat: the
approval card, the live browser window, the note under a reply, a
task's login card and the schedules frame. specs/031 adds one with
buttons that change what an agent remembers. Before that, two ways for
something sesh doesn't host to show up, or act, in a chat were found on
a running stack and are closed here.

1. **Open WebUI's policy allowed frames from Open WebUI itself**
   (`frame-src 'self' …`). A reply's text can hold an `<iframe>` whose
   address is one of the person's own files in Open WebUI, and a file
   can be HTML that a model wrote. That frame was drawn.
2. **A previewed page could send things out.** Open WebUI previews
   HTML (a reply's code block, the Artifacts panel, a file) in a
   sandboxed frame with scripts on. The policy said nothing about a
   script's requests, so a previewed page could fetch any address,
   carrying whatever text it was written with.
3. **sesh's framed pages named no framer.** A page meant for a frame
   sent no `frame-ancestors`, so any site could frame it. Its secret is
   in the address fragment, which a framing site would have to know
   already, so this was a second line that was missing, not a hole.

## Decision

1. **Frames come from the gateway's approvals address only.** Open
   WebUI's policy is
   `img-src 'self' data: blob:; media-src 'self' data: blob:;
   frame-src <approvals origin> blob:; connect-src 'self' data: blob:;
   form-action 'self'; object-src 'none'`
   (`webui::content_security_policy`). `'self'` is gone from
   `frame-src`: a frame to one of Open WebUI's own addresses is
   refused. `blob:` stays for Open WebUI's own file preview, which has
   an empty sandbox (no scripts).
2. **A page's script reaches only Open WebUI.** `connect-src 'self'`
   and `form-action 'self'` are in that policy, and Open WebUI's
   previews, which are `srcdoc` frames, get a policy of their own
   through its `IFRAME_CSP` setting (`webui::IFRAME_POLICY`):
   `default-src 'none'`, inline script and style, images, media and
   fonts from `data:` and `blob:` only, and no request, frame, form or
   base address. A previewed page still runs and draws; it can send
   nothing. `IFRAME_CSP` is pinned in `deploy/compose.yaml`.
3. **Every page on the approvals listener says who may frame it,** in
   one place (`pages::who_may_frame`). A page made for a frame
   (`pages::framed_page`: the card, the note, the schedules frame, the
   task's login card, the live window) names the install's Open WebUI
   addresses in `frame-ancestors` and nothing else. Every other page
   sends `frame-ancestors 'none'` and `X-Frame-Options: DENY`.
4. **Open WebUI's addresses are a setting the operator owns.**
   `[gateway] webui_origins` in `sesh.toml`. Left out, `sesh up` uses
   the host of `approvals_base_url`, on Open WebUI's port and with no
   port; on one machine, both loopback names. Each is checked to be an
   origin and nothing more. With none, nothing may frame any page.
5. **`sesh doctor` checks both policies** (`webui-features`): the
   header on Open WebUI's pages and the previews' policy in its running
   configuration.

### The card (part 2)

6. **A person's memories are a card in the chat, served by the
   gateway.** `/memory-card/{grant}` is the memories page made for a
   frame. It is opened by a page grant bound to that person and to the
   memories page, lasting an hour (`pages::CARD_SECS`), with its secret
   in the address fragment. It uses no cookie and no stored state, it
   tells the chat its height and acts on nothing the chat sends. Open
   WebUI's own memory feature stays pinned off: it records neither an
   agent nor a history, and using it would give the gateway a wider key.
7. **Only the gateway adds the card.** `memory.show()` is a read that
   returns nothing about the memories; it works only in the owner's
   chat turn, and the relay adds the frame when the reply ends
   (`relay::memory_embed`). The note under a reply in which memories
   changed puts the card in its own place when its link is used.
8. **The person edits, forgets and marks the profile on the card.** An
   edit keeps the store's limits and its duplicate rule. Each change is
   audited first, as the person's, with the memory's id and never its
   text; with the audit log down nothing changes. Forgetting takes a
   second tap, because a sandboxed frame can't ask with a dialog;
   forgetting everything stays on the page of its own.
9. **Who changed a memory is kept beside it, never in it.**
   `memory_changes` (schema 9) holds one row per change: the kind, the
   agent's id or none for the person or the operator, when, and where (a
   chat, a scheduled run by name, a task by title, the card, the
   operator). The gateway derives all of it; no argument says it. It
   holds no text of the memory, before or after, keeps the newest fifty
   per memory, and goes when its memory does. Nothing of it reaches a
   model: recall, the profile and the block before a turn carry the text
   alone.

## Alternatives

- **Turn Open WebUI's HTML previews off.** There is no switch for it,
  and people use them. Rejected for a policy that lets a preview draw
  and stops it sending.
- **Strip `<iframe>` from a reply's text in the relay.** Misses the
  plain model, which has no relay, and markup split across chunks, as
  ADR 0025 found for images. Rejected for the browser's own rule.
- **Keep `frame-src 'self'` and trust Open WebUI's file routes.** A
  file's content is whatever was uploaded or written. Rejected.
- **Keep earlier versions of a memory's text in its history.** sesh
  would then hold on to what a person corrected or removed. Rejected:
  the history says that a memory changed and who changed it.
- **Write who changed a memory into its text** ("max: lives in
  Tromsø"). It would reach the model on every turn and could be forged
  by whoever writes the text. Rejected.
- **Use Open WebUI's memory screen.** See item 6. Rejected.
- **`frame-ancestors` from the request's `Referer` or `Origin`.** A
  framing site chooses those. Rejected for a setting.

## Consequences

- An install whose people open Open WebUI at an address `sesh up`
  can't guess (another host name than the approval links use) must
  list it in `webui_origins`, or sesh's cards show as empty frames.
  The README says so.
- A previewed page that loads a script, a style sheet, a font or an
  image from the web no longer does. That is the point; a chart drawn
  with a library from a CDN shows nothing until the library is inline.
- A memory from before schema 9 has no history; the card shows whose
  agent saved it and the day it last changed.
- A note in an old chat stops opening the card after an hour. The
  person asks their agent to show their memories again.
- A new framed page is added to `pages::framed_page`; its test names
  each one.
- The policy rests on Open WebUI honouring `IFRAME_CSP` for every
  preview. `webui/switches.txt` lists it among what is re-checked on
  every upgrade.
