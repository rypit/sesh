# 0039. A missing secret is asked for on a card in the chat, and a login is typed in it

- **Status**: Accepted
- **Date**: 2026-12-03
- **Feature**: specs/033-credential-cards
- **Supersedes / Amends**: ADR 0030 (a login was typed only on the gateway's own page in a new tab, never in a frame: that part is reversed); rests on ADR 0037 (frames in the chat)
- **Amended by**: ADR 0041 (decision 10: `browser.logins()` returns the sites' host names, never a login; the credential, Google and logins cards are built from the one card model in `pages/card/`); ADR 0042 (decision 1: the Google card and the relay's "Connect Google" line are removed); ADR 0043 (decisions 11, 19, 20: a missing login is an asking effect whose answer starts a run in that chat, and `browser.logins()` works in any run, its card riding on the posted result)

## Context

When an agent needed a secret that wasn't stored, the person in the
chat could do nothing. The reply said it was missing and the operator
ran a command that printed a one-time link. Only a long task showed a
card, and that card opened a form in another tab.

ADR 0030 kept the login out of any frame because a frame shows no
address bar, and at the time Open WebUI could show frames from
anywhere: a page an agent wrote could have imitated sesh's form.
Since ADR 0037 the chat shows no frame but the gateway's, a previewed
page can send nothing out, and the gateway's framed pages can be
framed only by this install's Open WebUI.

## Decision

1. **Only the gateway puts up a card.** A call refused for a missing
   secret during the owner's chat turn notes a card for that turn
   (`relay::turns`), and the relay adds it to the reply as an embed. At
   most three a reply, one for each missing thing. No reply text, tool
   result or agent-written content can add one, and the agent is told
   only that its owner is being asked, never the card's address. In a
   scheduled run nobody is there, so there is no card.
2. **A website login is typed in the card.** The card
   (`/credential-card/{id}`, `pages/credential_card.rs`) is the face of
   the same one-time form the operator's command makes: fifteen
   minutes, one use, its secret in the address fragment, no cookie.
   What is typed goes from the card to the gateway and into the secret
   store through the one handler every form uses (`approve::fill`),
   which now writes the audit row before it stores anything. Nothing
   typed is in a reply, a log, the audit log or a notification, and
   the card never shows a stored value.
3. **Every word on a card is the gateway's**, except the site's host
   name, which is validated, escaped and set apart. A long task's
   title is an agent's text, so the task's card doesn't show it.
4. **A site that didn't take the stored login** gets the same card,
   worded "Replace your login". Whether a card says so is the
   gateway's (`browser.refused_forms`), never the card's request.
5. **A long task's card shows the form itself.** `/task-login/{grant}/{task}`
   still carries only the person's page grant; with it the card asks
   for a form for the task's own site and can cancel the task.
6. **Google is connected from a link in the reply, with a card
   beside it.** A tab or window opened from a card inherits Open
   WebUI's sandbox (no `allow-popups-to-escape-sandbox`), and Google's
   sign-in doesn't work in an opaque origin. So for a missing Google
   connection the relay writes the gateway's own line into the reply,
   "Connect Google", an ordinary link to the one-time consent link,
   which opens a normal tab. The card (`/google-card/{id}`) types and
   opens nothing: it says how things stand and offers "Not now". The
   link is then in the chat's history, so the relay removes every
   consent link from the messages an agent is sent
   (`relay::strip_consent_links`): an agent with a browser must never
   be able to open one and connect an account of its choosing.
7. **A key the whole install shares is the operator's.** When Google's
   app id and secret aren't stored, the card says so and names the
   command; a person in the chat can't set a key that everyone's
   agents use.
8. **The agent carries on by itself.** The reply to the script whose
   call was refused waits for the card, with the same limit and in the
   same place as a gated call's wait for an approval (ADR 0028,
   `approval_wait_secs`). It then carries `cards`: for each, the
   gateway's own name for what was missing and whether the person
   provided it, declined, or hasn't answered. The relay sends a new
   card to the chat at once, so it is there while the reply waits. The
   call itself is never held: a script has a short deadline.
9. **A card can be declined.** "Not now" ends the card, stores and
   removes nothing, and is audited first; the waiting agent is told to
   carry on without and not to ask again in that reply. A long task's
   card offers "Cancel the task" in its place.
10. **A person sees and forgets what sesh keeps for them.** `site_logins`
    (schema 10) records which sites have a stored login: a host name,
    when and by whom, never a login. `browser.logins()` works only in
    the owner's chat turn, returns nothing about them, and has the
    gateway add the "Your logins" card (`/logins-card/{grant}`, a
    one-hour grant bound to that person and page). Forget and
    Disconnect take a second tap, are audited first and delete from
    the secret store; a site outside the person's own list is refused.
    A refused login's card offers "Forget it" too.
11. **Who may frame a card** is said in one place, `pages::framed_page`
   (ADR 0037).

## Consequences

- A person gives their agent a login without leaving the chat or
  asking the operator.
- A secret is now typed inside Open WebUI's page. A person can't check
  a frame's address; they rely on the chat showing only sesh's frames.
  If ADR 0037's rules were loosened, this decision would have to be
  taken back with them. `sesh doctor`'s `webui-features` checks those
  rules.
- A script running in Open WebUI's own page could draw over a card.
  Open WebUI's policy allows no script but its own, and its ways to
  run others are pinned off (`webui::PINS`).
- The operator's commands stay: `sesh browser login`, `sesh google
  connect`, `sesh credential request`.

## Alternatives considered

- **Keep the new tab.** Safer against a compromised chat page, and the
  person can read the address. Rejected by the person who runs this
  install: leaving the chat for every login is the friction this
  feature removes, and ADR 0037 closed the way an agent could imitate
  the form.
- **Let anyone in the chat set an install-wide key.** Simpler for a
  one-person install. Rejected: any chat account could replace a key
  all agents use.
- **Let the agent ask for a card** with a connector method. Rejected:
  a card would then appear when an agent chose, with a site it chose,
  which is what a phishing prompt wants.
