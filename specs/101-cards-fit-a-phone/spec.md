# Feature Specification: Every card fits one phone screen

**Feature Branch**: `claude/project-thread-66ajou`
**Created**: 2026-12-19
**Status**: Draft
**Input**: The owner, 2026-12-19, on the list card of specs/100: "Cards need to fit on a single mobile screen, some look way too tall". Asked whether the other tall cards in the gallery should get a separate pull request: "Yes, separate PR".

## Why

A card is read in the chat on a phone, between the chat's own bar and
its message box. The gallery's phone pictures (358 CSS pixels wide)
had 38 of 102 cards taller than that room, the tallest 1,358 pixels:
an approval whose buttons sat two screens below its question, a
connect card that was a page of instructions with a form at the end.
Someone deciding on a phone scrolled past what they were deciding on.

The owner's style stands (specs/097): "Keep a dister rams philosophy",
the card aesthetic, no image backgrounds, icons fine; an approval for
a job draws its plan as a running job's steps (circles and lines).

## Clarifications

### Session 2026-12-19

Nothing more was asked of the owner. Each choice below is the most
conservative reasonable one, with its reason; the pull request lists
the ones that are his to change.

- Q: How tall is one phone screen? → A: 600 CSS pixels at the
  gallery's phone width (`PHONE_HEIGHT`). Reason: a 390 by 844 phone
  (the most common size) running Open WebUI from its home screen keeps
  about 760 pixels between its status bar and home bar; the chat's top
  bar and message box take about 160 of them. In a browser tab it is
  less. Alternatives: 640 (the list card of specs/100 is 613) or 700
  (looser, still one screen on larger phones).
- Q: What is measured? → A: Each card as it is first drawn. A fold the
  person opens (an approval's "Exactly what will be done", the connect
  card's help, a route's steps) may go past the screen: they asked to
  read more. A fold is never drawn open on a first draw; the gallery's
  pictures of open folds are left out of the check.
- Q: How do cards get shorter without dropping what a person needs to
  decide? → A: By layout first, words second, and nothing an approval
  shows is removed:
  1. A short fact sits beside its label, one line a fact; a quote, a
     plan or a sentence keeps its width, under it.
  2. A decision's two buttons sit side by side, sharing the width.
  3. How long an approval is open is said on the card's top line,
     beside who asks.
  4. What can run long scrolls in its own box: a quote said to be
     long (its warning, specs/071, unchanged), a plan's steps, a list
     of things (memories, schedules, recipes), a route's steps.
  5. Spacing is tighter; every control keeps its size (40 pixels for a
     decision, 36 on a card made for touch, 44 for a box to type in).
  6. A few notes are said in fewer words, the same facts.
  7. What is done once (making a client at Google, saving a plan as a
     recipe) is folded under a title that says what is in it.
- Q: Does a box that scrolls hide anything? → A: A quote under the
  long-quote thresholds (specs/071) is never cut: only a quote the card
  already warns about gets the shorter box. A plan or a job of more than four
  steps says so above its box ("5 steps: the list scrolls."), and a
  live job's box scrolls to the step it stands at. Alternative: draw a
  plan whole, and accept a taller approval for a long plan.

### Session 2026-12-19, after the pictures

The owner: "Looks good but also let's have recipe names auto suggested,
and completed tasks don't need subheadings", then "They can be
expanded". Read as FR-006 and FR-007: a finished step's lines (what it
was for, what proved it) are folded under its title.

## Requirements

- **FR-001**: Every card in the gallery, as first drawn, is at most
  `PHONE_HEIGHT` (600) CSS pixels tall at the gallery's phone width;
  `every_card_fits_one_phone_screen` checks the committed pictures.
- **FR-002**: No card drops a fact, a field, a warning or a button it
  drew before; folds hold what moved into them.
- **FR-003**: A quote under specs/071's thresholds shows whole; one
  over them keeps its warning and gets a shorter box.
- **FR-004**: Every control keeps its size (specs/031 SC-005).
- **FR-005**: A person's own page (the card in its larger shell) has no
  bound on a box that scrolls.
- **FR-006**: A finished job offers its plan as a recipe with a name
  already filled in, from its request (its words up to the first stop,
  whole words within 60 characters), for the person to keep or change.
- **FR-007**: A finished step is its title alone; what it was for and
  what proved it open under it with a tap. Finished steps don't count
  toward a long list's box.

## Success criteria

- **SC-001**: `every_card_fits_one_phone_screen` passes; before this
  change 38 cards in the gallery were taller than 600 pixels.
- **SC-002**: `make screenshots-check` passes with the new pictures.
