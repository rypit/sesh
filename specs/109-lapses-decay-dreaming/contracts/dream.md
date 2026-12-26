# Contract: dreaming

## Where it lives

Part of memory: the memory feature declares `Runs { source, called:
"Your nightly suggestions", turn, sittings: Some(Sittings { lists: true,
list_all: true, .. }), latest_only: true }`, its settings, a toggle on
the memory card, and the dream file (below); no table. The dream runs
on the agent that ran the person's latest chat, if it keeps memory; no
separate grant.

## Due

At the start of the owner's quiet hours (02:00 local if none), once a
night, if since the last dream the folder's newest commit or the jobs'
newest change moved, or an until day or (if granted) calendar event
falls within `dream_ahead_days`, or if no dream has run in the last
`dream_every_days` (the core's run record). Skipped with a reason for the operator
if it can't start before quiet hours end.

## The run

Its request lists the last 14 days' notes and the chats kept in them,
by reference (no chat is put in its turn). Fixed words: look back over
the folder and the recent chats and ahead at the coming weeks; look for
birthdays, anniversaries and other yearly dates in the next 30 days
wherever they appear; look for facts about people and subjects that
aren't in memory yet or that change what it says;
suggest only what would help, each with a reason; at most the caps.

`Tools::Only`: `memory.read`, `memory.recall`, `library.search`,
`past_chats.read` (if the agent keeps chats), `job.list`,
`schedule.list`, `google_calendar.events` (if granted; up to 30 days
ahead), `google_contacts.dates` (if granted); and,
made at once, `memory.remember` to a person's or any subject's page
(stamped `a dream`, its `why` and what it replaced in the dream file);
listed, `memory.remember` with `lasting` for the long-term file (shown
as the lines that differ),
`job.start`, `schedule.propose`, each with `why`. Anything else is
refused in the run with fixed words; so is a suggestion past a cap.

## The card

```text
Your nightly suggestions
[ ] Schedule: Every Friday at 8 AM, scan the rental listings
    "You asked for this three Fridays running."
[ ] Job: Book the car's registration renewal
    "The car page says it renews next month."
[ ] Entry for Car: Registration renews in January
    Your agent worked this out; you never said it.
    "From the renewal letter you saved a note about."
                               [Make ticked]  [Not now]
```

Quoted words are the agent's, drawn as outside text. Held through quiet
hours, rings once when they end (07:00 local if the person set none), expires after `dream_card_days`. On the
yes each ticked row is made through its own action as the person's; an
entry stamped `a dream you approved`; a row whose "before" changed is
skipped.

## Repeats

Each unticked, declined or expired row keeps its key in its dream file.
A later row whose key is declined or expired in the files of the last
`dream_declined_days`, or that repeats an active job or schedule, is
dropped as the list closes. The dream is never shown what was declined:
`memory.read` refuses `memory/dreams/` in its run and its search never
names the `dream` label.

## Steering

`memory/dreaming.md`, the person's file (at most `dream_guide_chars`):
put in the dream's request whole under fixed words that it is the
person's wishes for what to suggest and can't widen what the dream may
do. Written by the person by hand, or by their agent in a chat through
memory's edit on their yes to the lines that differ; refused to a
background run.

The memory card's switches `dream_entries`, `dream_jobs`,
`dream_schedules`, `dream_dates` (owner-scoped settings, on by default):
a kind switched off drops its tool from `Tools::Only` and `allows`
refuses it; `dream_dates` off also drops the dates words and
`google_contacts.dates`. All four off: `due` says none.

## The dream file

`memory/dreams/<year>/<month>/<date>.md`, written by sesh only (place
`dreams`), one commit when the card is made and one each time a row's
state moves. It holds the date, a `seen` line (the folder's newest
commit and the jobs' newest change the dream saw) and a line per row:
sesh's words for what it suggests, its state and day, its key, and the
reason under it as the agent's words. A dream that listed nothing writes
none. A hand edit is a change from outside sesh; a row deleted by hand
is no longer held back. Found by search under the `dream` label; no
half-life. Owner, 2026-12-25: "Move to a file".
