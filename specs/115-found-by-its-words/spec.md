# Feature Specification: A file of the corpus is found by its words, on every run

**Feature Branch**: `claude/project-thread-op2a92`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, after a day in which pull requests
were held up by a check that fails on one run and passes on the next
with the same code: "Seems like we aren't iterating until ci is green
across our sessions", and, to the offer to track that check down, "Find
the flaky check". What was found, on main at `00594ef`: the check is the
file corpus's step in the household stack group, at its row for the
photo of a printed page. It asks whether the photo is found by a word
printed on the page, and the record says it is. It is not: the reader
reads that word wrongly, the same way on every machine tried. On most
runs the search still answers with the photo, by an accident of the
stand-in models the stack tests use, and the step passes; when the
search runs before the stand-in model's work on that file is done, the
accident does not happen, the true answer shows, and the step fails.
The step failed that way on 8 of the 38 runs that reached it between
2026-12-22 and 2026-12-23, on main as well as on pull requests.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A red corpus step means the change broke reading or finding a file (Priority: P1)

Somebody changes sesh and opens a pull request. The household stack
group sends every file of the corpus through the real chat app, sesh's
own store and the real reader, and then asks, for each file, whether it
is found by the words the manifest names. The answer for a file is the
same on every run of the same code: found when the reader read those
words out of the file, not found when it did not. Nothing else decides
it: not how far the stand-in model's background work has come, and not
which unrelated words a stand-in model happens to treat as alike.

**Why this priority**: it is the whole complaint. A check that fails
one run in five with the same code teaches everyone to run it again
and stop reading it, and it held up three pull requests in two days. A
stack test is one of the constitution's tiers of proof (principle X);
it has to say the same thing twice.

**Independent Test**: run the household stack group on the same commit
many times: the corpus step gives the same result for every row every
time. With only this story's change, and the photo of a page as it is
on main, the step fails on every run at that row, where today it fails
on about one in five; with the photo of story 2 it passes on every run.

**Acceptance Scenarios**:

1. **Given** a file whose text, as the reader read it, holds the words
   the manifest names for finding it, **When** the corpus step searches
   for those words within that file, **Then** the file counts as found,
   whether or not the stand-in model's background work on it is done.
2. **Given** a file whose text does not hold those words, **When** the
   search answers with the file only because a stand-in model scored it
   as alike in meaning, **Then** the file does not count as found.
3. **Given** a file that is found by its name, as the manifest says of
   a picture with no text, **When** the step searches for the name,
   **Then** the file counts as found, as today.
4. **Given** the same commit, **When** the household stack group runs
   again, **Then** every row of the corpus has the result it had
   before.
5. **Given** the corpus's test with the reader faked, which asks the
   same question of every row without the real services, **When** it
   runs, **Then** it counts a file as found by the same rule.

---

### User Story 2 - The photo of a printed page is read, and found by what is printed on it (Priority: P1)

The corpus has one photo of a printed page: an invoice's first lines,
slightly turned, as a phone would take it. It is there to show that a
photo of a page is read by the reader and found by what is printed on
it. The photo is one the reader reads word for word, so the row proves
what it is there to prove: its text holds the invoice's number, and a
search for the firm's name finds it.

**Why this priority**: without it story 1 turns a check that fails now
and then into one that fails always, or into a record that says a photo
of a page cannot be found, which is not what sesh does with a real
photo. The photo on main has its text pressed against the dark edge the
turn leaves, and the reader misreads the first letter of each line
there, the same way every time; the row has never proved that a photo
of a page is found by its words.

**Independent Test**: read the photo with the real reader on several
machines: the text is the three printed lines, word for word, on each.
In the household stack group the row's text holds "Invoice 4471" and a
search for "Sjoholm" within the file finds it by its words.

**Acceptance Scenarios**:

1. **Given** the corpus's photo of a printed page, **When** the real
   reader reads it, **Then** its text holds the three printed lines as
   printed.
2. **Given** that photo read, **When** the corpus step searches for the
   firm's name within the file, **Then** it is found by its words.
3. **Given** the corpus's script, **When** a developer makes the photo
   again, **Then** the bytes are the ones committed, as the manifest's
   checksum says.
4. **Given** the rest of the corpus, **When** this change lands,
   **Then** no other file's bytes and no other row's record changed.

---

### User Story 3 - When a row differs, the failure says what was read (Priority: P2)

A row of the corpus differs from its record. The failure names the row
and what differs, as today, and also says how the text sesh read from
that file starts, and for a file not found, the ways the search's
answers matched, if it gave any. Whoever reads the log sees why without
running anything.

**Why this priority**: the failure on main says only "found false where
true". Finding out that the text never held the word took a probe on
thirty machines; one line in the failure would have said so on the
first day.

**Independent Test**: make a row's record wrong on purpose and run the
step: the failure shows the start of the file's text beside the row's
name.

**Acceptance Scenarios**:

1. **Given** a row whose result differs from its record, **When** the
   step fails, **Then** the failure shows the start of the text read
   from that file, cut to a line or two.
2. **Given** a row not found where the record says found, **When** the
   step fails, **Then** the failure says whether the search answered
   with the file at all, and by which ways.
3. **Given** a row that matches its record, **When** the step passes,
   **Then** nothing more is printed for it than today.

---

### Edge Cases

- The search answers with the file by its words and, later in the same
  list, by meaning too: found, by its words.
- The search answers with nothing because the stand-in model's work is
  not done: the file is found or not by its words alone, so the answer
  is the same as when the work is done.
- A file that cannot be read is found only by its name: the manifest
  names the name, in quotes, and that is a match by the words as
  written, so it counts.
- A row whose record says not found: it must not be found by its words;
  an answer by meaning alone leaves it not found.
- A machine on which the reader reads the new photo differently: the
  step fails there with the text it read in the failure; the cure is a
  clearer photo, never running the step again until it passes.
- The fixtures hold made-up content only, so printing the start of a
  file's text in a log shows nobody's data.

## Clarifications

### Session 2026-12-23

Asked and answered in the owner's absence, from his quoted words, what
the runs and the probe showed, and the repository; each is listed again
under "Choices for the owner" in the pull request, and he can overturn
any.

- Q: Should the photo of a page be drawn again so the reader reads it,
  or kept as it is with its record changed to "not found"? → A: Drawn
  again. The row is there to show that a photo of a page is read and
  found by what is printed on it (specs/106 marked it done); a photo
  the reader misreads shows only that this one photo is too hard, and
  says nothing of a real photo (FR-004, FR-005).
- Q: Should the step wait for the stand-in model's work and then count
  any answer as found, as it does today? → A: No. That passes on every
  run by an accident of two words sharing a bucket, and keeps a record
  that is not true (FR-001, FR-002).
- Q: Should the stand-in models change, with more buckets or a higher
  floor for a stub stack, so the accident cannot happen anywhere? → A:
  Not in this change. It touches every stack test and the eval's
  stand-in runs; the corpus's question is answered by its words either
  way. It is named in the pull request as a possible follow-up.
- Q: May the failure print the text read from a fixture? → A: Yes, its
  start, 200 characters at most. Every fixture is made-up content (ADR
  0003), and a stack test's log already prints each row's result
  (FR-007).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The corpus step on the real services MUST count a file as
  found only when the search, asked within that file, answers with it
  matched by its words as written: the words the manifest names, or the
  quoted name. An answer matched by meaning alone MUST NOT count.
- **FR-002**: Whether a file counts as found MUST NOT depend on whether
  work that runs after a file is read (the stand-in model's vectors) is
  done when the step searches.
- **FR-003**: The corpus's test with the reader faked MUST count a file
  as found by the same rule as FR-001.
- **FR-004**: The corpus's photo of a printed page MUST be a picture the
  real reader reads as its three printed lines, word for word, and it
  MUST stay what its row says it is: made-up content, a printed page's
  first lines, slightly turned, the size of a small phone photo, made by
  the corpus's script, which makes the same bytes again.
- **FR-005**: The row's record of what the real services gave MUST say
  what they give: read, its text holds "Invoice 4471", found by
  "Sjoholm". It is compared exactly, as every row is.
- **FR-006**: No other fixture's bytes and no other row's record may
  change, unless a row turns out to have counted as found only by
  meaning; such a row is named in the pull request with what was done.
- **FR-007**: When a row differs from its record, the step's failure
  MUST show the start of the text read from that file, at most 200
  characters on one line, and for a row not found where found was
  recorded, how many answers the search gave for the file and the ways
  each matched.
- **FR-008**: The step MUST NOT be skipped, retried or loosened: every
  row is still sent, read and compared, and a difference still fails
  the group.
- **FR-009**: The corpus's script MUST say, where it makes the photo,
  that text meant to be read stands a printed page's margin from the
  page's edge, and why.
- **FR-010**: The temporary probe this branch used to find the cause
  MUST NOT be in the change that is merged.

### Key Entities

- **Corpus row**: one fixture and what sesh does with it: what the test
  with the faked reader expects (`today`), and what the real services
  gave (`real`): whether it was read, which of the named words its text
  holds, and whether it is found.
- **Found**: of a row, that a search for the row's finding words, within
  that file, answers with the file matched by its words as written.
- **The photo of a printed page**: the corpus's one picture whose text
  only the reader's OCR can give.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the pull request's own runs and the first 40 runs of
  the household stack group on main after it lands, the corpus step
  never fails at the photo of a page with the code unchanged (8 of 38
  before).
- **SC-002**: The photo is read as the same three lines, word for word,
  on at least 25 machines of at least 4 processor models.
- **SC-003**: With the finding rule in place and the old photo, the
  step fails on every run, not on some: the failure is seen once before
  the photo changes.
- **SC-004**: From a failing row's log lines alone, a reader can say
  what text was read and whether the search answered, without running
  anything.
- **SC-005**: Every other check of the repository passes unchanged.

## Assumptions

- The stand-in models stay as they are: words hashed into a few hundred
  buckets, and a low floor for a match by meaning in a stub stack. Two
  unrelated words can share a bucket; the step no longer rests on that.
  Giving the stand-ins more buckets or a higher floor is a wider change
  to every stack test and is not part of this.
- sesh's own search is unchanged: a match by meaning is a real answer
  for a person; it is only the corpus's question, "is this file found
  by its words", that a match by meaning does not answer.
- Waiting for the stand-in model's work before searching was
  considered and refused: it would make the accident happen on every
  run and keep a record that is not true.
- How the reader treats a small or hard picture (reading it larger, say)
  is the product's own matter and is not changed here. That the reader
  answers a picture whose OCR failed as a picture with no text is noted
  for a later look; it is not this failure's cause.
- The other rows read by OCR (the scans, the signs) were read the same
  way on every machine tried and have not failed; they are left alone.
