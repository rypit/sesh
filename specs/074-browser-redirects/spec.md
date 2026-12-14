# Spec: A page goes only where the person let the agent go

- **Feature**: 074-browser-redirects
- **Date**: 2026-12-14
- **Scan**: the VulnHunter baseline of main at 778d69a (2026-12-13):
  redirects and windows skip the new-site ask (High), a read's
  redirects (High), sends open after a takeover (Medium), frames and
  workers outside the held sends (Medium, unconfirmed)
- **Decision**: ADR 0072
- **Builds on**: specs/055, specs/056, specs/058, specs/072

## Why

- **Redirects and windows.** The browser asks once a site, a chat
  (specs/055): `browser.open` and `browser.read` ask before a site not
  yet opened in this chat, and a link to one isn't clicked. But only the
  address the agent named was checked. A page that redirects (HTTP 3xx),
  refreshes (`<meta http-equiv=refresh>`) or moves itself by script went
  on to any public site, sending it the whole address, with the agent's
  sign-ins there, and nobody was asked. A window the page opened
  (`window.open`, `target=_blank`) loaded its address before the gateway
  closed it, and the gateway then opened that address in the one page
  with no ask.
- **A read's redirects.** `browser.read`'s fresh context bypasses the
  proxy for nothing (specs/072 FR-008), so a redirect to loopback is
  refused by the egress port: that part is closed. But a redirect to
  another public site went on without the ask, and the address the read
  ended at was never checked.
- **After a takeover.** The person's input lets the page send anywhere
  for 30 seconds (specs/056). Handing back didn't end that: for up to 30
  seconds the agent's page sent with nobody asked, and where it went was
  kept as the person's.
- **Frames and workers.** The held sends of specs/056 pause the page's
  requests through CDP `Fetch` on the page's own session. A cross-site
  frame (its own process), a worker and a service worker are targets of
  their own, and their requests weren't paused: a service worker could
  send anywhere public with nobody asked.

## What the person sees

1. Nothing new on a card. A page that tries to go to a site not opened
   in this chat is stopped there; the agent is told the address, and
   opening it is `browser.open`'s ask, with Always allow, as ever.
2. When they hand the browser back, the page sends nothing more without
   asking.

## Requirements

- FR-001 The agent's page goes to a new document in its main frame only
  on a site opened in this chat (or a subdomain of one), not one the
  person was on while they drove (specs/058), unless the page may send
  there now: the person drives (their input in a takeover), or an
  approved submit or login sends there. Any other navigation, whatever
  started it (a redirect, a refresh, a script, a window re-opened), is
  failed before it leaves the browser, and its address is kept.
- FR-002 Each browser call's reply names the addresses stopped since the
  last (`stopped`), with words saying `browser.open` asks first. An
  address longer than `browser.open` takes is named by its site only.
  `browser.open` whose own address is stopped on the way to the home
  network or a non-web address is refused in the words of that address,
  as before.
- FR-003 `browser.open` notes the site opened in this chat, and clears
  the person's hold on it (specs/058), before it navigates, so the
  address it asked about is the one let through.
- FR-004 A window the page opens is attached to before it loads (CDP
  auto-attach, waiting for the debugger): its first request is failed,
  the window closed, and its address opened in the one page only if
  FR-001 lets it; otherwise it is kept as stopped. A window of a read's
  page is closed and opened nowhere.
- FR-005 `browser.read` stops a document in its main frame on a site
  not opened in this chat (or the one it was asked to read), as FR-001;
  the address it ends at must pass the browser's address check. A read
  stopped names the address and returns no page.
- FR-006 When the person hands the browser back (their button, their
  window closing, or the takeover's time running out), the session's
  feature is told before the agent's calls go on (`Screen::handed_back`);
  the browser ends the person's window for sends then.
- FR-007 Every frame in its own process, every worker of the page, and
  every service or shared worker is attached to as it starts: its
  requests are paused as the page's are, and one that sends is held
  with the page's sends (specs/056) until the person says.

## Out of scope

- Standing rules in the stop: a site with Always allow that wasn't opened
  in this chat is stopped too; `browser.open` then goes without asking.
  Reading the person's rules in the browser feature would need a core
  seam the kernel doesn't offer a feature.
- What a frame loads: a frame is part of the page it is on, as its
  images are; only the page's own address is asked about.
