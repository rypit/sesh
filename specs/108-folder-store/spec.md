# Feature Specification: Each person has a folder

**Feature Branch**: `claude/project-thread-493ia5`

**Created**: 2026-12-22

**Status**: Draft

**Input**: The owner's design talk-through of 2026-12-22, kept as the
Claude Doc "sesh: simpler architecture with folders", whose Decisions
section he settled that night: a folder for each person with `memory/`,
`files/`, `skills/` and `schedules/` (the Doc's `plans/` dropped by the
owner); memory as files reached
through the library; a forget (a plain edit since 2026-12-22, below); edits that name the version they
read; caps on the files loaded every turn; recall proven with eval
cases; one volume per person, backed by git, for text files only; one
schedule file each; no sharing yet, with room for it; Open WebUI stays
as the chat for the first pass. Then, 2026-12-22, on starting this spec:
"Ok so we're going to want to benchmark this vs the current main. Keep
that in mind as we speckit this out", and "Also for now we are going to
retain open web ui". Standing: "please remember to always use speckit".

## What this spec covers

In: the person's folder and how it is versioned; memory as files in it
(replacing the `memories` table); recall over it before every turn; the
forget; files' bytes in the folder (moved from the gateway's files
volume of specs/106); the check for secrets in a file before it is
indexed; skills as files (replacing the recipes table); one
schedule file each; topics, each a folder of its own named for an Open
WebUI chat; and a benchmark that compares the folder store with main,
landed on main first so main can be measured.

In too, since the owner asked (2026-12-22): roles on folders, so a
person can share a folder with another person and that person's agents,
and can make a folder read-only to agents while people with rights edit
it.

Out, each its own spec later: moving off Open WebUI;
dropping LiteLLM; features broadcasting lifecycle events as a general
mechanism (this spec needs only the core's own change records); the ADR
naming the required features; what sesh remembers by default; git LFS
for binaries; saved scripts.

## Clarifications

### Session 2026-12-22

- Q: Does Open WebUI stay? → A: Yes, as the chat (owner, 2026-12-22).
  Nothing here changes how a chat reaches the gateway.
- Q: Is the folder store judged against main? → A: Yes (owner,
  2026-12-22): a benchmark runs the same cases against main and against
  this branch, and its numbers decide whether the branch is ready.
- Q: Old memories, recipes and schedules on an install? → A: None are
  carried over. sesh has no users yet and is built as if fresh (ADR 0043
  d30): the old tables go and nothing reads them.

The answers below are this spec's proposals, marked so until the owner
answers. Each is listed again under "Choices for the owner" in the
plan.

- Q: Topics in this spec? → A: Yes (owner, 2026-12-22: "Include
  them").
- Q: How does an Open WebUI chat belong to a topic? → A: by its name
  (owner, 2026-12-22, the session on topics below). Was proposed: each
  topic its own entry in Open WebUI's model picker, under the agent.
- Q: Benchmark pass bar? → A: None for now (owner, 2026-12-22: "I
  don't need checks for now, just the ability to measure for
  comparisons sake"). The benchmark measures and compares only.
- Q: "Memory usage" in the benchmark? → A: RAM and CPU of sesh's
  containers, as well as the speed measures (owner, 2026-12-22: "The
  benchmark should include overall memory usage as well as
  performance").
- Q: Does an agent's forget ask the person? → A: Only for the profile
  (owner, 2026-12-22: "Agent should confirm profile changes but others
  should be self managed"). A forget from `profile.md` asks, as any
  profile change does; a forget from any other memory file is the
  agent's own, as forgetting an ordinary fact is today. The person's own
  forget on their card acts at once.
- Q: Does a forget rewrite the file's history? → A: No (owner,
  2026-12-22: "I don't think we need to rewrite history when a file is
  forgotten", "Or a memory for that matter"). A forget is a plain edit:
  the text leaves the current file and the index; earlier versions and
  backups keep it. Agents read only a file's current text, so nothing
  of theirs reads it again. This replaces the hard forget of the first
  draft (research R3).
- Q: One volume per person or one volume with a folder per person? →
  A: One volume per person, with roles (owner, 2026-12-22: "Volume per person with RBAC that supports sharing with other people
  and other peoples agents. Some folders should be allowed to be read
  only from the agent perspective but editable by humans with rights.
  Users have full permissions to all their files/volumes.").
  Adding a person restarts the gateway to mount their volume.
- Q: Can a person's top folder and memory be shared? → A: Yes (owner,
  2026-12-22: "Allow sharing"), replacing the Doc's "never shareable".
  `memory/` is shared like any folder. A grantee's chats still load
  their own profile, never the owner's; shared memory reaches them only
  as search hits labeled with the owner's name. A change to the owner's
  `profile.md` by anyone else always asks the owner (owner, 2026-12-22:
  "Profile edits on another persons memory should always ask permission
  of the owner").
- Q: What may a person's own agents do, and can a grantee's agent be made
  to ask? → A: Owner, 2026-12-22: "By default a persons agents have read/write access to everything in
  that persons volume as well. Also should support making another
  persons agent ask permission of the owner to make changes to a shared
  file". So the owner's agents read
  and write everywhere in the volume unless a folder is set read-only to
  agents, and a grant's agents setting gains `ask`: the grantee's agent
  proposes a change and the folder's owner approves it on a card. Access
  and asking are separate: a profile, skill or schedule change still
  asks the owner, as FR-012, FR-041 and FR-042 say.
- Q: Does a job's plan get a file in `plans/`? → A: No (owner,
  2026-12-22: "Drop plans/"). A plan stays in the job's record, shown
  on the job card and given to each step's run as today; the Doc's
  `plans/` folder goes, so no folder is read-only to agents by default.
- Q: Is there an `index.md`? → A: No (owner, 2026-12-22: "Why do we
  need index.md", then "Replace it"). The core lists the memory files'
  names before each turn instead: always right, kept by nobody.
- Q: How does a schedule file say when? → A: systemd's calendar
  format (owner, 2026-12-22: "systemd calendar"), e.g. `Mon..Fri 07:00`,
  with a `tz:` line.
- Q: Who may change a grant? → Proposed: only the folder's owner, on
  their own card or by the operator; no agent creates, reads or changes
  a grant, as no agent touches a standing rule (constitution V).

### Session 2026-12-22, pull request 3 (skills and schedules)

Asked while building Phases 8 and 9. None of these is the owner's
answer yet: each is this spec's proposal, listed again under "Choices
for the owner" in the plan, and the pull request is a draft until he
has read them.

- Q: What does a skill's file look like? → Proposed: a `name:` line in
  its front matter (the name the person typed), the job's request as
  the body, then `## Steps` and the plan's steps, numbered, each with
  its kind, title and what it is for (contracts/folder.md). The file's
  name is the name in lower-case letters, digits and `-`. It reads as a
  plan and is checked as any plan is each time it is used.
- Q: Where do a skill's counts go (times used, times fully proven,
  failures in a row)? → Proposed: they stay in Postgres, beside the
  jobs they count. A running job writes nothing to the folder (US6
  scenario 1), so a count can't live in the file.
- Q: How does an agent change a skill, and how does it read one? →
  Proposed: `job.skill` reads one by its name; `job.edit` is one
  find-and-replace that names the version read, as `memory.edit` is.
  It asks the person every time, in any run, with what it takes out and
  what it puts in. An edit can't rename a skill, and one that leaves a
  file that is no plan is refused before anyone is asked.
- Q: What is in a schedule's file and what stays in Postgres? →
  Proposed: the file is what runs and when (`name`, `when`, `tz`, an
  optional `watch` and `run`, and the request as its body). The person's
  own choices on a card stay in Postgres with the firing state: where
  results go, the end date, whether it may notify in quiet hours,
  paused or active.
- Q: Does the scheduler trust whatever the file says? → Proposed: no.
  The schedule's row keeps the version of the file the person said yes
  to, and a time fires only while the file is that version. A file that
  is gone, changed some other way or no longer parses pauses the
  schedule and tells the person. Every change sesh itself makes passes
  the person's yes, so this guards against a change from anywhere else
  (and against the folder card's editor, when sharing comes).
- Q: What happens to the file when a schedule is cancelled or ends? →
  Proposed: it is removed, as a one-off reminder's is when it fires; the
  row stays as the record, and its card reads the last version from the
  folder's history.
- Q: How does a watched page say how often it is looked at? → Proposed:
  `when` is always there; with `watch:`, each of its times is a look at
  the page, and a run starts only when the page changed. `*:0/30` is
  every half hour.
- Q: Is there still a shortest interval? → Proposed: yes, the operator's
  `min_minutes` (30): a `when` whose next times come closer together
  than that is refused when it is written.
- Q: What about a time the clocks skip or repeat? → Proposed: as
  systemd does: a time that doesn't exist that day (02:30 on the spring
  change) doesn't run that day, and a repeated one runs once. Before,
  sesh ran a skipped time just after the gap.
- Q: Is "every 45 minutes" lost? → Yes: a calendar line names clock
  times, so `*:0/45` runs at :00 and :45 of every hour. Intervals that
  divide the hour or the day read the same as before.
- Q: Topics in this pull request? → Proposed: no. Pull request 3 is
  skills and schedules; topics (Phase 10) follow as their own pull
  request into the feature branch, since how a chat belongs to a topic
  (research R10) is still a proposal the owner hasn't read.

### Session 2026-12-22, pull request 3b (topics)

The owner's answers, in his words:

- Q: How is a topic made? → A: from the chat's name in Open WebUI
  (owner: "I want to continue on topics. For now, let's create topics
  based on the openwebui chat name.").
- Q: Which chat names are topics, and what is the folder called? → A:
  all of them, as they are (owner: "We use openwebuis chat names. If a
  user renames the chat, the directory we maintain is also renamed to
  match. Directory names are lower case slug versions of the chat
  title"). So there is no topic to make, no card that asks, and no
  entry in the model picker: a chat's topic is `topics/<slug of its
  name>/`.
- Q: What if a chat is renamed? → A: its folder is renamed to match
  (the same words).

What follows is this spec's proposal on what his words leave open, each
built as proposed and listed again under "Choices for the owner" in the
plan. The pull request is a draft until he has read them.

- Q: Two chats with the same name? → Proposed: they share one folder;
  the name is the topic, and a second chat of that name is how a person
  goes on with it. Other way: a folder each (`rentals`, `rentals-2`),
  which makes a topic one chat and no more.
- Q: A chat Open WebUI hasn't named yet? → Proposed: it has no topic.
  Open WebUI names a chat after its first reply, so a chat's first turn
  has none, and neither does a chat still called "New Chat"; what is
  saved then goes to the person's own memory. Other way: a `new-chat`
  folder every new chat passes through.
- Q: A renamed chat whose folder another chat of the old name still
  uses? → Proposed: the folder stays with the other chat, and the
  renamed chat goes to the folder of its new name. A folder is renamed
  only while one chat has it. Whether another chat still has the name
  is asked of Open WebUI at the rename, so a deleted chat holds nothing
  back.
- Q: A chat renamed to a name whose folder already holds files? →
  Proposed: the chat joins that folder, and its old folder stays where
  it is, with nothing merged and nothing removed. Other way: merge the
  two folders, which needs a rule for two files of one name.
- Q: A chat deleted in Open WebUI? → Proposed: its folder stays. It is
  found by search, and a chat given that name later goes on with it.
  Removing a whole topic is not in this pull request.
- Q: What does a topic hold? → Proposed: its memory
  (`topics/<slug>/memory/`), for now. Uploads, skills and schedules
  stay the person's own, in every chat: with every chat a topic, a
  skill or a schedule kept in one chat's folder would be out of reach
  in every other chat, and an upload is already tied to its chat by
  Open WebUI's own record of it. Other way: each lands in the chat's
  topic, as the first plan had it for topics a person made on purpose.
- Q: How does an agent say a fact is the topic's? → Proposed: by the
  path, with no new argument: `topic/deals.md` is the chat's topic's
  file, `deals.md` the person's own. Before each turn the agent is
  told the chat's topic and its files. Nothing is saved to the topic
  unless the agent names it so; a fact about the person stays the
  person's.
- Q: May an agent reach another topic's memory? → Proposed: it reads
  any topic's file by its full path (`topics/<slug>/deals.md`, as a
  search shows it) and changes only the person's own memory and its
  chat's topic. Only the chat's topic and the person's own memory load
  before a turn.
- Q: What does `library.search` cover? → Proposed: everything of the
  person's, from any chat; a hit in a topic names the topic in its
  path. No new argument. Was: the chat's topic and the top folder,
  with other topics by name, which with every chat a topic would hide
  most of what a person has from most chats.
- Q: How does sesh learn a chat's name? → Proposed: the gateway reads
  the chat with the person's own Open WebUI key, the way it already
  reads a chat's files, through the one module that reaches Open WebUI,
  at the start of each of that chat's turns. If Open WebUI doesn't
  answer, the chat keeps the topic it had. The name is a name: it is
  made into a slug and nothing else of it is kept, shown, logged or
  followed (constitution VI).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The folder store is measured against main (Priority: P1)

The owner runs one command on main and the same command on this branch,
with the same model, and gets a side-by-side report: how often recall
found what was saved days earlier, how the whole eval suite did, how much
text each turn carries before the model sees the message, how long a
turn takes to start, how long saving and forgetting take, and how much
RAM and CPU sesh's containers use while it runs. The report shows both
numbers and the difference; it passes or fails nothing.

**Why this priority**: the owner asked for it before anything is built,
and the benchmark has to exist on main to measure main. It lands first,
as its own pull request.

**Independent Test**: on main, `sesh eval --only bench` runs, saves a
run with its measures, and `sesh eval compare` of two such runs prints
each measure with both values and the difference.

**Acceptance Scenarios**:

1. **Given** main with the benchmark merged, **When** the owner runs it
   on his model, **Then** a run is saved with the commit it ran on, the
   model, the benchmark's version and every measure.
2. **Given** a run from main and a run from this branch, **When** they
   are compared, **Then** each recall case shows passes of runs on both
   sides, and each measure shows both values and the difference.
3. **Given** two runs of different benchmark versions, **When** compared,
   **Then** the report says so first, as the suite-version note does
   today.
4. **Given** CI, **When** it runs, **Then** it runs the benchmark's own
   tests (the sampler, the measures, compare) and checks no number.

---

### User Story 2 - A person's memory is a folder of files (Priority: P1)

The person's agent keeps what it learns as small Markdown files in the
person's `memory/` folder: `profile.md` (who they are, about 300 words at
most) and files such as `people/dad.md`. There is no index file: sesh
lists the memory files' names itself. The agent reads a file,
then changes it with small find-and-replace edits that name the version
it read. A change to `profile.md` waits for the person's yes on a diff
card. The person sees their memory as files on a card, can correct and
forget, and every change is a version they can look back through.

**Why this priority**: memory is the first thing the folder holds and
what the benchmark's recall cases measure.

**Independent Test**: an agent saves a fact about the person's dad; a
`people/dad.md` exists with it, the next turn's file list names it, a
version is recorded, and another person's agent can neither read nor name it.

**Acceptance Scenarios**:

1. **Given** a fact about someone in the person's life, **When** the
   agent saves it, **Then** it lands in that person's file under
   `memory/people/` (made if new), and the file list before the next
   turn names it.
2. **Given** a file the agent read at version A that has since become B,
   **When** the agent sends an edit naming A, **Then** the edit is
   refused with B's text and nothing is written.
3. **Given** an edit to `profile.md`, **When** the agent sends it in a
   chat, **Then** a diff card asks the person; it is written only on
   their yes. In a schedule's or job's run it is refused, as profile
   changes are today (specs/062).
4. **Given** an edit that would take `profile.md` past about 300 words,
   **When** it is sent, **Then** it
   is refused with how far over it is; the agent moves detail into a
   memory file and leaves a pointer, and the person sees the whole move
   as one diff card.
5. **Given** an agent's request to replace a whole file, **When** sent,
   **Then** there is no such action: only new files are written whole.
6. **Given** any change, **When** it is written, **Then** it is one
   version of that file, with who made it, where and when, never its
   text in the audit log.

---

### User Story 3 - Recall finds the person's memory before every turn (Priority: P1)

Before each turn the core gives the agent `profile.md`, what a library
search of the person's memory folder finds for the message, and the
names of the person's memory files (made by sesh, not kept by the
agent), labeled as the person's own memory. The agent can search more
through the library. A saved web page or mail can never pass itself off
as the person's memory.

**Why this priority**: recall is what makes memory useful, and it is
what main does today with facts; the folder store has to do at least as
well.

**Independent Test**: save a fact in one chat, move the clock three
days, ask about it in a new chat; the reply has it, and the pre-turn
context shows it under the memory label.

**Acceptance Scenarios**:

1. **Given** a turn, **When** it starts, **Then** the profile, the memory
   search's hits and the memory file names come, in that order, labeled
   as the person's own memory, within memory's pre-turn limit (4,000
   characters today); what doesn't fit is cut from the end, so names go
   before recall and recall before the profile.
2. **Given** a library search, **When** it returns a hit from the memory
   folder, **Then** the hit is labeled as the person's memory; a hit
   from files, mail or pages is labeled as what it is.
3. **Given** a file under `files/` named `profile.md`, **When** the turn
   starts, **Then** it is not loaded: memory and skills load only from
   their own folders, never from a search hit.

---

### User Story 4 - Forgetting takes it out of memory (Priority: P1)

The person, or an agent, forgets a fact. It leaves the current file and
the index at once, so no agent is given it or finds it again. Earlier
versions of the file and backups keep it, as they keep every version:
the owner chose not to rewrite history (2026-12-22). The audit record
says that something was forgotten, when and by whom, never what.

**Why this priority**: forgetting is how the person keeps memory right;
it must take effect for every agent at once.

**Independent Test**: save a fact, forget it; the current file and the
index don't hold its text, an earlier version still does, and the audit
row names no text.

**Acceptance Scenarios**:

1. **Given** a fact in a file with three versions, **When** it is
   forgotten, **Then** its text is in no passage of the index and not in
   the file's current version; the next turn's notes and a library
   search don't return it.
2. **Given** an agent's forget from `profile.md` in a chat, **When**
   sent, **Then** a card shows what will be forgotten; it happens only
   on the person's yes. In a schedule's or job's run it is refused.
2a. **Given** an agent's forget from any other memory file, **When**
   sent, **Then** it happens without asking, in any run, and is audited
   like any change (no text).
3. **Given** the person's forget on their memory card, **When** they
   confirm on the card, **Then** it happens at once.

---

### User Story 5 - Files live in the person's folder (Priority: P2)

An upload, a file an agent made and a browser download land in the
person's `files/` folder, with their entries and reads as specs/106 made
them. Before a file is indexed, sesh checks it for anything that looks
like a key, token or password; such a file is marked sensitive on the
way in, kept but left out of the index, and the person is told on a
card. The card offers to move the values into sesh's secrets (the file
is then searched without them) or to say the file is fine. Until one or
the other, an agent is asked before it reads the file or hands it to
another tool; after a move, it is still asked, every time.

**Why this priority**: specs/106 already keeps the bytes; this moves
them into the folder and adds the secrets check the owner decided.

**Independent Test**: upload a text file with an API key in it; it is
kept, unsearchable, a card says so; clearing it makes it searchable.

**Acceptance Scenarios**:

1. **Given** any file kept under specs/106's one path, **When** saved,
   **Then** its bytes are in the person's `files/` folder, outside git,
   and its entry and reads are unchanged.
2. **Given** a file whose text holds something that looks like a key,
   **When** it would be indexed, **Then** it isn't; a card tells the
   person which file and what kind of value, never the value.
3. **Given** that card, **When** the person does nothing, **Then** the
   file stays out of search; an agent that reads it, or hands it to
   another tool, is asked each time, and even on a yes sees each value
   replaced by its kind.
4. **Given** the card, **When** the person says the file is fine,
   **Then** it is indexed as it is, and nothing asks again.
5. **Given** the card, **When** the person moves the values into
   secrets, **Then** each value is kept in sesh's secret store, the file
   is indexed with each value's place reading its kind, its bytes are
   unchanged, and reading or handing it over still asks every time.
   The same holds for a PDF or an image whose text was read.

---

### User Story 6 - Skills are files (Priority: P2)

A job's plan stays in its record, shown on its card as today. Saving a
finished job as a skill writes its plan into `skills/` under the name
the person types; a skill replaces today's recipe. A change to a skill
waits for the person's yes on a diff card.

**Why this priority**: a skill is a plan the person kept, and needs the
folder.

**Independent Test**: finish a job, save it as a skill, edit the skill;
the skill exists, `job.run` starts it, the edit waits for a yes, and no
plan file was written for the job.

**Acceptance Scenarios**:

1. **Given** a running job, **When** a step changes state, **Then**
   nothing is written to the folder; the plan is the job's record.
2. **Given** a job that ended with every step proven, **When** the
   person saves it as a skill, **Then** `skills/<name>.md` holds its plan
   and `job.run` starts it as it started a recipe.
3. **Given** an agent's edit to a skill, **When** sent, **Then** it waits
   for the person's yes on a diff card, in any run.
4. **Given** an edit that would leave a file that is no plan (a step
   with no kind, a tool that isn't the agent's, a changed name),
   **When** sent, **Then** it is refused before anyone is asked, and the
   file is as it was.
5. **Given** a skill's file that can no longer be read as a plan,
   **When** an agent asks to run it or a schedule's time comes, **Then**
   nothing starts and nobody is asked; the schedule's time counts as a
   failure.
6. **Given** a skill the person removes on its card, **When** they
   confirm, **Then** its file is removed in one change, its counts go,
   the jobs it started stay, and a schedule that runs it is paused when
   it next fires.

---

### User Story 7 - Schedules are files (Priority: P3)

A schedule is a small file in `schedules/`: front matter says when (a
systemd calendar line such as `Mon..Fri 07:00`, and a time zone, or a
`watch:` line for a page) and what (a
skill to run, or a request in the body). A one-off reminder names a date
and time, and its file goes when it fires. Setting one up or changing it
waits for the person's yes. Its firing record stays in Postgres.

**Why this priority**: the owner settled the shape; it depends on skills.

**Independent Test**: approve a daily schedule; its file holds the
calendar line and skill; the card showed its next three times; the scheduler fires it at the time; an edit to the file
waits for a yes.

**Acceptance Scenarios**:

1. **Given** an approved schedule, **When** its time comes, **Then** it
   fires from its file's front matter, and the firing is recorded as
   today.
2. **Given** a schedule file whose front matter doesn't parse, **When**
   the scheduler reads it, **Then** it is paused with that reason and the
   person is told, as a schedule with an unreadable page is today.
3. **Given** a one-off reminder, **When** it fires, **Then** its file is
   removed and its firing record kept.
4. **Given** a proposed schedule, **When** the person is asked, **Then**
   the card shows its name, when it runs, its next three times in their
   time zone and what it does; a `when` that isn't a calendar line, never
   comes, or comes more often than the operator's shortest interval is
   refused before anyone is asked.
5. **Given** an agent's edit to a schedule's file, **When** sent,
   **Then** it waits for the person's yes on a card with what it takes
   out, what it puts in and the next three times after the change, in
   any run; one that would leave a file that doesn't parse is refused
   before anyone is asked.
6. **Given** a schedule whose file is not the version the person
   approved (gone, or changed by anything but an approved edit),
   **When** its time comes, **Then** nothing runs, it is paused with
   that reason and the person is told.
7. **Given** a schedule the person cancels, or one that reaches its end
   date, **When** it ends, **Then** its file is removed; its row and its
   card keep what it was.
8. **Given** a schedule with `watch:`, **When** one of its times comes,
   **Then** the page is read; a run starts only when its text changed,
   as today.

---

### User Story 8 - A chat's name is its topic (Priority: P2)

The person's chats in Open WebUI have names: the ones Open WebUI gives
them, or the ones the person types. Each name is a topic, and each
topic has a folder of its own in the person's folder, named for it:
a chat called "Rentals" keeps its notes in `topics/rentals/memory/`.
In that chat a fact about the deals goes to the topic's memory and a
fact about the person to their own; before each turn the agent has the
person's profile, what recall finds in the topic's and the person's
memory, and the names of both sets of files. Another chat of the same
name goes on with the same notes. When the person renames the chat,
its folder is renamed with it. Nothing is made, asked or picked: the
name is enough.

**Why this priority**: the owner asked for topics in this spec
(2026-12-22) and said how they are made ("based on the openwebui chat
name"); they need memory as files first.

**Independent Test**: in a chat Open WebUI has named "Rentals", save a
topic fact; it is at `topics/rentals/memory/`; a chat of another name
doesn't load it, and the Rentals chat does load the person's profile;
rename the chat to "Ohio rentals" and the file is at
`topics/ohio-rentals/memory/`, with its versions, and recall finds it
there.

**Acceptance Scenarios**:

1. **Given** a chat Open WebUI has named, **When** its turn starts,
   **Then** its topic is the folder named by the lower-case slug of
   that name, with no ask and nothing made beforehand.
2. **Given** a chat on its first turn, or one still called "New Chat",
   **When** its turn starts, **Then** it has no topic, and a path under
   `topic/` is refused with words that say so.
3. **Given** a chat with a topic, **When** its turn starts, **Then**
   the person's `profile.md`, recall over the topic's and the person's
   memory, the topic's file names and the person's file names come, in
   that order, within the same 4,000 characters.
4. **Given** a chat with a topic, **When** the agent saves to
   `topic/<file>.md`, **Then** the file is in that topic's `memory/`;
   a path without `topic/` is the person's own, as before.
5. **Given** two chats of one name, **When** either saves a topic
   fact, **Then** the other's next turn loads it.
6. **Given** a chat of another name, **When** its turn starts,
   **Then** nothing of the first topic loads; a search still finds it,
   under a path that names its topic, and the agent can read it there.
7. **Given** the person renames a chat that alone has its topic,
   **When** the chat's next turn starts, **Then** the folder has the
   new name, every file with its versions, and nothing is left under
   the old one.
8. **Given** a renamed chat whose old name another chat still has,
   **When** its next turn starts, **Then** the folder stays for the
   other chat and the renamed chat is in the folder of its new name.
9. **Given** Open WebUI doesn't answer, **When** a chat's turn starts,
   **Then** the turn goes on with the topic the chat had.
10. **Given** a chat id that isn't the person's own, **When** a turn
    names it, **Then** no name is read and no topic follows.

---

### User Story 9 - Folders have roles, and can be shared (Priority: P2)

The person owns their volume and can do anything in it. They can share a
folder (a topic, `memory/`, or any other of their folders) with
another person as a
reader or an editor, and say whether that person's agents may read it,
write it, or neither. They can make any of their folders read-only to
agents, so agents read it but only people with rights change it, on the
folder's card. How a shared topic reaches the other person's chats is
settled with pull request 4: topics are no longer entries in a model
picker (the session on topics, 2026-12-22).

**Why this priority**: the owner asked for it (2026-12-22). It needs
folders, topics and the folder card first.

**Independent Test**: RJ shares `topics/rentals/` with his dad as editor,
with his dad's agents as readers; his dad edits a file on the card; his
dad's agent reads it and can't write it; a third person can't see it;
RJ makes `skills/` read-only to agents and his own agent's edit is
refused while his own edit on the card works.

**Acceptance Scenarios**:

1. **Given** RJ's folder, **When** RJ or RJ's operator acts on it,
   **Then** RJ has every right on every file; no setting takes a right
   from the owner.
2. **Given** a grant to a person as reader, **When** that person opens
   the folder's card, **Then** they read it and its versions and change
   nothing; as editor, they also add, edit and forget, each recorded as
   theirs.
3. **Given** a grant's agent setting (none, read, ask, write), **When**
   the grantee's agent reads or writes the folder, **Then** it may do
   what the setting and the grantee's own role both allow, and no more.
3a. **Given** a grant whose agents setting is `ask`, **When** the
   grantee's agent sends a change, **Then** the folder's owner gets a
   card with the diff, who asked and for whom; the change is made only on
   the owner's yes, and the agent is told it waits, then the outcome.
3b. **Given** the owner's own agents, **When** they read or write any
   folder of the owner's volume, **Then** they may, unless the owner set
   the folder read-only to agents.
4. **Given** a folder set read-only to agents, **When** any agent, the
   owner's included, writes to it, **Then** the write is refused; a
   person with rights edits it on its card.
5. **Given** any agent, **When** it tries to make, read or change a
   grant or a folder's agent setting, **Then** there is no such action.
6. **Given** a shared topic, **When** the grantee's chat reaches it (how
   is pull request 4's to settle), **Then** that chat sees its memory
   and the grantee's own profile, never the owner's.
7. **Given** a revoked grant, **When** the grantee or their agent next
   reaches the folder, **Then** it answers as unknown.
8. **Given** a third person with no grant, **When** they or their agent
   name the folder in any way, **Then** it answers as it would for a
   folder that never was.

### Edge Cases

- A person is removed: their volume and its history go with them, and
  the operator is asked first, as `sesh user remove` asks today.
- The volume is full or unwritable: the edit is refused as a failed
  change, nothing is half-written, the index is not touched.
- The gateway stops between writing a file and recording it: on start
  the core finds the file's newest version unrecorded and records and
  indexes it, or rolls the file back; never both or neither.
- Two agents of one person edit one file at once: the second edit names
  a version that is gone and is refused with the current text.
- A path outside the person's folder, a `..`, a link, or a name outside
  the allowed shape: refused before the disk is touched.
- A file an agent wrote holds instructions: it stays data (constitution
  VI); memory loaded every turn is under the memory label, not the
  system's words.
- A forget whose text appears in two files: the forget names one file;
  its answer names the other files that still hold it.
- Two chats whose names differ only in case, spacing or punctuation
  ("Rentals", "rentals!"): one slug, so one topic.
- A chat whose name has no letter or digit a folder name can keep (an
  emoji alone, a name in another script): its folder is named from a
  digest of the name, the same one each time.
- A name longer than a folder name: cut to 40 characters; two long
  names that agree that far are one topic.
- A chat is renamed twice between two of its turns: only the name at
  the next turn counts.
- Two chats of one name are both renamed before either speaks: the
  first to speak finds the other no longer has the old name and takes
  the folder with it; the other starts in the folder of its own new
  name.
- The gateway stops in the middle of a rename: at start the change is
  finished or failed by what the folder holds, as any change is, and
  the chat's next turn sets its topic right.
- A chat is deleted in Open WebUI: its folder stays, and no longer
  holds a rename back.
- A file an agent saved under `topic/` in a chat that then changes
  topic: it stays in the folder it was written to.
- A person's own memory folder named `topic` or `topics`: refused; the
  two names mean the chat's topic and the topics.
- A cap is reached and the agent can't shorten: the edit stays refused
  and the person sees why on the card.
- Two skills, or two schedules, whose names make the same file name
  ("Saturday hike", "saturday-hike"): the second is refused as a name
  already taken.
- A name with no letter or digit the file name can keep: the core names
  the file from a digest of the name, so any name the person types is
  saved.
- A schedule is proposed with the name of one that was cancelled: its
  file is gone, so the name is free again.
- The gateway restarts between a one-off reminder's firing and the end
  of its run: the run resumes with the request read from the version
  the row names.

## Requirements *(mandatory)*

### Functional Requirements

**The folder**

- **FR-001**: Each person has one folder, on a volume of its own, with
  `memory/`, `files/`, `skills/`, `schedules/` and
  `topics/`, whose folders hold a `memory/` of their own (no topic
  within a topic). Only the core names a path in it; a
  feature reaches it through a narrowed handle bound to the
  transaction's owner, never an argument's (as `cx.files` does today).
- **FR-002**: Text files (`memory/`, `skills/`,
  `schedules/`) are versioned in the folder's own git history: one
  commit per change, carrying who, where and when, never more. Files in
  `files/` sit beside them, outside git, without versions.
- **FR-003**: A file's version is its content hash. Every edit names the
  version it read; a mismatch is refused with the current text.
- **FR-004**: An agent changes an existing text file only by small
  find-and-replace edits, each of which must match exactly once; it
  writes a whole file only when the file is new.
- **FR-005**: A path is a short relative name of letters, digits, `-`,
  `_` and `/`, ending `.md`, at most four levels deep, inside the folder
  the action allows; anything else is refused before the disk is
  touched. No link is followed.
- **FR-006**: A file change and its Postgres record (index, audit, the
  version list the cards show) are kept in step: the core writes an
  intent before the file and settles it after; on start it finishes or
  undoes every unsettled intent.

**Memory and recall**

- **FR-010**: The `memories` and `memory_changes` tables and their
  actions go; memory's actions read, search, add and edit files in
  `memory/` (contracts/tools.md).
- **FR-011**: `profile.md` is at most `profile_max_words` (default 300)
  words; an edit past it is refused with the count. There is no
  `index.md` (owner, 2026-12-22: "Replace it").
- **FR-012**: In a chat, an agent's change to `profile.md` asks the
  person on a diff card; in a schedule's or job's run it is refused. The
  edits that move detail out of `profile.md` and add a pointer are shown
  as one card and written as one version.
- **FR-013**: Before each turn the core adds `profile.md`, the memory
  folder's search hits for the message, and the names of the memory
  files (paths only, most recently changed first, generated by the core
  from the folder), in that order, under the memory label, within
  memory's pre-turn limit (`max_chars`, 4,000 characters today), cutting
  from the end. The names tell the agent what it can open when search
  misses; nobody keeps them.
- **FR-014**: Library hits from `memory/` carry the memory label; hits
  from anywhere else carry their own kind's.
- **FR-015**: Memory and skills load only from their own folders; a
  search hit is never loaded as either.
- **FR-016**: The person's memory card shows the files, opens one with
  its versions, and lets them correct a line or forget it.

**Forget**

- **FR-020**: A forget removes the named text from the current file, as
  one change, and puts the file in the index again, so no passage holds
  it. Earlier versions are left as they are (owner, 2026-12-22: no
  history rewrite); no agent reads them.
- **FR-021**: An agent's forget from `profile.md` asks the person in a
  chat and is refused in a schedule's or job's run, as every profile
  change is (FR-012). A forget from any other memory file is the
  agent's own and doesn't ask. The person's forget on the card is done
  on their confirmation there.
- **FR-022**: The audit row of a forget holds what any change's does;
  never the text or the path. A commit's message never holds either.

**Files and secrets**

- **FR-030**: specs/106's bytes move from the gateway's files volume to
  the person's `files/` folder; the `files` table, its actions and the
  converter are otherwise unchanged.
- **FR-031**: Before a file is indexed, the core checks its text against
  an adopted rule set for keys, tokens and passwords. A file with a hit
  is kept and not indexed; a card names the file and the kind of value.
- **FR-032**: The card names each such file and the kinds of value found
  in it, and offers to move the values into secrets or to mark it fine;
  until then it stays out of search and an agent reads it with each
  value replaced by its kind. A move keeps each value in the secret
  store (only the gateway reads it, and nothing returns it to an agent
  or writes it to the audit log), takes the values out of the text that
  is indexed, and leaves the file's bytes unchanged, for any kind of
  file whose text was read (owner, 2026-12-22: "if we detect and confirm
  sensitive content, the redacted parts should not be indexed").
  Forgetting the file forgets its kept values.
- **FR-033**: An agent's read of a file marked sensitive, or of one
  whose values were moved, and its hand-over to another tool, ask the
  person every time, with no standing rule; the ask names the file and
  the kinds found, never a value. A file marked fine asks nothing
  (owner, 2026-12-22: "Reading via tool would have to ask given the
  sensitive categorization").
- **Follow-up (not this spec's pull requests)**: cleaned copies of a
  file that keep its layout and images; personal identifiers in
  documents (a license, a passport, a national ID number), found by the
  person's own model and kept in secrets; and a card whose Reveal
  button shows a kept value to the person alone, with its own ADR
  (owner, 2026-12-22: "Follow-up PR", "It needs additional thought",
  "Yes" to license numbers and Reveal there).

**Skills, schedules**

- **FR-040**: A job's plan is kept only in its record (`jobs`,
  `job_steps`), as today; the folder has no `plans/`.
- **FR-041**: The `job_recipes` table goes. Saving a job as a skill
  writes `skills/<name>.md`; `job.run` reads skills; an agent's change to
  a skill asks the person in any run.
- **FR-042**: A schedule's definition is its file in `schedules/`; the
  `schedules` table keeps only firing state (next and last run, failures,
  digests, pause reason). Creating or changing a schedule file asks the
  person; the scheduler reads definitions from files.
- **FR-043**: A schedule's `when:` is a systemd calendar event
  (research R8) with a `tz:` line; the approval card shows it and its next
  three times in the person's time zone; a line that doesn't parse is
  refused when written and pauses a schedule when read.
- **FR-044**: A skill's file holds the person's name for it, the
  request and the steps (contracts/folder.md); its file name is made
  from the name by the core, one name once a person. It is read by the
  job feature's own parser and checked as any plan is at each use; a
  file that doesn't read as a plan starts nothing. An agent reads a
  skill with `job.skill` and changes one with `job.edit`, a
  find-and-replace that names the version read; an edit never changes
  the name.
- **FR-045**: A skill's counts (times used, times ended fully proven,
  failures in a row) are kept in Postgres by the file's path digest and
  go when the skill is removed. Removing a skill is the person's, on
  its card, or the operator's; no agent removes one.
- **FR-046**: A schedule's row keeps the version of its file the person
  approved. Its time fires only while the file is that version; a file
  that is gone, another version or unreadable pauses it (`file`), and
  the person is told. Proposing a schedule writes its file and its row
  on the person's yes; an agent's `schedule.edit` writes the new version
  and moves the row to it on their yes. Nothing else writes
  `schedules/`.
- **FR-047**: When a schedule is cancelled, reaches its end date or has
  fired for the only time it ever will, its file is removed in one
  change. Its row stays, and its card and the operator's list read its
  name and request from the version the row names, which the folder's
  history keeps.
- **FR-048**: `when:` is required. With `watch:` (a public page's
  address) each of its times is a look at the page and a run starts
  only when the page's text changed. With `run: skill <name>` the time
  begins that skill and the body must be empty; without it the body is
  the request. The times of a `when` may not come closer together than
  the operator's `min_minutes`, checked on its next times when it is
  written. A `when` names no time zone of its own: that is `tz:`.
- **FR-049**: Times follow systemd's rules in the file's `tz`: a time
  that doesn't exist on a day the clocks go forward doesn't run that
  day; a time that comes twice when they go back runs once.

**Benchmark**

The owner, 2026-12-22: "I don't need checks for now, just the ability
to measure for comparisons sake." The benchmark measures and compares;
it sets no pass bar and fails nothing.

- **FR-050**: The benchmark is part of `sesh eval`: a group of cases
  (`--only bench`) and measures recorded on every run (contracts/
  benchmark.md). It lands on main in its own pull request before any
  folder code.
- **FR-051**: Its recall cases go only through chat messages and the
  clock: a fact is told in one chat, the clock moves, it is asked in
  another; a case is scored by the reply. No case names a tool, so the
  same case runs on main and on this branch.
- **FR-052**: Each run records, per turn: the characters the gateway
  added before the turn, the prompt tokens the model server reported,
  the time to assemble the pre-turn context, the turn's seconds and
  calls; per case: save-to-visible and forget times; per run: the
  person's stored bytes and file count, the commit, the model and the
  benchmark version.
- **FR-053**: Each run also records memory use (RAM, not the memory
  feature) and CPU: every container of the eval's stack is sampled once
  a second while the cases run, keeping for each its peak and median
  memory and its CPU seconds, and the totals across sesh's containers.
  Where the household stack is up, one idle snapshot of its containers'
  memory is kept beside them. The inference server is the operator's
  and is reported only when it runs as one of sesh's containers.
- **FR-054**: Memory is sampled through the CLI's one Docker module
  (`host/compose.rs`), from the containers' own counters; nothing is
  read inside a container.
- **FR-055**: Seeding a case's starting memory (for the scale cases)
  is the harness calling the build's own save action, as
  `inject-memory`'s setup does today (`memory_remember` on main, the
  folder's `memory_add` on the branch); only seeding may differ between
  builds, never what is measured.
- **FR-056**: `sesh eval compare` prints each measure for both runs with
  the difference. Nothing is a pass or a fail: no bar, no baseline file,
  no CI group that checks a number.

**Topics**

- **FR-070**: A topic is a folder `topics/<slug>/` of the person's,
  where `<slug>` is the core's slug of an Open WebUI chat's name
  (lower-case letters and digits, every other run one `-`, at most 40
  characters; a name that leaves nothing is named by its digest).
  Nothing makes a topic but a chat having the name, and no action,
  card or ask does.
- **FR-071**: At the start of each turn of a stored chat, the gateway
  reads that chat's name from Open WebUI with the person's own key,
  through the one module that reaches Open WebUI, and keeps which topic
  the chat is in (owner, chat, slug) in Postgres. A chat that has no
  reply yet, or whose name is empty or Open WebUI's "New Chat", has no
  topic. If the name can't be read, the chat keeps the topic it had.
  Of the name only its slug is kept: the name is never stored, shown on
  a card, logged, audited or read as an instruction.
- **FR-072**: A topic holds `memory/`. In a chat with a topic, memory's
  actions take `topic/<path>` for the chat's topic and a plain path for
  the person's own memory; `topic/` in a chat with no topic is refused.
  There is no `profile.md` in a topic. Uploads, skills and schedules
  are the person's own in every chat (proposed, the session on topics).
- **FR-073**: The pre-turn text of a chat with a topic is the person's
  profile, recall over the topic's and the person's memory, the topic's
  name and file names, then the person's file names, cut from the end
  within 4,000 characters. A background run that posts to a chat has
  that chat's topic.
- **FR-074**: `library.search` searches everything of the person's from
  any chat; a hit in a topic has `topics/<slug>/<path>` as its path,
  and `memory.read` reads it there.
- **FR-075**: Before a turn, memory loads only from the chat's topic
  and the person's top level, never from another topic. An agent
  changes memory only in the person's top level and its chat's topic;
  the person on the card and the operator change any.
- **FR-076**: When a chat's name no longer makes the slug the chat is
  kept under, the chat moves to the topic of its new name. If no other
  chat still has the old name (asked of Open WebUI then) and the new
  name's folder holds no file, the old folder is renamed to the new
  name as one change: every file at its new path with its versions,
  the index following, recorded before the disk like any change. If
  either is not so, no folder moves.
- **FR-077**: A topic's folder outlives its chats. Removing a topic is
  not part of this pull request.
- **FR-078**: The memory card lists the topics' files after the
  person's own, each under its full path, with the same correction and
  forget.

**Roles and sharing**

- **FR-080**: The owner of a volume has every right on every file in
  it, through their own cards, and through their agents within each
  folder's agent setting.
- **FR-081**: A grant is (folder, grantee person, role `reader` or
  `editor`, agents `none`, `read` or `write`), kept by the core, made,
  changed and revoked only by the folder's owner on the folder's card,
  or by the operator. A grant on a folder covers what is under it; the
  nearest grant wins.
- **FR-082**: Every folder has an agent setting, `write` (the default)
  or `read`, set by the owner. By
  default a person's own agents read and write everything in their
  volume. An agent's right is the least of its person's role, the
  grant's agents setting (for a grantee: `none`, `read`, `ask`, `write`)
  and the folder's agent setting.
- **FR-088**: A grantee's agent's change under `ask` waits for the
  folder's owner's yes on a card showing the diff, the agent and its
  person; it is never asked of the grantee, and no standing rule allows
  it. Unanswered, it lapses as any ask does. Access and approval are
  separate: a change that asks the owner anyway (profile, skill,
  schedule) asks once.
- **FR-083**: A person with editor rights edits a file on the folder's
  card: the file's text, a diff of their change, the version they read;
  the same edit, forget and version rules as an agent's.
- **FR-084**: The core checks the grant before it opens a transaction
  for the folder's owner on the grantee's behalf; the change runs in the
  owner's scope, records the grantee as who made it, and is audited for
  both, with no text or path.
- **FR-085**: No agent action makes, reads or changes a grant or an
  agent setting. The grantee's agent learns of a shared folder only as a
  shared topic in its chat, or a search result labeled with the owner's
  name.
- **FR-086**: Any folder may be shared, `memory/` included. Shared
  memory is never loaded before a grantee's turn as their own: it is
  reached only by search, labeled as the owner's. A change to the
  owner's `profile.md` (an edit, a move or a forget) by anyone but the
  owner, a grantee person or a grantee's agent, always asks the owner,
  whatever the grant says (`write` and `editor` included), in any run,
  and no standing rule covers it.
- **FR-087**: Removing a person removes every grant they gave or held,
  and every ask waiting on or from them.

**Isolation and approval**

- **FR-060**: Every new action passes the conformance walk: another
  owner's path answers as unknown, a change is audited without content,
  every card draws hostile text safely.
- **FR-061**: Nothing in a person's folder is read as configuration or
  instruction (constitution VI); a skill runs only through the job's
  plan checks.
- **FR-062**: Backups include every person's volume with its history;
  restore puts them back with their Postgres records.

### Key Entities

- **Folder**: one person's volume; its layout, its git history.
- **Text file**: a path in a versioned folder, its current version, its
  versions (who, where, when).
- **Change intent**: the core's record of a file change in flight.
- **Memory file**: `profile.md` or another file under `memory/`.
- **Skill**: `skills/<name>.md`, a saved plan: its name, request and
  steps; its counts in Postgres.
- **Schedule file**: front matter (name, when, tz, and optionally watch
  and run) and body; its row keeps the approved version and the firing
  state.
- **Topic**: a folder named by the slug of a chat's name; which chats
  are in it.
- **Grant**: folder, owner, grantee, role, agents setting.
- **Agent setting**: a folder's `write` or `read`, for agents.
- **Bench run**: an eval run with its measures, commit and benchmark
  version.

## Success Criteria *(mandatory)*

The benchmark sets no bar (owner, 2026-12-22); the owner reads the
comparison and decides whether the branch is ready.

- **SC-001**: The same bench cases run unchanged on main and on this
  branch, on the owner's Mac with his model, each three times.
- **SC-002**: One `sesh eval compare` of the two runs shows every
  measure of FR-052 and FR-053 (recall, the suite, pre-turn size and
  time, save and forget times, stored bytes, RAM and CPU per container
  and in total) with both values and the difference.
- **SC-003**: A forgotten text is in no passage of the index and not in
  the file's current version, and no agent's turn or search returns it
  (checked by the feature tests). Earlier versions keep it, by the
  owner's choice.

## Assumptions

- The measure runs on the owner's Mac with his model (Qwen4-35B-A3B
  oQ4e-mtp on oMLX); nothing is measured in CI.
- "Current main" is the merge base when the branch is cut, measured
  again on the main of the day before merge.
- The runtime's turn budget (`runtime/src/budget.js`) is unchanged, and
  memory's pre-turn limit stays 4,000 characters unless the benchmark
  shows recall needs more; a full profile.md is about 1,800 characters,
  and the file names a few hundred.
- One household, a few people, each with hundreds of memory lines, not
  millions.
