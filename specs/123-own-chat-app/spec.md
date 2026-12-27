# Feature Specification: sesh's own chat app in place of Open WebUI

**Feature Branch**: `claude/project-thread-akfq22`

**Created**: 2026-12-27

**Status**: Draft

**Input**: The owner, in his main chat, 2026-12-26 10:42 PM ET: "We're
going to scrap open webui", after setting sesh up on his Mac ran into
the ten-minute wait before a new Open WebUI account is linked and Open
WebUI's confirm window on every card press. Asked what people will chat
with sesh through instead (10:46 PM ET): "Our own frontend".

His seven choices, in the task's thread, 10:58 PM ET: "1 ok, 2, its own
container, 3 both and 1 time link is ok, 4 iframes, 5 gateway reading
folder, 6 web app, 7 after". In the order he was asked:

1. Plain HTML and a little script, with no build step.
2. The chat app runs in its own container.
3. A person signs in with a passkey or a password, both offered; their
   first sign-in comes from a one-time link that `sesh user add` gives.
4. Cards stay the gateway's own pages, shown in frames.
5. The gateway keeps each conversation, reading it from the person's
   folder; the page does not send the chat's history.
6. An installable web app first; a phone app of its own is not in
   scope.
7. Voice comes after this.

Then, on the mockups (`/mnt/project-files/frontend-mockups/`, five
screens on a phone and a computer, light and dark):

- 11:01 PM ET: "Before we start the spec, I'd like to review some
  mockups, both mobile and desktop views, the frontend needs to be
  "responsive" and have media queries for these surfaces."
- 11:11 PM ET: "I want iPhone like indicators when the agent is
  responding, and if thinking is enabled, I'd like to be able to see a
  thinking indicator that can be expanded to see the agent thinking as
  that is streamed"
- 11:16 PM ET: "And dragging the chat window to the left should reveal
  timestamps on the right, like iMessage. All times displayed by sesh
  should follow the browsers time zone"
- 11:19 PM ET: "Seshs server times should always be utc", then, 11:21
  PM ET: "Actually nvm. We can keep time zones in all our timestamps in
  sesh. Setting a zone isn't important then in the toml file, right?"
  He was told yes: each time keeps the zone it was made in, a schedule
  keeps the zone it was set in, and work with no page open takes the
  zone the person's browser last gave.
- 11:22 PM ET: "No, that's it, thank you!"
- 11:25 PM ET: "Can we use port 31337 for chat?" (the chat app's port on
  the host, in place of Open WebUI's 3000; nothing in sesh uses it).
- 11:38 PM ET, asked how phones should reach the app over https so
  passkeys work: "Defer passkeys for now"; then, asked whether a phone
  on the Wi-Fi may sign in over plain http, 11:41 PM ET: "Yes https
  required, also re-include passkeys" (see Clarifications).

His standing rules for cards hold here too: "Keep a dister rams
philosophy" (Dieter Rams: plain, no image backgrounds, icons allowed);
"Cards need to fit on a single mobile screen"; built cards match the
mockups he saw.

What happens today, on main: Open WebUI is the chat. It keeps its own
accounts, its own database and its own copy of every chat, and sends the
chat's whole history with each message to the gateway's chat relay,
which knows the person only from Open WebUI's signed header. `sesh up`
signs in as Open WebUI's admin to link each sesh user to an account by
email, waits up to ten minutes between such syncs, and issues each
person an Open WebUI key so a background run can post into their chat.
A card press hands words to Open WebUI, which asks the person to
confirm and sends them into the chat; only then does the answer count
(ADR 0068, ADR 0077). A file is uploaded to Open WebUI and then copied
into sesh's own store. Since spec 122 sesh already keeps every chat's
words in the person's folder. Times are written in the one zone named
in `sesh.toml` (`[gateway] time_zone`, UTC when unset).

What this spec holds: sesh's own chat app, a set of plain pages served
from a container of its own, through which each person signs in and
chats with their agents; the gateway as the only keeper of who is
signed in, of each conversation and of every answer to a card; Open
WebUI, its database, its cache, its keys and its admin account gone
from the stack; and every time kept with its own zone, shown in the
browser's.

## Clarifications

### Session 2026-12-27

- Q: How should phones reach sesh's chat app over https, since passkeys
  only work over https at a real address? → A: "Defer passkeys for now"
  (the owner, 11:38 PM ET), taken back two questions later (below).
- Q: Should a phone on the Wi-Fi be able to sign in over plain http? →
  A: "Yes https required, also re-include passkeys" (the owner, 11:41
  PM ET). Every sign-in, by passkey or password, goes over https, or
  over the host's own loopback address; a phone reaches the app through
  an https name the operator puts in front, as `tailscale serve` already
  does for cards on port 7002 (the README shows how). Passkeys are back
  in scope beside the password, as choice 3 said (FR-008, FR-016).
- Q: Should keeping a zone on every stored time be a spec of its own?
  → A: "Own spec, right after" (the owner, 11:42 PM ET). This spec shows
  every time in the browser's zone, cards included, and adds the swipe;
  spec 124 stores a zone with every time sesh keeps, reads each
  schedule in the zone it was set in, gives work with no page open the
  zone the browser last gave, and drops `[gateway] time_zone` (User
  Story 8, FR-033 to FR-036).
- Q: How long should a sesh sign-in last on a device before it asks
  again? → A: "30 days since last use" (the owner, 11:48 PM ET)
  (FR-013).
- Q: Should the person be able to edit their last message, or ask for a
  new reply, in the first version? → A: "Leave both out for now" (the
  owner, 11:49 PM ET) (FR-020a, Assumptions).
- Q: Should failed sign-ins also be slowed by network address, when
  everyone behind `tailscale serve` reaches the chat app from one
  address? → A: "Drop the address counter" (the owner, 2026-12-27
  12:37 PM ET). Failed sign-ins are slowed per user name only, and a
  passkey's once its owner is known; the limit of four password checks
  at once stays (FR-010, Edge Cases).

The security and UX checklists' review (2026-12-27) found limits the
requirements left as "a set time" and one gap; each is now stated from
the plan's research (R2, R3, R4, R11) with no new choice: the slow-down
after failed sign-ins (FR-010), the first link's 24 hours and where its
token travels (FR-011), the 10 minutes after which a change asks for a
fresh sign-in (FR-014), the page's proof (FR-015), a missing thing and
another's answering alike (FR-017), a one-use answer code (FR-027),
words drawn as text (FR-006), tokens never kept readable (FR-009), the
768-pixel layout width (FR-002) and empty states (Edge Cases).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A person signs in and chats with their agent (Priority: P1)

Sam opens sesh on their phone, at the install's https address. The
sign-in page offers "Sign in with a passkey" first, and a user name and
password below it. Face ID signs them in. The chat opens on their agent's main chat. They type a
question; their message shows at once, the agent's reply streams in
under it, word by word, and a card the reply carries shows under the
words.

**Why this priority**: it is what Open WebUI does today and what every
other story stands on. Without it nobody can talk to sesh.

**Independent Test**: on a stack with one user who has a passkey and a
password: sign in with each in turn; send a message; see the reply
stream and its card; sign out; the chat is no longer reachable from
that browser until a new sign-in.

**Acceptance Scenarios**:

1. **Given** a person with a passkey on this device, **When** they
   press "Sign in with a passkey" and confirm on the device, **Then**
   they are signed in and see their agent's main chat.
2. **Given** a person with a password, **When** they enter their user
   name and password, **Then** they are signed in; **When** either is
   wrong, **Then** the page says only that the sign-in did not work,
   never which part.
3. **Given** a signed-in person, **When** they send a message, **Then**
   their message shows at once, the agent's reply streams in as it is
   written, and each card the reply carries shows under it, in a frame,
   once it arrives.
4. **Given** a person with two agents, **When** they open the agent
   picker, **Then** they see their own agents only and can switch; no
   page shows another person's agent, chat, card or file.
5. **Given** no sign-in, **When** anyone opens any page but sign-in,
   first sign-in or the app's own files, **Then** they get the sign-in
   page and reach nothing else; **When** they call the gateway directly,
   **Then** it refuses before anything else happens.
6. **Given** a signed-in person, **When** they sign out, **Then** that
   browser's sign-in ends at once and the gateway refuses it from then
   on.

---

### User Story 2 - A new person signs in the first time from a one-time link (Priority: P1)

The operator runs `sesh user add ana`. The command prints a link. They
send it to Ana. Ana opens it on her phone: "Welcome, Ana. Choose how
you'll sign in from now on." She makes a passkey with Face ID, or sets a
password, and lands in her chat. The link no longer works.

**Why this priority**: there is no sign-up and no admin account, so
this link is the only way a person gets in. It replaces the Open WebUI
account the operator made by hand and the ten-minute wait before sesh
found it.

**Independent Test**: `sesh user add` a user; open the printed link;
make a passkey (or set a password); chat at once. Open the link again:
refused. Make a second link and leave it past its expiry: refused.

**Acceptance Scenarios**:

1. **Given** a new user, **When** the operator adds them, **Then** the
   command prints a one-time first sign-in link for that user, and
   nothing else gives one but the operator's commands.
2. **Given** the link, **When** the person opens it within its lifetime
   and makes a passkey or sets a password, **Then** they are signed in
   and the link is spent.
3. **Given** a spent, expired or altered link, **When** anyone opens
   it, **Then** the page says the link no longer works and to ask
   whoever runs sesh for a new one, and nothing else happens.
4. **Given** a person who lost every way to sign in, **When** the
   operator asks for a new link for them, **Then** the new link works
   once and every older one stops working; their chats, folder and
   agents are untouched.
5. **Given** a fresh install, **When** the operator runs `sesh up`,
   **Then** the chat app is ready as soon as the stack is: no account to
   create elsewhere, no wait, no sync.

---

### User Story 3 - A press on a card is the answer, with nothing to confirm (Priority: P1)

The agent wants to send a reply from Sam's Gmail. The card shows under
the reply: who it goes to, the words, the file. Sam presses Send. The
mail goes, and the card says it went. There is no second window asking
"are you sure", because Sam is already signed in to the page that
pressed it.

**Why this priority**: the confirm window on every press is one of the
two reasons the owner gave for leaving Open WebUI. The rule behind it
stays: a card's address or a copied chat decides nothing; only the
signed-in owner does.

**Independent Test**: start an ask; press its card's button in the
signed-in page: the answer counts at once, with no other step. Open the
same card's address on its own, in a browser with no sign-in, and
press: nothing is decided. Press in another person's signed-in page:
nothing is decided.

**Acceptance Scenarios**:

1. **Given** an ask's card in the owner's signed-in chat, **When** the
   owner presses one of its buttons, **Then** the answer counts with no
   further step, and the card shows its new state.
2. **Given** the card's address opened outside the signed-in page, or
   inside another person's, **When** anyone presses, **Then** nothing is
   decided and the card says to open it in its owner's chat.
3. **Given** a press, **Then** the agent never sees how it was
   answered but through the ask's own result, as today.
4. **Given** a service's own confirmation (ADR 0077), **When** the owner
   presses allow or don't, **Then** it is answered the same way.
5. **Given** a sign-in that ended while the card was on screen, **When**
   the person presses, **Then** nothing is decided and the page asks
   them to sign in again; the ask still waits.

---

### User Story 4 - The gateway keeps the chats, and the person lists, opens, names and deletes them (Priority: P1)

Sam opens the chat list: their agent's pinned main chat first, then
their other chats by day. They search for "plumber", open last
Monday's chat, rename it "Kitchen tap", and delete an old one. Each
chat's words are the files spec 122 already keeps in Sam's folder; the
page sends only Sam's new message, never the history.

**Why this priority**: without Open WebUI nothing else keeps the chats.
The owner chose that the gateway keeps them, from the person's folder.

**Independent Test**: hold two chats; reload the page on another
device: both are listed, in order, and open with every message and
card. Rename one: the new name shows on both devices. Delete one: it is
gone from the list, and its files leave the person's folder.

**Acceptance Scenarios**:

1. **Given** a person with chats, **When** they open the list, **Then**
   the main chat with each agent is pinned first, and the rest follow
   newest first, grouped by day.
2. **Given** a chat, **When** they open it, **Then** every message and
   card in it shows in order, as they were.
3. **Given** a new message, **When** it is sent, **Then** the page sends
   only that message and which chat it belongs to; the gateway puts the
   turn together from what it keeps.
4. **Given** a new chat's first message, **Then** the chat is named
   from it, and the person can rename it.
5. **Given** a chat the person deletes, **Then** it leaves the list and
   its files leave the person's folder in one change, recorded as theirs.
6. **Given** a search, **When** the person types words, **Then** chats
   whose words or names hold them are listed.

---

### User Story 5 - What a background run finds lands in the main chat (Priority: P2)

Sam's 7:00 morning schedule runs. Its result shows in Sam's main chat
with their agent, with its weather card, marked as coming from that
schedule. If the page is open it appears at once; if not, Sam's phone
rings through ntfy, and the notification opens that chat.

**Why this priority**: schedules and jobs post today through Open
WebUI with a key `sesh up` issues per person. That route goes with Open
WebUI.

**Independent Test**: run a schedule with the page open: the result
appears in the main chat without a reload. Run it with the page closed:
the notification opens the main chat, where the result is.

**Acceptance Scenarios**:

1. **Given** a background run's result, **Then** it is written into the
   owner's main chat with that agent, marked as from that run, and is
   in the chat's files like any reply.
2. **Given** an open page on that chat, **Then** the result shows
   without a reload; the main chat shows a mark in the list until
   opened.
3. **Given** a result or an ask that rings, **Then** the ntfy
   notification opens the chat app at that chat, and carries no secret.
4. **Given** a chat the person is typing in when a result arrives,
   **Then** what they are typing is kept.

---

### User Story 6 - Files and photos go straight to sesh (Priority: P2)

Sam attaches the plumber's quote and a photo of the leak to a message.
The page sends them to sesh, which keeps them in its own store as it
does today, and the agent can read them. When the agent hands a file
back, it shows under the reply and Sam can open it.

**Why this priority**: today a file goes to Open WebUI first and is
copied from there; that route goes with Open WebUI.

**Independent Test**: attach a PDF and a photo; ask the agent about
each: it answers from them; the photo's place is not shown to the agent
(ADR 0102). Ask for a file back: it shows and opens.

**Acceptance Scenarios**:

1. **Given** a file the person attaches, **Then** it goes once into
   sesh's own store, the person's own, and the message shows it.
2. **Given** a file over the size sesh takes, or of a kind it refuses,
   **Then** the page says so before sending and nothing is kept.
3. **Given** a file the agent hands over, **Then** it shows under the
   reply and opens for its owner only.

---

### User Story 7 - The page shows the agent typing and, when it thinks, its thinking (Priority: P2)

Sam sends a message. A grey bubble with three moving dots shows, like
iMessage. The model thinks first: the bubble gives way to a small
"Thinking 6s" line whose seconds count up. Sam taps it and the thinking
streams in below it in grey. When the answer starts, the line closes to
"Thought for 14s", which Sam can still open, and the answer streams
below. While the agent replies, the send button is a stop button.

**Why this priority**: the owner asked for it on the mockups; the
gateway already passes the model's thinking through as it streams.

**Independent Test**: with a model that thinks: send a message: the
bubble shows, then the thinking line counting; open it: the thinking
streams; the answer follows with the line closed and its duration. With
a model that does not think: only the bubble, then the answer. Press
stop: the reply ends where it was.

**Acceptance Scenarios**:

1. **Given** a sent message, **When** nothing of the reply has arrived,
   **Then** the typing bubble shows.
2. **Given** a reply whose model sends thinking, **Then** a thinking
   line replaces the bubble, closed, counting seconds; **When** the
   person opens it, **Then** the thinking streams in as it arrives.
3. **Given** the answer's first words, **Then** the line shows how long
   the thinking took, closed, and can still be opened.
4. **Given** thinking that holds an address, **Then** it follows the
   same rule as an address in a reply (ADR 0086).
5. **Given** a reply in progress, **When** the person presses stop,
   **Then** the reply ends, what was written stays, and the chat is
   ready for the next message.
6. **Given** a model that sends no thinking, **Then** no thinking line
   shows.

---

### User Story 8 - Every time is shown in the browser's zone, and a swipe shows when each message was sent (Priority: P2)

Sam is in Lisbon this week. Every time in the page, cards included,
reads in Lisbon time and in the browser's own clock style. Dragging the
chat to the left slides it over and shows each message's time on the
right, like iMessage; letting go slides it back. On a computer a
sideways swipe on the trackpad does the same. (How sesh keeps times,
with their zones, is spec 124's.)

**Why this priority**: the owner asked for both. Today some cards'
times are written in the one zone set in `sesh.toml`.

**Independent Test**: set the browser to two different zones in turn:
every time on the page and on its cards follows. Drag a chat left: each
message's time shows.

**Acceptance Scenarios**:

1. **Given** a page in any zone, **Then** every time on it, and on every
   card in it, is shown in that browser's zone and clock style.
2. **Given** a chat, **When** the person drags it left (or swipes
   sideways on a trackpad), **Then** each message's time shows at its
   right; **When** they let go, **Then** the chat slides back.
3. **Given** a card whose times the gateway writes today in the zone
   set in `sesh.toml`, **Then** in the chat app those times show in the
   browser's zone.

---

### User Story 9 - The same app fits a phone and a computer, light or dark, and installs like an app (Priority: P2)

On a phone the chat fills the screen and the chat list slides in from
the left. On a computer the list sits beside the chat. Both follow the
device's light or dark setting. On an iPhone Sam adds sesh to the Home
Screen, and it opens full screen like an app.

**Why this priority**: the owner asked for a responsive page with media
queries, and a web app first.

**Independent Test**: open the app at a phone's width and at a
computer's: each layout as in the mockups; switch the device to dark:
the page and its cards follow. Add it to an iPhone's Home Screen: it
opens without the browser's bars.

**Acceptance Scenarios**:

1. **Given** a screen narrower than a set width, **Then** the chat
   fills it and the chat list is a drawer; **given** a wider one,
   **Then** the list sits beside the chat.
2. **Given** a card, **Then** it shows at its own phone or computer
   size, as its built pictures show, and fits one phone screen.
3. **Given** the device's light or dark setting, or the person's own
   choice in Account, **Then** the page and every card follow it.
4. **Given** a phone, **When** the person adds the app to the Home
   Screen, **Then** it opens full screen with sesh's name and mark.

---

### User Story 10 - The person manages how they sign in (Priority: P3)

In Account, Sam sees their passkeys (one per device, with when each was
added and last used), their password, phone notifications, the theme,
and sign-out for this device or every other one. They add a passkey for
their new laptop and remove the old phone's.

**Why this priority**: with sign-in in sesh, the person needs to manage
it; the operator can always give a new link, so it can come last.

**Independent Test**: add a second passkey; sign in with it; remove the
first; sign-in with it is refused. Change the password: the old one is
refused. Sign out every other device: their next request is refused.

**Acceptance Scenarios**:

1. **Given** Account, **Then** each passkey is listed with its device
   name and when it was added and last used, and the password with when
   it was set.
2. **Given** a signed-in person, **When** they add a passkey, set or
   change the password, or remove a passkey, **Then** sesh asks for a
   fresh sign-in first if the current one is old, and never lets the
   last way to sign in be removed; a changed password ends every other
   sign-in of theirs.
3. **Given** "sign out everywhere else", **Then** every other sign-in
   of that person ends at once.

---

### User Story 11 - Open WebUI is gone from the stack (Priority: P1)

The operator runs `sesh up` on a fresh machine. No Open WebUI starts,
no Open WebUI database, cache, key, admin account or sync. `sesh
doctor` checks the chat app instead of Open WebUI's switches. The
README tells them how a household's phones reach the app.

**Why this priority**: the owner's decision. Leaving any of it behind
keeps a component, its secrets and its ways out for nothing.

**Independent Test**: a fresh `sesh up` on the stub: no Open WebUI
service, database, network, secret or setting is made; the chat app
answers on its port; `sesh doctor` passes; the repository holds no
Open WebUI service, table, pin or seam.

**Acceptance Scenarios**:

1. **Given** `sesh up`, **Then** no Open WebUI container, database,
   cache, network or secret is made, and none is read.
2. **Given** `sesh doctor`, **Then** it checks the chat app and the
   gateway's sign-in, and names nothing of Open WebUI.
3. **Given** the router, **Then** it has no key or network for a chat
   app; only the gateway reaches it.
4. **Given** the users file, **Then** a user has no Open WebUI account
   or email link; `sesh user link|unlink` are gone or give sign-in
   links.
5. **Given** the docs, **Then** the README, AGENTS.md, the architecture
   document and its diagram name the chat app, and the decisions that
   are only about Open WebUI are marked superseded.

### Edge Cases

- Nothing yet: a person with no chat with an agent finds its main chat
  made, empty, when they first open it; a person with no agent sees a
  line saying to ask whoever runs sesh for one; a chat list search with
  no match says so.
- A first sign-in link opened twice at once on two devices: one wins;
  the other is told the link was used.
- A person signed in on two devices: a message sent on one shows on the
  other's open page; a card answered on one shows as answered on the
  other.
- The connection drops mid-reply: the reply still finishes and is
  kept; the page shows it whole when it reconnects.
- The person sends a second message while a reply is still streaming:
  the send waits until the reply ends or is stopped (the agent has
  one chat turn at a time, specs/117).
- A background result arrives while the person types in the main chat:
  it is added above their unsent words, which are kept.
- Many wrong passwords: further tries for that user name slow down, and
  the operator can see it; another person signing in from the same
  address is not slowed; a correct password after a pause still works.
- A person who forgets their password, or loses the phone that held
  their only passkey: they sign in with the other, or the operator gives
  a new first sign-in link.
- A device whose clock is wrong: times sesh keeps come from the
  gateway's clock; only the zone comes from the browser.
- A browser that gives no time zone: the page uses UTC and says so in
  Account.
- A card framed by any other site: refused, as today; only the chat
  app's own address may frame a card.
- A chat file in the person's folder that the person edited by hand:
  the chat opens from what the files say now.
- The chat app reached over plain http from another machine: every
  sign-in is refused there, and the page says to use the install's
  https address.

## Requirements *(mandatory)*

### Functional Requirements

**The chat app**

- **FR-001**: sesh MUST ship its own chat app as plain pages, styles and
  scripts with no build step, served by a container of its own that
  holds no secret, keeps no data and reaches nothing but the gateway,
  on port 31337 of the host's loopback address unless the operator sets
  another.
- **FR-002**: The chat app MUST lay out for a phone below 768 pixels
  (chat full screen, chat list as a drawer) and for a computer above it
  (chat list beside the chat), using the browser's own media queries,
  as in the mockups the owner reviewed.
- **FR-003**: The chat app MUST follow the device's light or dark
  setting unless the person picks one in Account, and every card in it
  MUST follow the same.
- **FR-004**: The chat app MUST be installable to a phone's Home Screen
  and open full screen with sesh's name and mark.
- **FR-005**: The chat app MUST keep the cards' plain look (Dieter
  Rams: no image backgrounds, icons allowed) in its own screens, sharing
  one stylesheet with the cards.
- **FR-006**: The chat app MUST load scripts, styles, fonts and images
  from its own address only, and frame only the gateway's card pages; a
  reply's or a card's words MUST be drawn as text, never as markup, and
  MUST never load anything from elsewhere.

**Signing in**

- **FR-007**: The gateway MUST be the only keeper of who may sign in and
  who is signed in; the chat app MUST hold no secret but the person's
  own sign-in, kept where the page's scripts cannot read it.
- **FR-008**: A person MUST be able to sign in with a passkey, with a
  password, or with either when they have both.
- **FR-009**: A password, a sign-in's token and a first link's token
  MUST never be kept, logged, audited or shown in a form that can be
  read back.
- **FR-010**: After five failed sign-ins for a user name, further tries
  for that user name MUST wait, the wait doubling from 1 second to 60
  seconds and ending at a success; a passkey's failure counts toward its
  owner's once its credential is known; nothing is slowed by network
  address, since everyone behind one proxy shares one; each failure
  MUST be counted where the operator can see it, with no password in
  any record.
- **FR-011**: `sesh user add` MUST print a first sign-in link for the
  new user, good once, for 24 hours, its token in the part of the
  address no server or proxy logs; the operator MUST be able to get a
  new link for any user, which ends every older one.
- **FR-012**: A first sign-in link MUST lead only to making a passkey or
  setting a password for that one user, and then to their chat.
- **FR-013**: A sign-in MUST end when the person signs out, when they
  sign out everywhere else from another device, after 30 days without
  use, and when the operator removes the user.
- **FR-014**: Adding or removing a passkey, or setting or changing the
  password, MUST ask for a fresh sign-in when the current one is older
  than 10 minutes, and MUST NOT remove a person's last way in; a changed
  password MUST end every other sign-in of that person.
- **FR-015**: Every request the chat app makes to the gateway MUST be
  refused before anything else happens unless it carries a current
  sign-in, comes from the chat app's own address and carries a mark that
  a form or a page on another site can't send.
- **FR-016**: Every sign-in and every signed-in request MUST be refused
  over plain http except on the host's loopback address; the page MUST
  say to use the install's https address. The README MUST show how to
  put an https name in front of the chat app and the cards together.

**Chatting**

- **FR-017**: A person MUST see and reach only their own agents, chats,
  cards and files; the gateway MUST take the owner from the sign-in,
  never from anything the page sends, and MUST answer for another
  person's agent, chat, card or file exactly as for one that doesn't
  exist.
- **FR-018**: The page MUST send only the new message, the chat it
  belongs to and its files; the gateway MUST put the turn together from
  the chat it keeps in the person's folder (spec 122), through the one
  place a turn is put together (ADR 0109).
- **FR-019**: A reply MUST stream to the page as it is written; its
  cards and files MUST arrive with it; a reply MUST be kept whole even
  if the page goes away mid-reply.
- **FR-020**: The person MUST be able to stop a reply in progress; what
  was written stays in the chat.
- **FR-020a**: The chat app MUST offer no way to edit a sent message or
  to ask for a new reply to one; a later spec may add them.
- **FR-021**: While a reply has not begun, the page MUST show a typing
  bubble like iMessage's; when the model sends thinking, a closed
  thinking line counting its seconds MUST replace it, which the person
  can open to see the thinking as it streams; once the answer starts,
  the line MUST show how long the thinking took and stay openable.
- **FR-022**: The model's thinking MUST pass the same check on
  addresses as a reply (ADR 0086), and MUST NOT be kept in the chat's
  files.
- **FR-023**: The person MUST be able to start, list, open, rename,
  search and delete chats; each agent's main chat MUST be pinned first;
  a deleted chat's files MUST leave the person's folder in one change
  recorded as theirs.
- **FR-024**: A new chat MUST be named from its first message without
  asking a model; the person can rename it.
- **FR-025**: Every open page of the person's MUST show, without a
  reload, a message, reply, card change or background result that
  belongs to a chat it shows.

**Cards and answers**

- **FR-026**: Cards MUST stay the gateway's own pages, shown in frames
  in the chat app at their phone or computer size; only the chat app's
  address may frame them.
- **FR-027**: A press on an ask's or a confirmation's card MUST count as
  the answer, with no further step, only when the owner's own signed-in
  page sends it, once; a card's address, a copied chat or a notification
  MUST decide nothing (threat model F6).
- **FR-028**: The agent MUST NOT see how an ask was answered but
  through the ask's own result.

**Background results and notifications**

- **FR-029**: A background run's result MUST be written by the gateway
  into the owner's main chat with that agent, marked with what it came
  from, with its cards and files.
- **FR-030**: A notification MUST open the chat app at the chat it is
  about and carry no secret.

**Files**

- **FR-031**: A file the person attaches MUST go straight to the
  gateway into sesh's own store, once, the person's own (ADR 0102);
  the page MUST say before sending when a file is too large or of a
  kind sesh refuses.
- **FR-032**: A file the agent hands over MUST show under the reply and
  open only for its owner.

**Times**

- **FR-033**: Every time the chat app shows MUST come from the gateway
  as a moment, not as words already written in a zone, so the page can
  write it.
- **FR-034**: Every time shown in the chat app and on its cards MUST be
  shown in the browser's zone and clock style.
- **FR-035**: Dragging a chat left (or swiping sideways on a trackpad)
  MUST show each message's time at its right, and letting go MUST slide
  it back.
- **FR-036**: Keeping a zone with every stored time, schedules' zones,
  the zone for work with no page open and dropping `[gateway] time_zone`
  are out of scope here: spec 124, right after this one.

**Open WebUI's removal**

- **FR-037**: The stack MUST run no Open WebUI, and no database, cache,
  network, secret, setting, pin, minimum version or update rule for it.
- **FR-038**: The router MUST have no key or network for a chat app.
- **FR-039**: The users file MUST hold no Open WebUI account or email
  link; the commands that linked them MUST go or give sign-in links.
- **FR-040**: `sesh doctor` MUST check the chat app and sign-in in place
  of Open WebUI.
- **FR-041**: The stack tests, the eval and the conformance walk MUST
  drive the chat app's gateway routes in place of Open WebUI's, and the
  component map MUST name the chat app.
- **FR-042**: The README, AGENTS.md, the architecture document and its
  diagram MUST describe the chat app; the decisions only about Open
  WebUI MUST be marked superseded by this spec's ADR.

### Key Entities

- **Sign-in method**: a person's passkey (device name, when added, when
  last used) or password (when set); a person has at least one once
  past their first sign-in.
- **First sign-in link**: one user's, good once, for a fixed time;
  spent, expired or replaced by a newer one.
- **Sign-in**: one browser's, for one person; started, last used, ended.
- **Chat**: one agent's, one person's; its name, whether it is the main
  chat, and its words as the files in the person's folder (spec 122).
- **Message**: who said it (person, agent, or a background run), when,
  with its zone, its words, its cards and its files.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new person goes from the operator's `sesh user add` to
  their first message in under 2 minutes, with no wait and no account
  made anywhere else.
- **SC-002**: Answering a card takes exactly one press, with no other
  window or step.
- **SC-003**: The first words of a reply, or the typing bubble, show
  within 1 second of sending, on the household's network.
- **SC-004**: Every screen in the mockups (sign-in, first sign-in,
  chat, chat list, account) works at a phone's width and a computer's,
  in light and dark, with no sideways scrolling.
- **SC-005**: The stack runs at least one fewer service, one fewer
  database and one fewer cache than today, and `sesh up` on a fresh
  machine needs no step for the chat app.
- **SC-006**: No request reaches an agent, a chat, a card or a file
  without a current sign-in of its owner, as the stack tests prove for
  every route.
- **SC-007**: Every time shown matches the browser's zone in two
  different zones, on every screen and card.

## Assumptions

- sesh has no active users (the owner, 2026-12-10), so no chat, account
  or setting is carried over from Open WebUI; sesh is built as if fresh
  (ADR 0043 d30).
- A phone reaches the install over https at a name the operator sets up
  (for example a private network's own name with its certificate, or
  their own domain), as the README already has for cards on port 7002;
  passkeys need it and no sign-in goes over plain http off the loopback
  address (FR-016). The README shows how.
- The chat app does what Open WebUI does for sesh today and no more:
  no plain-model chat, no canvas, no notes, no sharing, no message
  edits or regenerating on day one.
- Voice is a later spec (the owner's choice 7); draft PR 226 is not
  carried over.
- The gateway keeps the card pages, the outside link page, the live
  view and the connect and secret cards as they are; only who may frame
  them changes.
- ntfy stays the way notifications reach a phone.
- A person signed in on several devices is normal; a household is a
  handful of people, so no limit on devices is set.
