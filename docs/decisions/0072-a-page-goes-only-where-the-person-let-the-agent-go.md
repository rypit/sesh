# 0072. A page goes only where the person let the agent go

- **Status**: Proposed
- **Date**: 2026-12-14
- **Feature**: specs/074-browser-redirects
- **Supersedes / Amends**: ADR 0053 (the ask once a site, a chat, holds for every address the page goes to), ADR 0054 (frames and workers are held too; handing back ends the person's window), ADR 0050 d3 (a window is caught before it loads); builds on ADR 0056 and ADR 0070

## Context

A scan of main (VulnHunter, 2026-12-13) found four gaps around the
agent's browser. Only the address the agent named was asked about: a
redirect, a refresh or a script took the page to any public site, and a
window the page opened loaded before the gateway closed it and was then
opened in the one page with no ask. A read's redirect went to a new site
the same way, and where it ended was never checked (its way to loopback
was closed by ADR 0070 d5). Handing the browser back left the page free
to send for up to 30 seconds. And `Fetch` on the page's session didn't
pause what a frame in its own process, a worker or a service worker
sent.

## Decision

1. The page's main frame goes to a new document only on a site opened in
   the agent's chat (or its subdomain) that the person wasn't on (ADR
   0056), or where the page may send now: the person drives, or an
   approved submit or login sends there. Every agent call gives the page
   those sites. Any other document is failed at `Fetch`'s request stage,
   which a redirect passes again, so nothing reaches its site, and the
   address is kept.
2. Each reply names the addresses stopped since the last (`stopped`), so
   the agent can open one with `browser.open`, which asks as ever, with
   Always allow. The gateway can't put an ask in the middle of a call:
   the stop, then the agent's `browser.open`, is the ask. `browser.open`
   notes its site, and clears the person's hold on it, before it goes, so
   the address asked about is the one let through.
3. The browser and the page auto-attach to every target as it starts,
   waiting for the debugger. A window is caught before it loads: its
   first document is failed, the window closed, and its address opened
   in the one page only by rule 1. A frame, a worker and a service or
   shared worker get `Fetch` on their own session before they run, and
   their requests pass the held sends (ADR 0054); each held request is
   answered on the session it was paused on.
4. `browser.read`'s page goes only to the sites of rule 1 and the one it
   was asked to read; a read stopped returns the address and no page.
   Where the read ended, as the browser process has it, must pass the
   address check.
5. The core tells a session's screen when the person hands it back
   (`Screen::handed_back`), before the agent's calls go on: their
   button, their window closing, or the takeover's time running out.
   The browser ends the person's window for sends then, and again when an
   agent call starts; an approved submit's window is the agent's and
   stays.

## Consequences

- A site's sign-in that hops to another site (single sign-on, a payment
  page) stops at each new site; the agent opens it, and the person is
  asked once a site, a chat.
- A site with Always allow that this chat hasn't opened is stopped too,
  then opened without an ask: reading the person's rules in the feature
  would need a seam the core doesn't give one.
- A takeover's own page that moves by itself more than 30 seconds after
  the person's last input is stopped, as the agent's would be.
- The auto-attach, a window's pause before it loads and a service
  worker's sends being held are proven only by the real-Chromium test in
  CI's stack matrix.
