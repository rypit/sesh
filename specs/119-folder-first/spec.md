# Feature Specification: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Feature Branch**: `claude/project-thread-vxr6n2`

**Created**: 2026-12-24

**Status**: Draft

**Input**: The owner, 2026-12-24, in the sesh channel, after a morning's
field study of how Meta's Muse keeps its memory and runs its scheduled
work: "my vision for sesh is that its folder structure should be the
primary way it stores and remembers things. I want it to work like
muse." And, on how to get there: "Start from main. Question is whether
we should start a spec fresh based on muse and our research rather than
what already exists, then compare deltas with the existing spec and see
what should be brought over." Earlier the same morning, in the research
thread: "It seems from my pov that the memory capability is
foundational", and of Muse's way (a schedule is a time and a brief, and
what a run knows or remembers is a file): "I think this approach is the
one to go for". From before: "A schedule is just a thing to do at a
time. What is done could be a simple execution, or a longer defined
complex task."

This spec was first written from the research and from sesh as it
stands on main, not from the earlier folder store spec (specs/108).
The two were then compared, the differences were put to the owner, and
he chose (Clarifications, the sessions after the first). Where his
choice was the earlier spec's (git history in each folder, a forget
that is a plain edit, a calendar line for a schedule's time), this
spec now says so; what that spec built is ported from its branch, not
merged.

What the research found, in one paragraph. Muse's memory is plain
markdown files: one short long-term file that is in front of the agent
in every session, a page for each person and each subject with an
index, and a note for each day that serves as the ledger. A scheduled
job is one file: a header that says when, and a brief that says what to
do. The scheduler fires it, a fresh run follows the brief, and the run
carries nothing over except a state file the brief names, which it
reads first and updates after. The files are the truth and a search
index is built over them. Muse's own summary: "runtime provided the
alarm clock and the legs, markdown provided the instructions and the
memory".

What this spec holds: each person has a folder of plain files that sesh
keeps as the truth of what it knows about them and of what it has been
asked to do on a schedule. The folders are directories on the gateway's
one volume, and each is its own git repository, so every change is a
commit. Memory is files in it. A schedule is a file
in it, a time and a brief, with a state file its runs read first and
update after and a log of every run. A plan the person saved to use
again, today's recipe, is a file in it too, a skill. The person can
read every file,
correct it, see how it changed and take a change back. What Muse leaves
to an instruction in a brief (which file a run may write, where a fact
came from, what happens after two failed checks), sesh's gateway
enforces and records itself.

## Clarifications

### Session 2026-12-24

Asked and answered in the owner's absence, from what he has said, the
research and the code on main, before specs/108 was read. The
comparison that followed found twelve places where the first draft
departed from what he had settled on 2026-12-22; those are put right
in the sessions below. These five stand: he confirmed the fifth in
words, and the fourth's rule for a run, and has overturned none.

- Q: When the agent changes the long-term file in a chat, does the
  person say yes first, as for a profile change today, or does the
  agent write it freely, as Muse's does? → A: The person says yes
  first, on a card that shows the lines before and after. The file is
  read into every turn, so a line slipped into it by something the
  agent read would steer every later turn; that is why the profile
  asks today (specs/071). Pages and the day's note do not ask (FR-011,
  FR-012).
- Q: Does this spec bring in something that groups schedules, their
  state and their documents into one piece of work, as Muse's goals
  do? → A: No. The owner had sesh's earlier goal feature removed
  ("polluting our current approach") and deferred topics ("Topics can
  be deferred for now"). Each schedule's own place in the folder holds
  its state and log, and one schedule may run at several times of day
  so one watch needs one schedule (FR-022, FR-031, Assumptions).
- Q: Who writes a run's section in the day's note: the gateway, from
  its record of the run, or the agent? → A: The gateway. About half of
  the sources Muse's entries cite are its own messages; sesh already
  records what each run did and how each outside change ended
  (constitution XI), and a section written from that record cannot be
  talked into saying something else (FR-041 to FR-043).
- Q: Does anything write a person's memory when nobody is in the
  chat, beyond a run adding to the day's note, as Muse's seven
  background jobs do? → A: Not in this spec. That is the parked work
  on dated facts and "dreaming" (specs/109), which the owner said
  should "wait until file based memory etc land". The lists of pages
  need no model: the gateway writes them from the pages' headers
  (FR-014, FR-018, Assumptions).
- Q: Do recipes, a job's plan and the files a person sends move into
  the folder in this spec? → A: No. The research studied memory and
  scheduled work, and this spec holds those. The others stay where
  they are on main; whether they move is the owner's to choose from
  the comparison with specs/108 (FR-045, Assumptions). He has since
  chosen: recipes move in, as skills; files stay out (the last
  session below).

### Session 2026-12-24, the owner's answers

Put to the owner one at a time after the comparison with specs/108,
and answered by him in the sesh channel (times are his, US Eastern).

- Q: Does this spec hold memory and schedules only, or also the files
  a person sends, skills, topics and sharing, as specs/108 did? → A:
  "Memory, schedules first" (3:14 PM). Topics stay deferred and
  sharing is left for later. Later the same day he brought skills
  into this spec and left files out of it (the last session below;
  FR-045, Assumptions).
- Q: Where does a person's folder live, and how is its history kept? →
  A: "One volume, a folder each, each folder its own git repo" (3:19
  PM). A folder is a directory on the gateway's one volume, not a
  volume of its own as he chose on 2026-12-22; and its history is git,
  one commit a change, as he chose then, not records in the database
  as this spec first had it (FR-001, FR-004, FR-005, SC-011).
- Q: Should sesh keep a note for each day, as Muse does? → A: "In a
  daily-notes folder" (3:20 PM). Yes, and the folder is named
  `daily-notes` (FR-009, User Story 5).
- Q: What may a background run write when nobody is there? → A: "Only
  the note and its state" (3:21 PM): entries in the day's note and its
  own schedule's state, and the gateway refuses anything else. This
  replaces the earlier spec's rule, where a run could change any
  memory file but the profile (FR-018, FR-033, SC-008).
- Q: How does the agent save to memory: one call, or find-and-replace
  edits that name the version of the file they read? → A: "One save
  call" (3:22 PM). The agent's one call adds an entry or replaces the
  entry it restates and carries no version. The person's own edit and
  a change to a schedule still name the version they were made
  against (FR-011, FR-019, FR-027).

The owner also asked for a note (3:23 PM): "effectively sesh will need
access to chat history for this to be effective". sesh keeps no
conversations today. It is named under Assumptions as the first thing
this spec leaves out, and nothing here builds it.

### Session 2026-12-24, the owner's choices of 2026-12-22, kept

Three places where the first draft departed from what the owner
settled for specs/108. He was told they would be kept as he chose
them, and did not ask otherwise.

- Q: Does a forget also remove the words from the folder's history? →
  A: No. "I don't think we need to rewrite history when a file is
  forgotten", "Or a memory for that matter" (owner, 2026-12-22). A
  forget is a plain edit: the words leave the file and search at once,
  so no agent is given them or finds them again; earlier versions and
  backups keep them (FR-017, SC-004).
- Q: How does a schedule's file say when it runs? → A: "systemd
  calendar" (owner, 2026-12-22): systemd's calendar format, with the
  time zone on a line of its own, in place of the three plain lines
  the first draft had. This spec first allowed one such line a
  schedule; the owner then chose several (the last session below). A
  schedule whose lines name single moments only is a one-off (FR-022,
  FR-023).
- Q: Must recall be at least as good as today's for this to be done? →
  A: No bar. "I don't need checks for now, just the ability to
  measure" (owner, 2026-12-22). The benchmark is run on main and on
  this change and the two are set side by side (SC-002).

### Session 2026-12-24, after the owner's answers

Asked and answered in the owner's absence, from his answers above and
from specs/108. Each is listed for him with the revised spec, and he
can overturn any.

- Q: Are a person's files plain files on the server with the git
  history beside them, or kept only inside git, as the earlier branch
  kept them? → A: Plain files, with the history beside them. "Its
  folder structure should be the primary way it stores and remembers
  things" asks for files that can be opened; the commit follows the
  file. A file the operator changes by hand is taken in as a commit
  marked as made outside sesh (FR-001, FR-020).
- Q: What is the file read into every turn called, and how long may it
  be? → A: `MEMORY.md`, Muse's name, at the size the owner set for
  the profile on 2026-12-22, about 300 words (FR-013).
- Q: How is the folder laid out? → A: Memory under `memory/`
  (`MEMORY.md`, `people/`, `subjects/`, `daily-notes/`) and schedules
  under `schedules/`. A page for a subject is under `subjects/`, so
  the name `topics/` stays free for the deferred topics, and the top
  level stays free for files and skills when they are ported. That
  `daily-notes` sits under `memory/` is this answer's, not the
  owner's words (FR-009).
- Q: Are a schedule's last day, where its results go and whether it is
  paused in its file or in the gateway's record? → A: In the record,
  as specs/108 proposed. The file says only what runs and when (its
  name, its calendar line, its time zone, its brief); the rest are the
  person's choices on its card, as today (FR-021).
- Q: Does the card that asks for a schedule show when it will next
  run? → A: Yes, its next three times in the person's time zone, as
  specs/108 has it, so the yes is to what will happen and not to a
  line of calendar format (FR-024, FR-027).

### Session 2026-12-24, the owner on User Story 3

Asked by the owner on reading the revised spec, and answered by him
(3:55 and 3:58 PM, US Eastern).

- Q: A person asks for times a single calendar line cannot hold
  together, "like 5:30 am, 9;45 am, noon, 3pm and 6:12pm" (the
  owner's example): is that one schedule or several? → A: "Several
  lines". A schedule's file may say when in more than one calendar
  line, as a systemd timer may; it is still one schedule, with one
  brief, one state and one log, and it runs at every time any of its
  lines names. His example is four lines: `05:30`, `09:45`,
  `12,15:00` and `18:12`. One line stays the usual case ("if the
  schedule can be represented easily on one line, it can be"). The
  card shows every line and the next three times over all of them
  (FR-022 to FR-024, User Story 3 scenario 3).

### Session 2026-12-24, the owner on files and skills

The owner asked what files and skills would entail and said "I'd like
to include it in the spec" (4:42 PM, US Eastern). He was told, and
answered (4:46 PM). The first bullet is his; the three after it were
asked and answered in his absence, from that answer, his earlier ones
and specs/108, and he can overturn any.

- Q: Do skills and the files a person sends both come into this
  spec? → A: "Skills should come in, files are different than what we
  have been working on". Skills are in (User Story 6, FR-046 to
  FR-053). Files a person sends, and the rules for a file that looks
  sensitive, stay out and stay where they are on main (FR-045,
  Assumptions).
- Q: What is a skill? → A: What a recipe is today, as a file: a plan
  the person saved from a job that finished with every step proven,
  under a name they gave it, in `skills/` at the top of their folder.
  The name "skill" and the folder are specs/108's. A job's own plan
  stays in the job's record ("Drop plans/", owner, 2026-12-22)
  (FR-046, FR-047, FR-051).
- Q: How does an agent change a skill? → A: Only in a chat, by one
  call that says the plan again as it should be, and only on the
  person's yes to a card that shows the difference. This follows "One
  save call"; specs/108 gave the agent find-and-replace edits that
  name a version. No background run changes a skill, a running job
  included, which follows "Only the note and its state" (FR-049,
  FR-051).
- Q: A schedule begins a skill without asking again. What if the
  skill's file changed? → A: A change made through sesh carries the
  person's yes or is their own edit, and the schedule goes on. A file
  changed any other way is not begun by a schedule until the person
  has approved it, as for a schedule's own file (FR-053).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - What sesh knows about a person is files in their folder (Priority: P1)

A person tells their agent that they keep Friday afternoons free, that
their sister's birthday is in March, and that the plumber said he would
call back next week. Today each of these becomes a short row in a
table the person can see only through one card. With this change each
becomes a line in a file in the person's own folder.

The folder has four kinds of memory file:

- **The long-term file** (`memory/MEMORY.md`): the few lasting facts,
  preferences and commitments that should be in front of the agent in
  every turn, grouped under headings, kept short on purpose (about 300
  words). It takes the place of today's profile.
- **A page for a person** (`memory/people/<name>.md`): what sesh knows
  about someone in the person's life, under a header with their name,
  a one-line summary and other names they go by.
- **A page for a subject** (`memory/subjects/<subject>.md`): the
  detail on one subject, such as a house move or a hobby, under a
  header with a one-line summary.
- **A note for a day** (`memory/daily-notes/<date>.md`): the day's
  ledger. Raw day-to-day detail goes here first, each entry with its
  time.

An entry is one short line. The agent saves one with a single call
that says the entry and, if it belongs on a page or in the long-term
file, where; it never reads a file first or names a version of it.
When the agent saves one, the gateway
writes it into the file and stamps it with the day and where it came
from: the person's chat, a scheduled run, a job, the person's own edit
or the operator. The agent never types that stamp, so a page the agent
read cannot pass itself off as something the person said.

In a chat, the agent adds to the day's note, to a person's page and to
a subject's page without asking. A change to the long-term file waits
for the person's yes on a card that shows the change, as a change to
the profile does today, because that file is read into every turn. A
correction replaces the earlier entry where it stands, and the file's
history keeps what it replaced.

Before each turn the gateway puts in front of the agent, as notes and
never as instructions: the long-term file, whole; the list of the
person's pages with each one's summary; and the entries a search finds
for what the person just said. The agent can also search the memory
files itself, and a result names its file and line, so the agent can
open that file and read around it.

Each list of pages (`memory/people/INDEX.md`,
`memory/subjects/INDEX.md`) is written by the gateway from the pages'
own headers whenever a page changes. Nobody edits it, so it is never
out of step with the pages.

**Why this priority**: the owner called memory foundational, and the
research bears him out: in Muse a schedule's state, a run's record and
recall are all the same thing, a file. Nothing else in this spec can be
built until a person's folder exists and memory lives in it.

**Independent Test**: in a chat, tell the agent a lasting preference, a
fact about a person and a detail about today. Open the person's folder:
the day's detail is a line in today's note, the fact is on that
person's page, and the preference is in the long-term file once the
person said yes. Each line carries its day and "from your chat". Start
a new chat days later and ask about each: the agent answers, and the
gateway's notes for that turn show the long-term file, the list of
pages and the entries found.

**Acceptance Scenarios**:

1. **Given** a person with no folder yet, **When** their agent first
   saves something, **Then** the folder exists with a long-term file,
   and the entry is a line in the file it belongs to.
2. **Given** an agent in a chat, **When** it saves a detail without
   saying where, **Then** the entry goes to today's note with its time
   and where it came from, and the person is asked nothing.
3. **Given** an agent in a chat, **When** it saves an entry to the
   long-term file, **Then** the person is asked on a card that shows
   the file's lines before and after, and nothing is written until
   they say yes.
4. **Given** an agent in a chat, **When** it saves a fact about a named
   person who has no page, **Then** a page is made for them with a
   header, the entry is added, and the list of people shows the page
   with its summary.
5. **Given** an entry the person now says is wrong, **When** the agent
   corrects it, **Then** the new line stands where the old one stood,
   the old line is no longer in the file, and the file's history shows
   the change with its day and where it came from.
6. **Given** a chat turn, **When** the gateway prepares it, **Then**
   the agent is given the long-term file whole, the lists of pages with
   their summaries, and the entries found for the person's message,
   all under the gateway's heading for notes that are not instructions,
   and all within the room memory has before a turn today.
7. **Given** an agent that searches memory, **When** results come back,
   **Then** each names its file and its line, and the agent can read
   that file, a part at a time.
8. **Given** a long-term file at its limit, **When** an entry is
   offered to it, **Then** it is refused in words that say the file is
   full and that the detail belongs on a page with a pointer left
   here, and nothing is dropped from the file to make room.
9. **Given** an entry saved from a scheduled run or a job, **When**
   the gateway later gives it to the agent before a turn, **Then** it
   is marked as having come from that run, not from the person.
10. **Given** two people's agents, **When** one asks for a file by a
    path that leads into the other's folder, by any spelling,
    **Then** the call is refused and audited, and nothing is read.

---

### User Story 2 - The person reads their folder, corrects it, takes a change back and has sesh forget (Priority: P1)

A person opens their folder page from the chat or from a link the
operator prints. It lists their files by kind. They open the long-term
file and read exactly what their agent is given before every turn.
They see a line that is wrong and fix it there; their own edit asks
nobody. They open a page's history and see each change with its day,
where it came from and what the lines were before and after, and they
put an earlier version back. They select an entry and choose to forget
it: it leaves the file and search at once, so no agent is given it or
finds it again. The folder's history still holds the earlier version,
as a backup taken before does; history is not rewritten for a forget.

The history is the folder's own git history: each change is one
commit, and an operator can read it on the server with an ordinary
git.

**Why this priority**: Muse's claim for plain files is that "you or I
can open the file and see exactly what the last check believed and
when". That holds for sesh only if the person can in fact open every
file. It is also what makes it safe to let a small local model edit
memory: a wrong edit is seen and undone. A forget takes the words from
everything an agent is given, which is what it is for; the owner chose
not to rewrite history for it (2026-12-22).

**Independent Test**: save entries from a chat, open the folder page,
edit one line, open that file's history and restore the version before
the edit: the file reads as it did. Forget an entry: its words are in
no file as it now stands and in no search result, and a new chat is
given nothing of it; the file's history shows the forget as a change;
the audit log says an entry was forgotten, when and by whom, and not
what it said.

**Acceptance Scenarios**:

1. **Given** a person's folder, **When** they open their folder page,
   **Then** every memory file and every schedule's files are listed,
   and each opens as the text the agent is given. No file of sesh's
   about them is hidden from them.
2. **Given** a file the person is reading, **When** they change a line
   and save, **Then** the file changes without an ask, the change is in
   its history as the person's own, and search finds the new words. If
   the file changed after they opened it, their save is refused and
   they are shown the file as it now stands.
3. **Given** a file changed five times, **When** the person opens its
   history, **Then** they see the five changes, newest first, each with
   its day, where it came from, and the lines before and after.
4. **Given** an earlier version, **When** the person puts it back,
   **Then** the file reads as that version did, and putting it back is
   itself a change in the history.
5. **Given** an entry, **When** the person forgets it on the page, or
   the agent forgets it in a chat at their word, **Then** it is in no
   file as it stands and in no search result, no agent is given it
   again, the audit log records that an entry was forgotten without
   its words, and the forget is one more change in the file's history,
   which still holds the version before it.
6. **Given** an entry in the long-term file, **When** the agent asks to
   forget it, **Then** the person is asked first, as for a profile fact
   today.
7. **Given** the search index has been lost or is out of step,
   **When** the operator rebuilds it, **Then** it is rebuilt from the
   files alone and search answers as before.
8. **Given** a file the operator changed on the server, outside sesh,
   **When** sesh next checks the folder, **Then** the change is taken
   as the file's text, recorded in its history as made outside sesh,
   and search follows it.
9. **Given** a backup taken and restored, **When** the person opens
   their folder page, **Then** their files, their histories and their
   schedules are as they were when the backup was taken.
10. **Given** a person's folder on the server, **When** the operator
    reads its history with an ordinary git, **Then** each change sesh
    made is one commit with its time and fixed words saying what kind
    of change it was and where it came from, and no commit's message
    holds a file's words or a path.

---

### User Story 3 - A schedule is a file: a time and a brief (Priority: P1)

A person asks their agent to check the repair shop's status page for
their bike four times a day until it is ready. The agent proposes a schedule. The person sees
a card with its name, when it runs, and its brief set out in parts:
what to do each time, what to keep from one time to the next, what
counts as a change worth telling, what is not a finding, and when the
work is finished. They say yes, and the schedule becomes a file in
their folder (`schedules/<name>/schedule.md`): a header that says its
name and when, and the brief as its body, word for word what they
approved.

The header says when in systemd's calendar format, with the time zone
on a line of its own: `Mon..Fri 07:00` for weekday mornings, `*-*-*
08,12,16,20:00` for four times a day, `*:0/30` for every half hour,
`2026-12-31 09:00` for one moment. One line is the usual case. Times
that one line cannot hold together, such as 5:30, 9:45, noon, 3 PM and
6:12 PM, take a line each (`05:30`, `09:45`, `12,15:00`, `18:12`), and
are still one schedule: it runs at every time any of its lines names.
A schedule whose lines name single moments only is a one-off, a
reminder or a check-in: it fires at each and is then filed with the
ended schedules. Because a calendar line is not something a person
reads at a glance, the card shows under the lines the next three times
the schedule will run, in the person's time zone.

The brief is the whole of what a run is told to do, so the agent is
taught how to write one. sesh gives it a short guide: say what is
checked, name what to keep, keep quiet when nothing changed, treat a
page that could not be read as no finding at all, and say when the
work is finished. The guide gives the pattern and the agent supplies
the detail for the case.

A schedule's brief or time changes only with the person's yes. In a
chat the agent can propose a change, and the person sees what would
change before it does. The person can change it themselves on their
folder page. A run can never change its own schedule or any other, and
neither can anything a run read. When a schedule ends (by the person,
by its last day, or because a one-off fired) its files are kept,
filed under ended schedules, so its log can still be read.

**Why this priority**: it is the owner's own definition, "a schedule is
just a thing to do at a time", made literal, and it is what the
research found in every one of the 26 job files read. It also undoes a
limit on main, where a schedule's request can never be changed and a
reminder for one moment cannot be made.

**Independent Test**: ask the agent for a daily check and approve the
card: a schedule file exists whose body is the brief shown on the card,
and the next run is told that brief word for word. Ask for a reminder
at one moment: it fires once and its files move to the ended
schedules. Ask the agent to change the daily check's time: a card
shows the old and new line and the next three times after the change,
and the file changes only on yes. Have a scheduled run try to change a
schedule: it is refused.

**Acceptance Scenarios**:

1. **Given** an agent in a chat, **When** it proposes a schedule,
   **Then** the person is asked on a card that shows its name, when it
   runs (each calendar line, and the next three times over all of
   them in their time zone) and until when, where results go, and the
   brief whole with its parts under their own labels, and the card
   fits one phone screen with the long parts folded. A proposal with a
   line that is not a calendar line, whose lines never come, or whose
   times come more often than the operator's shortest interval is
   refused before anyone is asked.
2. **Given** the person's yes, **When** the schedule is made, **Then**
   a file exists in their folder whose body is the brief as shown, and
   the schedule runs at its times.
3. **Given** a proposal for several times of day, **When** it is
   approved, **Then** it is one schedule with one brief and one state,
   not one schedule for each time: one calendar line where one line
   can say the times (`*-*-* 08,12,16,20:00`), and a line for each
   where it cannot (5:30, 9:45, noon, 3 PM and 6:12 PM are `05:30`,
   `09:45`, `12,15:00` and `18:12`). A time two lines both name runs
   once.
4. **Given** a proposal whose line names one moment, **When** that
   moment comes, **Then** it runs once; if sesh was not running then,
   it runs late, once; afterwards it is filed under ended schedules.
5. **Given** a schedule, **When** the agent proposes a change to its
   brief or time in a chat, **Then** the person sees what would change
   on a card, with the next three times if the time changes, and the
   file changes only on their yes; if the file changed after the card
   was made, the yes changes nothing and they are asked again; a run
   already under way keeps the brief it started with.
6. **Given** a scheduled run or a job's run, **When** it tries to
   make, change, pause or end any schedule, **Then** it is refused.
7. **Given** a schedule file whose brief or time was changed outside
   sesh, **When** its next time comes, **Then** it does not run on the
   changed text until the person has seen the difference and said yes;
   until then the person is told once that it is waiting.
8. **Given** a schedule that ends, **When** the person opens their
   folder, **Then** its file, state and log are under ended schedules,
   readable, and it runs no more.
9. **Given** the tool an agent uses to propose a schedule, **When**
   its words are read, **Then** they teach the parts of a brief and
   how to write a calendar line, and they and the rest of the tool
   list still fit a turn on the smallest model sesh supports.
10. **Given** a schedule whose time falls in an hour the clocks skip
    or repeat, **When** that day comes, **Then** a skipped time does
    not run that day and a repeated one runs once, as systemd does.

---

### User Story 4 - A run reads its schedule's state first, updates it after, and leaves a line in the log (Priority: P2)

The repair check runs at noon. It starts fresh, as every scheduled run
does: it has the brief, the person's long-term file and the lists of
pages, and no conversation. With this change it also has what the last
run left: the schedule's state file (`state.md`), which holds the few
things the brief said to keep, such as the status line and its date,
and the newest lines of the schedule's log.
The gateway hands these to the run in its first message, so the run
does not have to remember to open them and never has to read a long
file.

The run reads the status page with the agent's browser and ends in
exactly one of four ways:

- **Nothing changed**: it says so, and nothing is posted.
- **Something changed**: it writes the new state and tells the person
  exactly what changed.
- **Could not check**: the page would not load or a read failed. This
  is not a finding. The state is left as it was, and stale data is
  never reported as current.
- **Finished**: the bike is ready. It tells the person, and says the
  schedule's work is done.

Whatever the outcome, the gateway itself adds a line to the schedule's
log (`log.md`), newest first: the time, the outcome, whether the
person was told, and the run's one-line summary. A run cannot write or
change the log. After two runs in a row that could not check, the
gateway tells the person once. When a run says the work is finished,
the person is offered a button to end the schedule; the run cannot end
it.

A run may write two things and no more: its own schedule's state, and
entries in the day's note. It cannot change the long-term file, a
page, a schedule's brief, another schedule's state, or any log.

**Why this priority**: this is the gap ADR 0112 left open when the
page watcher was removed: "a run starts fresh and keeps nothing". In
the one two-week watch of Muse's that was studied, 43 of 60 checks
found nothing, 15 found something and 2 failed, and what made that
work was one small file read first and updated after. It comes after the first three stories
because it needs the folder and the schedule file to exist.

**Independent Test**: approve a schedule that checks a page the test
controls. Run it four times: the page unchanged, then changed, then
unreadable, then showing the end condition. The log has four lines,
newest first, with the four outcomes. The person was told at the
second and fourth runs only. The state after the third run is what the
second run wrote. After the fourth, the schedule's card offers to end
it. Then make the page unreadable twice in a row: the person is told
once.

**Acceptance Scenarios**:

1. **Given** a schedule with a state file, **When** its run starts,
   **Then** the run's first message holds the brief, then the state
   and the newest log lines, marked as what earlier runs left and as
   data, not instructions, and their size is capped so the run fits
   the smallest model sesh supports.
2. **Given** a schedule's first run, **When** it starts, **Then** it is
   told there is no state yet.
3. **Given** a run that finds nothing changed, **When** it ends,
   **Then** nothing is posted, the state is as it was, and the log has
   a line for the run saying nothing changed.
4. **Given** a run that finds a change, **When** it ends, **Then** the
   state file holds what the run wrote, the person is told, and the
   log line says a change was found and the person was told.
5. **Given** a run that could not check, **When** it ends, **Then**
   the state is as it was, nothing is posted, and the log line says
   the check could not be made; it is never recorded as nothing
   changed.
6. **Given** two runs in a row that could not check, **When** the
   second ends, **Then** the person is told once, in the gateway's
   words, and not again while the failures go on.
7. **Given** a run that says the work is finished, **When** it ends,
   **Then** the person is told and offered to end the schedule, and
   the schedule goes on running until they do, or until its last day.
8. **Given** a run that broke, was cut short or gave way to a chat,
   **When** it ends, **Then** the state is as it was and the log line
   says how the run ended.
9. **Given** a scheduled run, **When** it tries to write the long-term
   file, a page, any schedule file or any log, or the state of another
   schedule, **Then** it is refused and the refusal is audited.
10. **Given** a schedule that has run for weeks, **When** the person
    opens it, **Then** they can read its whole log, and its card shows
    its last few runs and their outcomes.
11. **Given** a schedule whose file names a skill in place of a brief,
    **When** it runs, **Then** it begins the skill's job as a recipe's
    is begun today, and the log has a line for it.

---

### User Story 5 - The day's note is the ledger of what sesh did (Priority: P3)

A person asks, in a chat on Thursday, "what did you do for me on
Tuesday?". Their agent finds Tuesday's note. In it are the entries the
agent saved that day and, in the gateway's own words, a section for
each run that did something: the scheduled check that found a change
at noon, the job that finished at three, the mail that was sent on the
person's yes. Each section has its time and what started it.

The gateway writes these sections from its own record of the run, not
from what the model says it did. A run that found nothing leaves no
section in the day's note; its line is in its schedule's log.

**Why this priority**: in Muse the daily note is the ledger and holds
four fifths of everything it remembers. It is third because sesh
already records each run and the first four stories work without it;
what this adds is that the record becomes something the person can
read and the agent can recall.

**Independent Test**: in one day, save an entry from a chat, let a
schedule find a change, and approve an outside change in a chat. Open
that day's note: it holds the entry and two sections in the gateway's
words, in order of time. Ask the agent in a new chat what happened
that day: it answers from the note.

**Acceptance Scenarios**:

1. **Given** a background run that told the person something or
   changed something, **When** it ends, **Then** the day's note has a
   section with its time, what started it and its outcome, written by
   the gateway from its record.
2. **Given** a chat run that made a change outside sesh on the
   person's yes, **When** the change is settled, **Then** the day's
   note has a line for it with how it ended: made, not made or
   unknown.
3. **Given** a run that found nothing, **When** it ends, **Then** the
   day's note has no section for it.
4. **Given** a section the gateway wrote, **When** the agent tries to
   change or remove it, **Then** it is refused; the person can.
5. **Given** a section in a day's note, **When** it is read, **Then**
   it holds no secret value and nothing the audit log would not hold
   about the same run beyond the run's own summary.

---

### User Story 6 - A plan the person saved is a skill: a file they can read and change (Priority: P2)

A person's agent works through a job: find the weekend's forecast, ask
which trail, wait for Friday evening's update, put the hike on the
calendar. It ends with every step proven, and the job's card offers to
save the plan. The person types a name, "Saturday hike". Today that
makes a recipe, a row that can be run again and never changed. With
this change it makes a skill: a file in their folder
(`skills/saturday-hike.md`) with its name, the request in the person's
words, and the steps, each on a line a person can read.

The person opens the skill on its page and sees the plan as their
agent will be given it. They can change a step there; their own edit
asks nobody. In a chat their agent can propose a change, "wait for
Thursday's forecast instead", by saying the plan again as it should
be: the person sees a card with the lines that would go and the lines
that would come, and the file changes only on their yes. Either way
the history keeps the plan as it was, and they can put it back.

Starting a skill asks the person every time, with the plan as it
stands shown on the card, as starting a recipe does today. Each time
it is used the file is read strictly and checked as a new plan would
be, for the agent that asked: a file that is not a plan starts
nothing. A schedule can run a skill in place of a brief; because a
schedule begins it without asking again, it begins it only at a
version the person made or approved.

A job's own plan stays in the job's record, as today, and a running
job writes nothing in the folder but its entries in the day's note.

**Why this priority**: the owner asked for skills in this spec. A
skill is the third thing sesh is asked to do again, after memory and
schedules, and a schedule can name one, so the three belong in one
folder under one set of rules. It is second priority because memory
and schedules work without it: until it is built a schedule can still
run a recipe.

**Independent Test**: finish a job whose steps are all proven and
save it as a skill: a file exists whose steps are the job's. Ask the
agent to run it: the card shows the plan from the file. Ask the agent
to change a step: a card shows the difference and the file changes
only on yes. Edit the file by hand on the server so it is no longer a
plan: running it starts nothing and asks nobody. Put the earlier
version back: it runs.

**Acceptance Scenarios**:

1. **Given** a job that ended with every step proven, **When** the
   person saves it under a name on its card, **Then** a skill file
   exists in their folder with that name, the request and the steps,
   and asking the agent to run it starts it as a recipe is started
   today.
2. **Given** a job in progress, **When** a step changes state,
   **Then** nothing is written in `skills/` and no plan file is
   written anywhere in the folder; the plan is the job's record.
3. **Given** a skill, **When** an agent asks to run it, **Then** the
   person is asked every time on a card showing the plan as the file
   has it now, with no standing rule.
4. **Given** an agent in a chat, **When** it proposes a change to a
   skill, **Then** the person sees the lines that differ on a card and
   the file changes only on their yes; if the file changed after the
   card was made, the yes changes nothing and they are asked again.
5. **Given** a proposed change that would leave a file that is not a
   plan (a step with no kind, a tool that is not the agent's, another
   name), **When** it is offered, **Then** it is refused before anyone
   is asked and the file is as it was.
6. **Given** a background run, a running job among them, **When** it
   tries to make, change or remove a skill, **Then** it is refused and
   the refusal is audited.
7. **Given** a skill's file that no longer reads as a plan, **When**
   an agent asks to run it or a schedule's time comes, **Then**
   nothing starts and nobody is asked; the person is told on the
   skill's page what does not read.
8. **Given** a skill the person edits on its page, **When** they save,
   **Then** it changes without an ask if it still reads as a plan and
   is refused with the reason if it does not, and its history shows
   the change as theirs.
9. **Given** a schedule that runs a skill, **When** the skill's file
   was changed outside sesh, **Then** the schedule does not begin it
   until the person has seen the difference and approved it, and they
   are told once that it waits.
10. **Given** a skill the person removes on its page, **When** they
    confirm, **Then** its file is gone from the folder (its history
    keeps what it said), its counts go, the jobs it started carry on,
    and a schedule that runs it is paused at its next time and the
    person is told.
11. **Given** a second skill saved under a name already taken,
    **When** the person saves it, **Then** it is refused with words
    that say the name is taken; a name is used once a person.

---

### Edge Cases

- **Two writers at once.** A chat and a background run both add to
  the day's note in the same second: both entries are in the file, in
  order, and neither is lost.
- **A write is cut off.** The gateway stops between writing a file and
  updating search: when it starts again the file is whole (the old
  text or the new, never part of each), and search catches up from the
  file.
- **A hostile name.** An agent, steered by something it read, offers a
  person's name or a subject that would make a path outside the folder
  or over another kind of file ("../", a schedule's name, "MEMORY"):
  it is refused, or made into a plain name inside its own place.
- **Two people with one name.** A second "Sam" gets a page whose name
  tells them apart, and the list of people shows both with their
  summaries.
- **An entry too long, or not text.** It is refused with the limit.
- **An entry that looks like an instruction.** It is stored as the
  line it is. Everything from memory reaches the agent under the
  heading for notes that are not instructions, with where each came
  from.
- **The long-term file edited to twice its limit on the server.** The
  agent is given it up to the limit, the person is told on their
  folder page that it is over, and nothing is cut from the file.
- **State that grows.** A run offers a state larger than the cap: it
  is refused with the cap, the old state stands, and the log says so.
- **A run that writes state and then breaks.** The state it wrote
  stands, and the log line says how the run ended; the next run reads
  both.
- **A schedule and a chat about the same thing.** The person tells the
  agent in a chat that the bike is ready before any run saw it: the
  agent, with the person's yes, ends the schedule; nothing waits for a
  run to notice.
- **Forgetting an entry a schedule's state repeats.** Forgetting an
  entry in memory does not reach into a schedule's state or log; the
  person can forget a line there too, on the same page.
- **A folder page opened by somebody else.** Only the person whose
  folder it is, signed in, can open it; the operator reaches the
  files on the server.
- **A person leaves the household.** The operator removes their
  folder with one command, as they remove a person's memory today;
  its history goes with it, and nothing of it stays in search.
- **A time a calendar line cannot say.** "Every 45 minutes" has no
  line: `*:0/45` runs at :00 and :45 of each hour. The card's next
  three times show what the line does, and the person says yes to
  that or not at all. Times of day at different minutes are not such
  a case: they take a line each.
- **More lines than a schedule may have.** A proposal with a seventh
  line is refused with words that say six is the most.
- **A save over a newer file.** The person edits a file on their page
  while their agent adds an entry to it: the person's save is refused
  and shows the file as it now stands, and nothing of the agent's is
  lost.
- **A skill's name that would be a path.** A name offered for a skill
  that would lead outside `skills/` or over another file is made into
  a plain name inside it, or refused; the name the person typed is
  kept inside the file.
- **A skill changed while its job runs.** A job already started keeps
  the plan it started with; the change is for the next start.
- **A skill that names a tool the agent no longer has.** It is found
  when the skill is next used, as for a recipe today: nothing starts,
  and the person is told which step.
- **A commit that did not land.** The gateway stops after writing a
  file and before its commit: when it starts again the change is
  committed or put back, by its own record of what it had begun, and
  the history has no gap.

## Requirements *(mandatory)*

### Functional Requirements

**The folder**

- **FR-001**: sesh MUST keep one folder for each person, a directory
  of plain text files on the gateway's one volume, and MUST treat
  those files as the truth of what it remembers about the person and
  of each schedule's brief, state and log. Each folder MUST be its own
  git repository. Search, lists and cards are built from the files and
  can be rebuilt from them alone.
- **FR-002**: An agent MUST reach only the folder of the person it
  belongs to. The folder is found from the calling agent's owner,
  never from an argument, and any path that leads outside it, by any
  spelling or link, MUST be refused and audited.
- **FR-003**: An agent MUST reach its person's folder only through the
  gateway's actions. No agent, script or runtime gets a file system.
- **FR-004**: Every change to a file MUST be one commit in the
  folder's history, with when it was made and, in fixed words, what
  kind of change it was and where it came from (the person's chat, a
  scheduled run, a job, the person's own edit, the operator, or
  outside sesh), and MUST be audited without the file's words. No
  commit's message holds a file's words or a path. The gateway sets
  where a change came from; nothing an agent passes can set it.
- **FR-005**: The folder's history MUST let the person see each change
  to a file (the lines before and after) and put an earlier version
  back, which is itself a change. sesh never rewrites or prunes a
  folder's history.
- **FR-006**: A write MUST leave a file whole: after any interruption
  a file holds its old text or its new, and two writers at once lose
  nothing.
- **FR-007**: A person's folder, with its history, MUST be in sesh's
  backup and come back with a restore, and the operator MUST be able
  to remove it whole, history and search with it, as a person's
  memory can be removed today.
- **FR-008**: The files MUST stay out of this repository and out of
  every log; a test uses made-up people only.

**Memory**

- **FR-009**: A person's memory MUST be four kinds of file under
  `memory/` in their folder: one long-term file (`MEMORY.md`), a page
  for each person they know (`people/`), a page for each subject
  (`subjects/`), and a note for each day (`daily-notes/`). The table
  of short facts and its profile mark are replaced by these; nothing
  is carried over from an older install.
- **FR-010**: An entry MUST be one line of text within a length the
  operator sets, stamped by the gateway with its day and where it came
  from. In a day's note it carries its time as well. How many entries a
  person's memory may hold is the operator's setting, as the number of
  facts is today; at the limit a new entry is refused with words that
  say so.
- **FR-011**: In a chat, an agent MUST be able to add an entry to the
  day's note, to a person's page or to a subject's page without an
  ask, to correct an entry in place, and to make a page that does not
  exist, each by one call that adds the entry or replaces the entry it
  restates. The agent reads no file first and names no version. An
  agent MUST NOT be able to replace a file whole.
- **FR-012**: A change to the long-term file by an agent MUST wait for
  the person's yes on a card showing the lines before and after, with
  no standing rule, and MUST be refused outside a chat.
- **FR-013**: The long-term file MUST have a size limit the operator
  sets, about 300 words unless they change it. An entry that would
  pass it MUST be refused with words that say why and what to do;
  nothing is dropped to make room.
- **FR-014**: A page MUST have a header with a one-line summary, and a
  person's page also their name and other names. The gateway MUST
  write each list of pages from the headers on every change to a page;
  no agent or person edits a list.
- **FR-015**: Before each chat turn the gateway MUST give the agent
  the long-term file whole, the lists of pages with their summaries
  (the most recently changed first, up to a limit), and the entries a
  search of the memory files finds for the person's message, each with
  where it came from, all under the heading for notes that are not
  instructions and within the room memory has before a turn today. A
  background run is given the long-term file and the lists.
- **FR-016**: An agent MUST be able to search the memory files by
  words and by meaning, get each result marked as the person's memory
  with its file and line, and read a named memory file a part at a
  time.
- **FR-017**: Forgetting an entry MUST remove it from its file and
  from search at once, as one change, so that no agent is given it or
  finds it again. The folder's history is not rewritten: the versions
  before the forget, and backups taken before it, keep the entry. The
  audit log keeps that an entry was forgotten, when and by whom, never
  its words. An agent's forget of an entry in the long-term file MUST
  ask the person first.
- **FR-018**: A background run (a schedule's or a job's) MUST be able
  to add entries to the day's note and MUST NOT change the long-term
  file, a page, or any entry it did not write in that run.

**The person's side**

- **FR-019**: The person MUST be able to open a page that lists every
  file in their folder by kind, read each as text, change a memory
  file's text, see a file's history, put a version back, and forget an
  entry. Their own change asks nobody and is recorded as theirs. It
  names the version of the file they were shown; a save over a newer
  version MUST be refused and show the file as it stands.
- **FR-020**: The operator MUST be able to list a person's files, read
  one, rebuild search from the files, and check a folder for files
  changed outside sesh. A file changed outside sesh MUST be taken as
  the file's text and committed to the folder's history as changed
  outside sesh.

**Schedules**

- **FR-021**: A schedule MUST be a file in the person's folder: a
  header that says its name, when it runs and in which time zone, and
  a body that is its brief or the name of a skill. The gateway's own
  record keeps the person's choices about it (its last day, where its
  results go, whether it is paused) and what belongs to running it
  (the next time, which version was approved, counts of failures and
  skipped times).
- **FR-022**: A schedule's file MUST say when in one or more lines of
  systemd's calendar format (at most six), with its time zone on a
  line of its own; no line names a time zone itself. A line may name
  several times of a day, chosen days, a step ("every half hour") or
  one moment. The schedule runs at every time any of its lines names,
  once for a time two lines both name, and stays one schedule with one
  brief, one state and one log. Its times, taken over all its lines,
  MUST NOT come closer together than the operator allows. A time the
  clocks skip does not run that day and a time they repeat runs once.
  A schedule starts on a time and on nothing else (ADR 0112).
- **FR-023**: A schedule whose lines name single moments only is a
  one-off and MUST run once at each; if a moment passed while sesh was
  not running, it runs late, once; after the last it is ended. Missed
  times of a repeating schedule are not made up one by one, as today.
- **FR-024**: Making a schedule MUST wait for the person's yes on a
  card, every time and with no standing rule, showing its name, when
  it runs (each calendar line, and the next three times over all of
  them in the person's time zone), its last day, where results go and
  the brief whole, with the brief's parts under fixed labels. A
  proposal with a line that is not a calendar line, whose lines never
  come, or whose times come more often than the operator allows MUST
  be refused before anyone is asked.
- **FR-025**: A brief MUST be able to say, each as its own part: what
  to do each time; what to keep from one run to the next; what counts
  as a change worth telling; what is not a finding; and when the work
  is finished. Only the first is required.
- **FR-026**: The agent MUST be given a short guide to writing a
  brief and a calendar line, in the words of the tool it proposes a
  schedule with, within the room the tool list has in a turn.
- **FR-027**: A schedule's brief or time MUST change only on the
  person's yes to a card that shows the difference and, when the time
  changes, the next three times after the change, or by the person's
  own edit. A change names the version of the file it was made
  against and MUST NOT be applied over a newer one. A run in progress
  keeps the brief it started with. A schedule's last day and where its
  results go stay the person's choices on its card, as today.
- **FR-028**: sesh MUST run a schedule only on a brief and a time the
  person approved. A schedule file that differs from what was approved
  MUST NOT run until the person has seen the difference and said yes,
  and the person is told once that it waits.
- **FR-029**: No background run MUST be able to make, change, pause,
  resume or end a schedule. Who can end one is as today: the person,
  the operator, an agent in a chat with the person's yes, its last
  day; and a one-off by firing.
- **FR-030**: When a schedule ends, its files MUST be kept under ended
  schedules, readable by the person, until the person removes them.

**A run's state and log**

- **FR-031**: Each schedule MUST have one state file and one log, kept
  with its schedule file.
- **FR-032**: When a schedule's run starts, the gateway MUST hand it,
  after the brief, the state file's text and the newest lines of the
  log, marked as left by earlier runs and as data, each within a cap
  the operator sets. The run does not have to ask for them.
- **FR-033**: A run MUST be able to replace its own schedule's state,
  within the cap, and no other file of any schedule.
- **FR-034**: A run MUST end with one of four outcomes it states:
  nothing changed; something changed; could not check; finished. A run
  that states none and replies is taken as something changed, as a
  reply is posted today.
- **FR-035**: For every run of a schedule, however it ended, the
  gateway MUST add one line to the top of its log: the time, the
  outcome or how the run ended, whether the person was told, and the
  run's own summary of at most a set length, shown as the run's words.
  No agent can write, change or remove a log line.
- **FR-036**: On nothing changed and on could not check, nothing MUST
  be posted to the person, and could not check MUST leave the state as
  it was.
- **FR-037**: After two runs in a row of one schedule that could not
  check, the gateway MUST tell the person once, and not again until a
  run of that schedule has ended another way.
- **FR-038**: On finished, the person MUST be told and offered to end
  the schedule; only their answer ends it.
- **FR-039**: A schedule's card MUST show its last few runs and their
  outcomes, from its log, and the person MUST be able to read the
  whole log and the state.
- **FR-040**: What sesh does after failures in a row (pause, with a
  note to the person) stays as today, and a run that could not check
  is not a failure for that count.

**The day's ledger**

- **FR-041**: When a background run ends having told the person
  something or changed something, the gateway MUST add a section to
  the day's note with the time, what started the run and its outcome,
  in the gateway's words and from its own record.
- **FR-042**: When a change that reaches outside sesh is settled, the
  gateway MUST add a line to the day's note saying what was done and
  how it ended (made, not made, unknown), holding no more than its
  record of the change and the run's summary.
- **FR-043**: An agent MUST NOT be able to change or remove what the
  gateway wrote in a day's note.

**Skills**

- **FR-046**: A plan a person saved to use again MUST be a file in
  `skills/` in their folder, a skill: its name as the person typed it,
  the request, and the steps, each readable on its own lines. Skills
  take the place of recipes; nothing is carried over from an older
  install.
- **FR-047**: A skill MUST be made only by the person, on the card of
  a job that ended with every step proven, under a name they give; a
  name is used once a person, and how many skills a person may have is
  the operator's setting, as for recipes today.
- **FR-048**: Starting a skill MUST ask the person every time, with no
  standing rule, on a card that shows the plan as the file has it. At
  each use the file MUST be read strictly and checked as a new plan is
  checked, for the agent that asked; a file that does not read as a
  plan starts nothing and asks nobody.
- **FR-049**: An agent MUST be able to change a skill only in a chat,
  by one call that says the plan again, and only on the person's yes
  to a card showing the difference, every time and with no standing
  rule. A change that would not leave a plan, or would change the
  skill's name, MUST be refused before anyone is asked. A change MUST
  NOT be applied over a version newer than the one the card showed.
- **FR-050**: The person MUST be able to read a skill, change it,
  see its history, put a version back and remove it. Their own change
  asks nobody, names the version they were shown, and is refused if
  the text would not read as a plan. Removing a skill is the person's
  or the operator's; no agent removes one.
- **FR-051**: No background run, a running job included, MUST be able
  to make, change or remove a skill, and a job's own plan MUST stay in
  the job's record: no plan file is written for a job.
- **FR-052**: How often a skill was used, how often it ended with
  every step proven and its failures in a row MUST be kept in the
  gateway's record, not in the file, and go when the skill is removed.
- **FR-053**: A schedule MUST be able to name a skill in place of a
  brief and begin it at its times without asking again, and MUST begin
  it only at a version of the skill the person made or approved. A
  skill that is gone, does not read as a plan, or was changed outside
  sesh and not yet approved MUST pause the schedule, and the person is
  told once.

**What does not change**

- **FR-044**: Everything a file gives to an agent MUST reach it as
  notes that are not instructions. Nothing in a memory file, a state
  file, a log or a skill widens what an agent may do, grants a
  standing rule, or answers an ask: a skill's steps are checked and
  asked about as any plan's are.
- **FR-045**: Approvals, standing rules, asks, the audit log, the
  record of each run and of each outside change, and files a person
  sends MUST stay where they are today. A schedule's run is still
  limited by the gateway's approvals whatever its brief says.

### Key Entities

- **Folder**: one for each person. Holds their memory files and their
  schedules. Reached by their agent through the gateway, and by them
  through their folder page.
- **Long-term file**: the one memory file given whole before every
  turn. Short, under headings; ends with pointers to pages. Changes
  ask.
- **Page**: a file about one person or one subject, with a header (a
  summary; for a person, their name and other names) and entries.
- **List of pages**: one for people and one for subjects, written by
  the gateway from the headers.
- **Day's note**: one file a day. Holds the entries saved that day
  with their times and the gateway's sections for the day's runs and
  outside changes.
- **Entry**: one line in a memory file, with its day and where it
  came from.
- **Version**: a file's text at one commit of the folder's history,
  with when the change was made and where it came from. A version has
  an id an edit can name.
- **Schedule file**: a header (name, when as one or more calendar
  lines, time zone) and a brief.
- **Brief**: what a run is told to do, word for word. Parts: what to
  do; what to keep; what counts as a change; what is not a finding;
  when it is finished.
- **State file**: the few things a schedule's runs keep from one run
  to the next. Replaced whole by a run.
- **Skill**: a plan the person saved from a finished job, as a file:
  its name, the request and the steps. Started on the person's yes, or
  by a schedule at an approved version.
- **Log**: one line for each run of a schedule, newest first, written
  by the gateway.
- **Outcome**: how a schedule's run ended: nothing changed, something
  changed, could not check, finished; or the way a run can end today
  (failed, cut short, gave way).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Everything sesh gives an agent from memory before a turn
  can be found by the person in a file they can open: for any turn,
  each line of memory in the gateway's notes is a line of a file on
  the person's folder page.
- **SC-002**: How often a fact said in one chat is answered correctly
  in another chat one, three and ten days later is measured by sesh's
  own recall benchmark, on main and on this change with the same
  model, and the two results are set side by side for the owner. No
  threshold gates the change (owner, 2026-12-22).
- **SC-003**: With the search index removed, one operator command
  rebuilds it from the files, and the same searches give the same
  results.
- **SC-004**: After a forget, the forgotten words are in no file as it
  stands, in no search result and in nothing any agent is given, and
  they were never in a log or the audit log. The folder's history and
  backups keep them, by the owner's choice.
- **SC-005**: A watch of a page over 20 runs, in which the page
  changes at 5 of them and cannot be read at 2, tells the person
  exactly 5 times about a change and at most once about the failed
  reads, never reports a failed read as no change, and leaves 20 lines
  in the log.
- **SC-006**: A schedule's run on the smallest model sesh is tested
  with (the test stack's own) starts with the brief, the state and the
  newest log lines and still has room for its tools and its reply,
  whatever the age of the schedule.
- **SC-007**: A person can change a schedule's time in under a minute
  without ending it and making another.
- **SC-008**: No agent can read or write a file in another person's
  folder, and no background run can write any file but the day's note
  and its own schedule's state; each has a test that tries and is
  refused.
- **SC-009**: A person can see what any file said before each of its
  last ten changes and put any of them back in two taps.
- **SC-010**: The words every agent is given for its tools still fit a
  turn on the smallest model sesh is tested with.
- **SC-011**: An ordinary git, run by the operator in a person's
  folder, lists every change sesh made to it as one commit and shows
  any file as it was at any of them; no commit's message holds a
  file's words or a path.
- **SC-012**: A person can change one step of a saved plan and have
  its next start use the change, without running the job again to
  save it anew; and no saved plan changes without their yes or their
  own edit, which a test tries from a chat, from a background run and
  from the server's disk.

## Assumptions

- **What the research rests on.** Two things were read directly: an
  archive of 26 of Muse's job files, and the structure (not the words)
  of 81 of its memory files. The rest is Muse's own account of itself,
  some of it quoted from its guidance, and is unverified: what a run
  starts with, how a report reaches the person, how its background
  jobs keep memory, how its search works and how long its run history
  lasts. Nothing in this spec depends on Muse working as it says; each
  requirement stands on what sesh needs. Nothing those files say about
  their owner or anyone else is in this spec.
- **What is taken from Muse.** Files as the truth; a short long-term
  file always in view; pages with a list; a note for each day as the
  ledger; a schedule as a time and a brief in one file; three ways to
  run (at times of day, every so often, once), each said here by one
  calendar line; state as a file read
  first and updated after; a log, newest first; four outcomes with a
  failed read kept apart; a guide that teaches the pattern of a brief;
  a run that reports and never ends its own schedule; ended schedules
  kept; limits in layers with the person's approvals as the ones that
  hold.
- **What sesh does differently, and why.** The gateway stamps where an
  entry came from, where Muse's agent types its sources (about half
  of them its own messages). Which file a run may write is enforced,
  where Muse says it is "instruction and convention rather than a hard
  technical wall". The gateway hands a run its state and the newest
  log lines and writes the log line itself, where Muse's run reads a
  file that grew to 82 KB; a small local model cannot. The person can
  open every file, where Muse keeps a watch's state in a folder the
  person does not see. A schedule is asked on a card that shows the
  brief, where Muse confirms on a card that leaves the brief out. The
  two-failed-checks rule is the gateway's, where in Muse it is a line
  the agent thought to write in 6 of 26 briefs.
- **Brought from the earlier folder store spec, at the owner's
  choices.** git history in each folder, written by a git library
  with no git program in the gateway; a record of each change written
  before the disk is touched and settled after, so a restart finishes
  or undoes a half-made change; a forget that is a plain edit; a
  schedule's time as a systemd calendar line with a time zone; the
  next three times on the approval card; an edit that names the
  version it read; skills as files in place of recipes, read strictly
  and checked as a plan at each use, with their counts in the record. Their code is ported from that spec's branch, not
  merged: main has since moved every feature into its own crate.
- **Not taken from it.** A volume for each person (the owner chose one
  volume); text kept only inside git with no file to open; a run that
  may change any memory file but the profile (the owner chose the
  note and its state only); the agent's find-and-replace edits (the
  owner chose one save call); an ended schedule's file removed (kept
  here, with its state and log); a schedule that watches a page (the
  watcher left main with ADR 0112).
- **Lost with a calendar line.** An interval that does not divide the
  hour or the day ("every 45 minutes"). Several times of a day at
  different minutes are not lost: the owner chose several lines for
  one schedule (2026-12-24).
- **Not in this spec, each a choice for the owner.**
  - *Chat history.* The owner, 2026-12-24: "effectively sesh will need
    access to chat history for this to be effective". Here the agent
    saves what it chooses to during a chat, and a detail it did not
    save is gone when the chat is, because sesh keeps no
    conversations: Open WebUI holds them. Muse draws its memory from
    its conversations. Whether sesh keeps conversations itself or
    reads the chat's, and what then writes memory from them, is its
    own spec; it meets the open choice about the gateway keeping
    conversations and the parked upkeep work (specs/109). Search over
    past conversations waits on the same.
  - *Something that groups schedules and files into one piece of
    work.* Muse's goals own their jobs, documents and working files.
    sesh's earlier goal feature was removed at the owner's word and
    topics are deferred at his word, so here a schedule's own place in
    the folder holds its state and log.
  - *Background upkeep of memory.* Muse has seven background jobs that
    extract entries from conversations, move items out of the
    long-term file and keep pages. Here nothing writes memory unseen:
    the agent saves in a chat, runs add to the day's note, and the
    gateway writes the lists. Upkeep belongs with the parked work on
    dated facts and "dreaming" (specs/109).
  - *A script as a schedule's detector* (Muse's hooks) and *feature
    events*.
  - *Files a person sends*, with the rules for a file that looks
    sensitive, stay where they are on main. The owner, 2026-12-24:
    "files are different than what we have been working on". Whether
    and how they move into the folder is its own spec; the top of the
    folder is left free for them. *A job's plan* stays in the job's
    record. *Topics* stay deferred and *sharing* is left for later;
    nothing here blocks either.
  - *Kinds and weights on an entry.* Muse's entries carry a type and
    often an importance, written by its background job. Here an entry
    carries its day and where it came from.
  - *A profile file apart from the long-term file.* Muse names one;
    sesh's opening lines already say who is talking and the time.
- **Carried over from main unchanged unless a requirement says
  otherwise**: every schedule has a last day; a schedule pauses after
  failures in a row; a chat makes a background run give way; quiet
  hours and notification limits; the room each feature has before a
  turn; a saved plan can be what a schedule runs; starting one asks
  every time; a saved plan is made only from a job whose every step
  was proven; a background run is given no conversation.
- **No migration.** sesh has no installs to carry over (the owner,
  2026-12-10). Today's memory table, the recipes' table and the
  schedule's request column
  go; nothing reads an older shape.
- **One writer.** Only the gateway writes a person's folder. The
  operator may edit files on the server; sesh notices at its next
  check, and a schedule changed that way waits for the person's yes
  (FR-028).
- **Nothing is pruned.** Notes, pages, logs and ended schedules stay
  until the person removes them, and a folder's history is kept whole.
- **Text only.** Memory, schedules, state and logs are text. Files a
  person sends are not part of this change.
- **Decisions this needs.** A person's folder is a new store beside
  the database and changes what the memory and schedule features keep,
  which run may write what, and what a backup holds. It also adopts
  two components, a git library and a parser of calendar lines. The
  plan names the decision record this spec needs; none is written
  ahead of it.
