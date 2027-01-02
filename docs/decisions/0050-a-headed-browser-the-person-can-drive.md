# 0050. A headed browser, real controls for the person, and a pointer drawn by the live view

- **Status**: Proposed; amended by 0072, 0077 (d3: only a control grant takes over), 0119 (d6: the small card may show an ended session's site as a checked host name)
- **Date**: 2026-12-12
- **Feature**: specs/049-headed-browser-live-controls
- **Supersedes / Amends**: ADR 0013 d1 (the container also runs a virtual display, and Chromium runs headed on it); ADR 0014 d4 (what input the larger window passes on, and what the gateway sends beside the pictures); ADR 0043 d12, d13 (the session model's inputs and marks; what the person's input is audited as)

## Context

The agent's browser was a headless Chromium. In a takeover the larger
window passed on one left click, the wheel, typed and pasted text and
thirteen keys. A person who took over could not go to an address, go
back, hover, drag, select or right-click, and nobody watching could
see where anything was clicked.

A real install met all three at once: a shop refused the agent's
browser, and the takeover that should have let the person carry on
gave them nothing to carry on with.

## Decision

1. **Chromium runs headed, on a virtual display in its own
   container.** The image gains Xvfb; `sesh-browser-display` starts
   it and then Chromium on it. No `--headless` flag is given anywhere.
   - The display is the container's alone: no TCP listener, no
     abstract socket (which a shared network namespace would share),
     only its socket in the container's own `/tmp`.
   - The container's protections are unchanged: the same seccomp
     profile, no capability, read-only root, Chromium's sandbox on,
     one network. Xvfb needed nothing more (checked on the image with
     the install's protections).
   - No window manager. The gateway sizes the window around a page of
     1280 by 800 (`Browser.setWindowBounds`, measured, since the
     browser's own bars take what they take) and brings the page to
     the front (`Page.bringToFront`), which gives it the focus. A
     window manager would be one more program doing only that.
   - Xvfb has no row in `MINIMUM_VERSIONS`: it reads nothing
     untrusted but what Chromium, already the untrusted party in that
     container, draws on it, as the same user with the same reach.
2. **This is not a disguise, and sesh adds none.** The point is an
   ordinary browser: a window, a focus, the browser's own behaviour.
   sesh changes no user agent, patches no `navigator.webdriver`, adds
   no script to a page to hide anything, and uses no fingerprint or
   proxy trick. The browser is still driven over CDP and says so
   where Chromium says so. A site may accept a headed browser where
   it refused a headless one, or may refuse both: a shop's bot
   protection is the shop's to decide, and sesh does not try to get
   round it. When a site refuses the agent, the answer is the person,
   who can now take over and do it themselves.
3. **Headed, a page can open windows and dialogs nobody sees. It gets
   neither.** The live view shows the one page the agent drives.
   - A new window (a `target=_blank` link, `window.open`, a click
     with a modifier) is closed, and its address opened in the one
     page if `sites::check_url` lets it. Left open, it would hide the
     agent's page and stop its pictures.
   - A page's own dialog (alert, confirm, prompt) is dismissed at
     once: answered "no". The picture cannot show it, so nobody could
     answer it, and "no" changes nothing. "Leave this page?" is
     accepted, so a navigation is never held by a page.
   - The browser's own menus and a `select`'s list are the browser's
     windows and are not in the picture. A right-click still reaches
     the page (a site's own menu works); a `select` is changed with
     the keys.
4. **The session model's inputs grow, as a fixed set** (`Input` in
   `core/sessions.rs`): a move, a press and a release (left or right,
   with its click count), the wheel in both directions, text, a
   special key, an editing command, back, forward, reload, and an
   address. A press, a release and a key carry modifiers: Shift, Alt
   and the command key (Ctrl, or ⌘ on a Mac: one modifier, which the
   browser's seam sends as Ctrl).
   - Editing commands are a closed list (select all, copy, cut, undo,
     redo), never "any key with Ctrl": no chord the browser itself
     would act on is sent.
   - The rules of a takeover are unchanged: input only from the
     larger window, only while its grant is in control; control
     returns on hand-back, the window's close or `takeover_max`.
   - The core names no feature. `Screen::input` now answers: a
     refusal is the feature's `Words`, which the core passes to the
     window that asked.
5. **Where the person goes is checked as where the agent goes.** An
   address from the bar passes `sites::check_url` before the browser
   sees it (http and https only, no credentials, no home-network
   address); one without a scheme is taken as https. Back and forward
   check the entry they go to. Every request the page then makes
   leaves through the egress port, which refuses the home network for
   the person's navigation exactly as for the agent's. The bar
   searches nothing: text that is no address is refused, since a
   search would send what was typed to an engine nobody chose.
6. **The live view draws a pointer, from numbers the gateway sends.**
   A screen's `Watching` carries marks beside its pictures: a point
   (a fraction of the picture, and whether it was a click) and the
   session's address. The browser's seam sends the point of each of
   the agent's clicks and of each field it types in or fills, and of
   the person's pointer while they are in control. The live view
   (the card's stream and the larger window) draws a pointer there
   and rings a click.
   - The pointer's few rules are the live view's own sheet
     (`core/cards/model/live.css`), carried only by the live view's
     shell, its larger window and its stills, as the live view alone
     has a script of its own. The cards' shared sheet stays within
     its size.
   - Nothing is put in the page: a pointer in the page could be seen,
     moved or hidden by the site, and would change the page the agent
     reads. The only script evaluated in a page is still `page.js`,
     which now also says where a field it focuses is, and still
     returns no field's value.
   - The address is outside text: bounded, without control
     characters, written by the window only as a field's value. Only
     the larger window is sent it.
7. **The person's input is audited as counts by kind, as before, with
   two more kinds.** `live.input` holds `click`, `scroll`, `text`,
   `key`, `edit`, `go` (back, forward, reload or an address) and
   `refused` (an address or entry that was refused). Never an
   address, a key, a text or a point. An address is typed text: it
   can hold a search, a token or a name, and the rule of the live
   view is that the person's input is counted, never kept. What can
   be reached is bounded by the check and the egress port, not by the
   log. Pointer movement is not counted.
8. **The person's clipboard is read only by their own paste, and
   written by nothing.** A paste types their clipboard's text into
   the page, as before. Copy and cut act on the browser's own
   clipboard. Bringing a selection out to the person would need the
   gateway to read what is selected in a page, which can be a field's
   value; `page.js` returns none, and that stays so.
9. **Logins.** The rules for the agent are unchanged: it never sees a
   password, `browser.login` fills the person's stored login on its
   own site only, and the first login to a site asks.
   - With real controls the person can type into any field,
     passwords included. That typing is theirs, in their own window:
     it goes to the page and nowhere else. The gateway does not
     store it, the audit log counts it as text, and a snapshot never
     shows a field's value, so the agent cannot read it back.
   - A login the person makes in a takeover leaves the agent's
     browser signed in at that site. That is the person's act and
     needs no card: they did it themselves. It is not recorded as a
     stored login (`browser.logins` doesn't list it), makes no
     standing rule, and `browser.login` still asks the first time.
     The window says so: what they sign in to stays signed in for
     the agent.
   - The address bar is what makes this safe to do: before, a person
     asked to "take over and sign in" could not see where they were.
     An agent led astray can still take its browser to a lookalike
     page and ask; the person now reads the address first.

## Alternatives

- **A remote desktop (VNC) of the whole display**, which would show
  the browser's own bars, menus and dialogs. It adds a server and a
  protocol to the container and a second seam to the gateway, and
  gives the person the browser's own address bar, which no check of
  the gateway's stands in front of. Rejected.
- **Disguising the headless browser** (a changed user agent, patched
  properties, a stealth extension). It is a pretence, breaks with
  each Chromium release, and is not what a household's agent should
  do to a shop. Rejected.
- **A pointer drawn in the page** by a script. The site could see it
  or interfere, and the agent would read a changed page. Rejected.
- **A window manager** in the container. Only needed for focus and
  size, which CDP gives. Rejected.
- **Auditing each address the person opens.** It would keep what they
  typed. Rejected for the count.
- **A search from the address bar.** Rejected (decision 5).
- **Copy out to the person's clipboard.** Rejected for now (decision
  8).

## Consequences

- **Threat model**: unchanged at the container's edge. A page that
  takes over Chromium reaches what it reached: the CDP client, the
  egress port, its profile, and now a display with nothing else on
  it.
- **What a person's input can do to a session grows**: they can take
  the agent's browser anywhere public and sign in anywhere. Both were
  possible before only through the agent. The agent is told only that
  they took over.
- **The image is larger** (Xvfb and its fonts' libraries), and a
  running browser holds a little more memory for the display.
- **The page is exactly 1280 by 800**, sized by the gateway rather
  than by a flag.
- **Not everything a keyboard can do arrives.** A character composed
  with a dead key or an input method is not a key the window sees; it
  can be pasted. This was so before and is unchanged.
- **A page's dialogs are never shown.** A site that asks "are you
  sure?" with `confirm` gets "no". Sites that draw their own dialogs
  in the page are unaffected.
