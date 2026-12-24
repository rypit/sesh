# Research: A file of the corpus is found by its words, on every run

What was read and run on 2026-12-23 to find why the household stack
group fails now and then, and what each choice in the plan rests on.

## R1. Which check, and how often

**Read**: the 300 newest runs of `ci.yml` (2026-12-15 to 2026-12-23):
219 passed, 49 were cancelled, 31 failed. Every failed job's log was
read. Failures on branches whose code was being changed (the folder
store's, the removal of `docs`) were real and are not counted.

**Found**: one failure repeats with the code unchanged:
`stack (household_stack)`, in `the_file_corpus`,
`files_corpus.rs:276`:

```text
specs/106: the real services differ from the corpus manifest's `real`:
photo-of-page: found Some(false) where Some(true)
```

Between the converter's arrival (2026-12-22 02:10 UTC) and 2026-12-23
19:55 UTC, 38 runs of that job reached the photo's row: 30 found it, 8
did not (21%). The 8 are on 7 commits: `fa27665` (both attempts),
`fa4dd3b`, main at `ce2b686`, `37bf45e`, `b0a119a`, `ea3dd80` and
`d5f601d`; four of them passed when the same commit's job was run
again. Always this row, never another. The runner's region does not
line up with pass or fail.

## R2. The cause

**The reader reads the photo the same way everywhere, and wrongly.** A
temporary workflow on this branch (run 51429490767, thirty jobs) made
the PNG the converter hands to Tesseract, with the converter's own
`picture::ready`, and read it with Debian trixie's Tesseract, the
package the converter's image installs (`tesseract-ocr 5.5.0-1+b1`,
`tesseract-ocr-eng 1:4.1.0-2`), three times a job:

| Runners | Processor | AVX-512 |
|---|---|---|
| 6 | AMD EPYC 7763 | no |
| 6 | AMD EPYC 9V45 | yes |
| 7 | AMD EPYC 9V74 | 5 yes, 2 no |
| 5 | Intel Xeon 6975P-C | yes |
| 1 | Intel Xeon 6973P-C | yes |
| 3 | Intel Xeon Platinum 8573C | yes |
| 2 | Intel Xeon Platinum 8370C | yes |

All thirty made the same PNG (one checksum) and read the same text, 90
reads of 90:

```text
Et“ eC
5joholm Marine Service
invoice 4471

Engine service, sjark Terna
```

This session's machine (an Intel Xeon with AVX-512) read the same. So
the text never holds the word "sjoholm", and it holds "invoice 4471",
not "Invoice 4471", which is why the row's `real` has had no word since
it was recorded. A first guess, that Tesseract reads the photo
differently on different processors, is refuted.

**Most runs find it anyway, by a stand-in model's accident.** The step
searches `library_search` for "Sjoholm" within the file and counts any
result. The index matches by phrase and by words through the passage's
`tsv` (`'simple'`, the words as written), and by meaning through its
embedding. The stub model server's embeddings
(`crates/sesh-stub-llm/src/main.rs`, `embed_text`) hash each word into
one of 384 buckets with FNV-1a. "sjoholm" and "photo" both fall in
bucket 99. The file is named `photo-of-page.jpg`, the title's passage
holds the name, and a body passage is embedded with its title
(`core/index/mod.rs`, `embed_text`). Each passage then has 17 for its
sum of squares and one word in the question's bucket: cosine
1/√17 = 0.2425. A stub stack sets `gateway.search.min_similarity` to
0.2 (`crates/sesh-cli/src/up/compose.rs`). 0.2425 clears it, so the
file is a match by meaning.

**Seen**, in a test of the files feature written for this and not kept:
with the stand-in models, a floor of 0.2, a file of that name and that
text, the stored similarity of both passages to the question is 0.2425;
the search answers with the file, `matched: ["meaning"]`; with the
embeddings cleared it answers nothing; and a search for "Marine", which
is in the text, answers `matched: ["words"]` either way.

**The match is there only after work that runs later.** A passage's
`tsv` is written with the passage, in the read's transaction. Its
embedding is made by the index's deferred work (`core/index/mod.rs`,
`put` adds `embed`; `embed` asks the model), which is a background
purpose of the model channel (`core/seams/model.rs`, `EMBED`,
`background: true`) and waits while a run of the owner's agent is
going. The step waits until every file reads as read and then searches.
When the photo's passages have their embeddings by then, the accident
happens and the row passes; when they do not, the search answers
nothing, which is the truth, and the row fails. The step comes right
after the one that stops and starts the stub model server
(`L-MDL-023`), which can only make that work later. That the embeddings
were missing in the 8 failing runs is read from the code and the
reproduction; no run's log shows it, because the failure does not say
how the search answered (FR-007 changes that).

So the 30 passes were the accident and the 8 failures were the true
result. The row's record, `found = true`, was written from an
accidental pass.

## R3. What "found" has to mean

- **Decision**: a file is found when a result for it is matched by
  `words` or `phrase`.
- **Rationale**: it is what the step's own words say ("found by its
  words"), it is true or false from the moment the file is read, and no
  stand-in's hashing can make it true. Every row's `found_by` is a word
  of the file's text or its quoted name, so a file that is really found
  is always found this way.
- **Alternatives considered**:
  - *Wait for the embeddings, then count any result.* Passes on every
    run, by the accident, and keeps a record that is not true. Refused.
  - *Give the stand-ins more buckets, or a stub stack a higher floor.*
    Removes this accident but not the dependence on later work, and
    changes every stack test's and the eval's stand-in results. Not in
    this change; named in the pull request.
  - *Search for a word Tesseract does read ("Marine").* Passes, but
    leaves a photo whose first letters are misread and a rule that
    still counts accidents. Refused in favour of D1 with D3.
  - *Run the job again when it fails.* It is what happened for two
    days. Refused (FR-008).

## R4. A photo the reader reads

The fixture is `page(PAGE[:3])`, an 850 by 1100 page with 34-pixel text
starting 20 pixels from its edge, turned 3 degrees with the corners
filled dark, halved to 425 by 550, JPEG quality 60. The turn puts the
dark wedge against each line's first letter. Read here with the same
Tesseract, through the converter's own PNG:

| Margin | 425 wide | 638 wide | 850 wide |
|---|---|---|---|
| 20 (today) | 5joholm / invoice | sjoholm / invoice | sjoholm / invoice |
| 60 | Sjoholm / Invoice | Sjohoim / Invoice | Sjoholm / Invoice |
| 100 | Sjoholm / Invoice | Sjoholm / Invoice | Sjoholm / Invoice |

A larger picture alone does not cure it; the margin does. At 100
pixels, a printed page's margin, the three lines are read word for word
at every size, and at 425 wide with no line of noise before them. The
probe read that candidate on the thirty runners: 90 reads of 90 gave

```text
Sjoholm Marine Service
Invoice 4471
Engine service, sjark Terna
```

- **Decision**: margin 100, the same turn, the same 425 by 550, the
  same quality.
- **Rationale**: it stays the small, turned phone photo its row
  describes, changes nothing but where the text stands, and has the
  widest clearance of what was tried.
- **Alternatives considered**: a straight photo (loses "slightly
  turned", which is what the converter's orientation check is there
  for); a larger file (no gain, as the table shows).

This session's Pillow (13.0.0, DejaVu Sans) makes the committed
fixture's bytes from the script as it is on main (checksum
`0579d130…`), so the new fixture is made by the script, not by hand.

## R5. Noted, not changed

- The converter answers a picture whose OCR failed as a picture with no
  text (`sesh-converter/src/lib.rs`, `unwrap_or_default`). It was a
  suspect and is not the cause: OCR does not fail here.
- The other pictures of the corpus (`photo.png`, `photo-gps.jpg`,
  `photo-no-zone.jpg`, `photo.webp`, `photo.gif`) were read the same on
  all thirty runners, each with its words.
- The fake model router of the gateway's tests hashes words as the stub
  does (`core/testing/fakes.rs`, `hashed_vector`), with the same
  buckets; its tests set their own floor and ask their own questions.
