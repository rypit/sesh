# Contract: dreaming

## Where it lives

Part of memory: the memory feature declares `Runs { source, called:
"Your nightly suggestions", turn, sittings: Some(Sittings { lists: true,
list_all: true, .. }), latest_only: true }`, its settings, a toggle on
the memory card, and `dream_seen` and `dream_declined`. The dream runs
on the agent that ran the person's latest chat, if it keeps memory; no
separate grant.

## Due

At the start of the owner's quiet hours (02:00 local if none), once a
night, if since the last dream the folder's newest commit or the jobs'
newest change moved, or an until day or (if granted) calendar event
falls within `dream_ahead_days`. Skipped with a reason for the operator
if it can't start before quiet hours end.

## The run

Its request lists the last 14 days' notes and the chats kept in them,
by reference (no chat is put in its turn). Fixed words: look back over
the folder and the recent chats and ahead at the coming weeks;
suggest only what would help, each with a reason; at most the caps.

`Tools::Only`: `memory.read`, `memory.recall`, `library.search`,
`past_chats.read` (if the agent keeps chats), `job.list`,
`schedule.list`, `google_calendar.events` (if granted); and,
listed, `memory.remember` (a person's or subject page only),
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

Each unticked, declined or expired row: a digest kept
`dream_declined_days`. A later row with the same digest, or the same
request as an active job or schedule, is dropped as the list closes. The
dream is never shown what was declined.
