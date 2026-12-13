# Spec: The browser holds what a page sends until the person says yes

- **Feature**: 056-browser-holds-sends
- **Date**: 2026-12-13
- **Threat model**: finding F1 (browser group 1)
- **Decision**: ADR 0054
- **Builds on**: specs/055 (the browser asks before a new site)

## Why

Only a native submit button asked. A script button, a setting that saves
itself as the agent types, or a beacon sent anything anywhere with nobody
asked: a deleted account, a changed setting, or what the agent knows
posted to another host. And the agent's clicks went to a point on the
page with no check of what was there, so an overlay or a frame could take
a click meant for something else.

## What the person sees

1. When the agent's click or typing makes the page send something (any
   request that isn't GET, HEAD or OPTIONS), nothing goes. The agent is
   told what was held and where it would go.
2. If the agent wants it sent, it calls `browser.send`, and the person is
   asked **"Let the page send this?"** with the site and **Sends to**.
   Yes lets just those requests to that host go; Always allow is a rule
   for that site and host.
3. If the agent moves on instead, what was held is dropped: the page sees
   a network error and nothing is sent.
4. An approved submit or login lets the page send to its own host while
   it runs; anything else the page sends then is held.
5. In a takeover, the person's own input lets the page send for 30
   seconds after each input.
6. A click is made only where nothing covers the element; otherwise the
   agent is told something covers it, and nothing is clicked.

## Requirements

- FR-001 Every request from the agent's page pauses at its start; one
  with a method other than GET, HEAD or OPTIONS goes on only while the
  page may send to its host, and is otherwise held.
- FR-002 A reply to any page call lists the held sends (method and host)
  with a note on `browser.send`.
- FR-003 `browser.send {site, sends_to}` is refused before anyone is
  asked unless the page is on that site and holds a send to that host;
  it always asks; on yes it lets those go.
- FR-004 Any other page call first fails the held sends the agent was
  already told of.
- FR-005 `browser.submit` and `browser.login` open sends to their own host
  for their run only.
- FR-006 The person's takeover input opens sends anywhere for 30 seconds.
- FR-007 `target` reports `covered` when the element at the click point
  is not the element (or inside it, or its label); a covered element is
  never clicked.

## Out of scope

- WebSockets: the Fetch domain doesn't see their messages. The egress
  port still refuses the home network, and opening a new site asks
  (specs/055).
- A GET that carries data in its address to a site already opened in
  the chat.
- The values a held send carries, on the card.
