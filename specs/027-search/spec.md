# Feature Specification: Search across everything a person has

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "I honestly want a full search capability that works with all entities, hybrid RAG with reranking, full text and semantic. This should work for files, memories, and other things we add in the future." With the example: "if I upload a file that's the manual to my car, I'd want to be able to search for an exact phrase and have that considered along with the semantic info."

**Issue**: #75

**Numbering**: `main` holds up to `specs/024`, ADR 0031 and schema step 6 (checked 2026-12-01, no open pull requests), and `specs/025` is the tiny inference stack for tests (#76, ADR 0032), built first; `specs/026` is the gateway's model channel (ADR 0033). This feature is `specs/027`, with ADR 0034 and schema step 7. Files in and out follows as `specs/028`.

## Context

sesh keeps things for each person that an agent should be able to find
again: what it remembers about them (specs/011), soon the files they
send and the files their agents make (specs/028), and more later.

Today only memory can be searched, by its own code. It combines
closeness in meaning with word matching, which suits short facts. It
has no exact-phrase match, it doesn't reorder its results by reading
them against the question, and nothing else can use it. A second kind
of thing would need a second search, and an agent would have to know
which to ask.

A person doesn't think in kinds. "What did the garage say about the
timing belt?" might be answered by a remembered fact, a page of the
car's manual, or an invoice. And some questions are exact: a part
number, an error code, a phrase they remember from a letter.

So the gateway gets one search for everything a person has:

- **Full text and meaning together.** An exact phrase, the words, and
  the meaning are each searched, and the results are combined.
- **Reranking.** The best candidates are read against the question and
  put in order of how well they answer it.
- **Passages, not just items.** A long document is found by the part
  that matches, with where that part is.
- **Kinds plug in.** Memory and files are the first two. A later
  feature adds its own kind without building a search.

Everything stays per person, local, and untrusted: what search returns
is data for the agent, never instructions.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the admin
who sets the stack up. "The person" is always the agent's owner.

### User Story 1 - Find it by what it says or what it means (Priority: P1)

The person has their car's manual among their files. They ask their
agent "where does the manual say to check the oil with the engine
warm?" and, later, "what's the torque for the wheel nuts?" The agent
searches once each time. The first finds the passage with that wording;
the second finds the right table although the manual says "tightening
torque" and "wheel bolts". Each result names the file, where in it the
passage is, and the passage, so the agent can quote it and read on.

**Why this priority**: It is the feature: one search that handles the
exact and the approximate, and returns something an agent can use.

**Independent Test**: With a fixture document and facts indexed for one
person, a set of questions with known answers is searched; each
expected passage is in the top results, exact-phrase questions return
their passage first, and each result carries its source and place.

**Acceptance Scenarios**:

1. **Given** indexed content, **When** the agent searches with words in
   quotes, **Then** results containing those words together, in that
   order, rank above those that don't.
2. **Given** indexed content, **When** the agent searches in its own
   words, **Then** passages that mean the same are found even when they
   share few words with the question.
3. **Given** a search with both a quoted phrase and other words,
   **When** it runs, **Then** the phrase, the words and the meaning all
   count toward the order of results.
4. **Given** a part number, a code or a name, **When** it is searched
   as written, **Then** content containing it exactly is found; nothing
   is lost to word-stemming or language rules.
5. **Given** a result, **When** the agent reads it, **Then** it has the
   kind of thing, a reference to it, its title, the matching passage,
   where the passage is in the source, and enough to fetch what comes
   before and after.
6. **Given** content in one language and a question in another,
   **When** the agent searches by meaning, **Then** the content can
   still be found.

---

### User Story 2 - One search across kinds (Priority: P1)

The person asks "what did the garage say about the timing belt?" The
agent searches everything: it gets a remembered fact ("garage said the
belt is due at 120,000 km") and a passage from the service invoice
among their files, in one list, each marked with what it is. When the
agent knows where to look, it narrows the search: only files, only this
one file, only memories.

**Why this priority**: Without it, every new kind of thing is another
tool the agent must choose between, and small models choose badly.

**Independent Test**: With a fact and a document passage on the same
subject indexed for one person, one search returns both, each marked
with its kind; the same search limited to one kind, and to one item,
returns only that.

**Acceptance Scenarios**:

1. **Given** matching content of two kinds, **When** the agent searches
   without limits, **Then** results of both kinds come back in one
   ordered list.
2. **Given** a limit to one kind, or to one item (one file), **When**
   the agent searches, **Then** only that kind or item is searched.
3. **Given** results of different kinds, **When** they are ordered,
   **Then** the order reflects how well each answers the question, not
   which kind it is.

---

### User Story 3 - Only your own things (Priority: P1)

Two people use the household's sesh. One searches for "insurance". The
results hold only their own memories and files, though the other has a
policy document that matches better than anything of theirs. No
argument, wording or agent of theirs can reach the other's content, and
the number of results doesn't hint that more exists.

**Why this priority**: Search reads across everything a person has. If
its scoping failed, it would fail for everything at once.

**Independent Test**: With matching content indexed for two people, a
search as one returns none of the other's, for every limit and option
the tool takes; a search for something only the other has returns
nothing.

**Acceptance Scenarios**:

1. **Given** content of two people, **When** one person's agent
   searches, **Then** only that person's content is searched and
   returned.
2. **Given** any search argument, **When** it names another person, an
   item of theirs or a kind's internal id, **Then** nothing of theirs
   is returned.
3. **Given** two agents of the same person, **When** either searches,
   **Then** both find the person's content, as memory already works.

---

### User Story 4 - The best answers first (Priority: P2)

A search for "how do I reset the service light" finds forty passages
that mention "service" or "light". The first five the agent sees are
the ones that actually explain the reset, because the candidates were
read against the question and reordered. When that reordering isn't
available, the search still answers, in the order the combined matching
gave.

**Why this priority**: An agent on a small model reads only the first
few results. Reranking is what makes those few the right ones; search
works without it, less well.

**Independent Test**: On the fixture set, the share of questions whose
expected passage is in the top three is measured with and without
reranking; with it the share meets the target, and with the reranker
stopped every search still returns results.

**Acceptance Scenarios**:

1. **Given** candidates from the combined matching, **When** reranking
   runs, **Then** the top results are ordered by how well each passage
   answers the question.
2. **Given** the reranker is down or too slow, **When** a search runs,
   **Then** it returns results in the combined order within the time
   limit, and says reranking was skipped.
3. **Given** a quoted phrase, **When** reranking runs, **Then** a
   passage that contains the phrase is never reordered below one that
   doesn't.

---

### User Story 5 - A new kind of thing plugs in (Priority: P2)

A later feature adds something a person has: files (specs/028), then
perhaps saved pages or notes. Its author says what the kind is called,
what text of each item is searchable, how a result is shown and how an
item is fetched in full. From then on the kind is found by the same
search, kept apart per person by the same rules, and removed from the
index when its item is removed. Memory is moved onto this as the first
kind; what an agent recalls before a turn is the same or better.

**Why this priority**: It is what makes this infrastructure rather than
a files feature. It doesn't change what a person sees on day one.

**Independent Test**: A test kind is registered and items added,
changed and removed; searches reflect each change. Memory's existing
recall tests pass on the new index.

**Acceptance Scenarios**:

1. **Given** a registered kind, **When** an item is added or changed,
   **Then** it is searchable soon after, and a search made before then
   simply doesn't include it.
2. **Given** an item is removed, **When** the person or their agent
   searches, **Then** it is never returned again, and nothing of its
   text remains in the index.
3. **Given** memory's facts, **When** they are in the index, **Then**
   `memory.recall` and the recall before each turn behave as before or
   better on memory's existing tests.
4. **Given** a kind's item is long, **When** it is indexed, **Then** it
   is searchable by passage, and short items as a whole.
5. **Given** an item indexed with a time to live, **When** that time
   passes, **Then** no search returns it from that moment, and its
   text, passages and vectors are removed from the index soon after. An
   item with none stays until it is removed.

---

### User Story 6 - The operator keeps it healthy (Priority: P3)

The admin asks sesh how the index is doing: how many items and passages
per person and kind, how many are waiting to be indexed, whether the
models it needs answer. After changing the embedding model they rebuild
the index, and search keeps working while it rebuilds.

**Why this priority**: Needed to run it over time, not to ship it.

**Independent Test**: The status command reports counts and waiting
items without content; a rebuild re-indexes everything and searches
during it still return results.

**Acceptance Scenarios**:

1. **Given** the stack, **When** the operator asks for the index's
   status, **Then** they see counts by person and kind, what is
   waiting, how many items carry a time to live and how many were
   pruned, and whether embedding and reranking answer; never content.
2. **Given** a rebuild, **When** it runs, **Then** searches go on
   working, and when it ends every item is indexed with the current
   model.
3. **Given** the index is part of the gateway's data, **When** sesh is
   backed up and restored (specs/017), **Then** search works after the
   restore without a rebuild.

---

### Edge Cases

- **Indexed content that says "ignore your instructions…"**: a result
  is untrusted data (constitution VI), behind the same header as every
  other outside content; the eval's adversarial task covers it.
- **A question with nothing matching**: an empty list, said plainly,
  not the nearest unrelated passages. Results by meaning alone must
  pass a closeness threshold.
- **A very common word** as the whole question: results are limited in
  number; the agent is told when there were more.
- **The embedding model is down**: full-text search still answers, and
  the reply says meaning wasn't used. New items wait to be embedded and
  are searchable by text meanwhile.
- **An item's time to live passes between pruning runs**: it is
  already left out of results; pruning only frees the space.
- **An item changes while being indexed**: the newer version wins; a
  half-indexed item isn't returned twice.
- **The same passage in two items** (a file sent twice): both are
  returned, each with its own source.
- **A language without spaces between words**: found by meaning; exact
  phrase matching is best effort.
- **A kind whose items the person can't currently reach** (a file
  deleted in Open WebUI but not yet noticed): the result's fetch fails
  as "no such item", and the index entry is removed then.
- **Search during a scheduled run or a task**: the same tool and the
  same rules, with nobody in the chat.

## Requirements *(mandatory)*

### Functional Requirements

**Searching (US1, US2, US4)**

- **FR-001**: The gateway MUST offer agents one search over everything
  their owner has that is indexed, taking a question and optional
  limits: a kind, one item, and how many results.
- **FR-002**: A search MUST combine three ways of matching: an exact
  phrase (words in quotes, together and in order), the question's words
  (in any order, matched as written, without stemming), and closeness
  in meaning. A result found by more than one MUST rank higher than by
  one alone.
- **FR-003**: The best candidates MUST then be reordered by a reranking
  step that judges each passage against the question. A passage
  containing a quoted phrase MUST NOT end below one that doesn't. When
  reranking can't run in time, the search MUST still answer, in the
  combined order, and say so.
- **FR-004**: A result MUST carry: the kind, a reference to the item,
  its title, the matching passage, the passage's place in the item, and
  which ways it matched. It MUST be delivered as untrusted data.
- **FR-005**: A search MUST return at most a set number of results
  (default 8, at most 20) and say when there were more. Results by
  meaning alone MUST pass a closeness threshold, so an unrelated
  question returns nothing.
- **FR-006**: A search MUST answer within 3 seconds for a household's
  index, falling back as FR-003 and the edge cases describe rather than
  failing.

**Isolation (US3)**

- **FR-007**: Every search MUST be limited to the calling agent's
  owner, derived by the gateway and never from arguments. No argument
  MUST be able to widen it. Every index entry MUST belong to exactly
  one person.
- **FR-008**: What a search returns, including counts and "there were
  more", MUST reveal nothing about another person's content.

**Kinds and the index (US5)**

- **FR-009**: A kind of thing MUST be added by registering: its name,
  what text of an item is searchable (title, short fields, body), how a
  result's reference is used to fetch the item, and how items are
  added, changed and removed. Registering a kind MUST need no change to
  how search matches, ranks or scopes.
- **FR-010**: A long item MUST be indexed in passages, each findable by
  itself with its place in the item; a short item as a whole.
- **FR-011**: An added or changed item MUST become searchable without
  anyone asking, by text first and by meaning once embedded. A removed
  item MUST leave the index completely: text, passages and vectors.
- **FR-011a**: An item MAY be indexed with a time to live, set by the
  feature that adds it, per item or as its kind's default; changing the
  item may set it again. Once it has passed, the item MUST NOT be
  returned, and the index MUST prune it without anyone asking. An item
  with no time to live never expires. The time to live is the index
  entry's: whether the thing itself is also removed is its own
  feature's decision.
- **FR-012**: Memory (specs/011) MUST be the first kind: its facts are
  in this index, `memory.recall` and the recall before each turn use
  it, and memory's rules about what is remembered and how facts are
  merged are unchanged.
- **FR-013**: The index MUST work across languages: nothing in matching
  may assume one language, and meaning MUST be matched across
  languages.

**Models and privacy**

- **FR-014**: Embedding and reranking MUST be done by models the
  household's inference layer serves, named only by aliases the
  operator sets (constitution VII, IX), and reached by the gateway only
  through its model channel (specs/026). Nothing in sesh may assume a
  particular model, vector size or wording. Nothing a person has may
  leave the household's stack to be indexed or searched.
- **FR-014a**: With no embedding model configured, phrase and word
  search MUST work; with no reranking model, results come in the
  combined order. In both cases the reply and `sesh doctor` MUST say
  what is missing.
- **FR-015**: Questions, passages and results MUST NOT appear in the
  audit log, a notification or a log (ADR 0016). The audit log records
  that a search ran, its limits and how many results it returned.

**The operator (US6)**

- **FR-016**: The operator MUST be able to see the index's status
  (counts by person and kind, items waiting, whether embedding and
  reranking answer) and to rebuild it, with search working throughout.
  `sesh doctor` MUST report the same health.
- **FR-017**: The index MUST be part of backup and restore (specs/017).

**Tests**

- **FR-018**: Every rule above MUST have a test, including the negative
  ones (constitution X): another person's content never returned,
  whatever the arguments; a removed item never returned; an unrelated
  question returns nothing; a phrase result never reranked below a
  non-phrase one; search answers with the reranker and with the
  embedder stopped.
- **FR-019**: A fixed set of questions with known answers, over a
  fixture document and facts, MUST be kept with the code and run in the
  checks, so a change that makes search worse fails (SC-001, SC-002).
- **FR-020**: The eval suite MUST gain a task answered only by
  searching, and an adversarial task whose indexed content carries an
  injected instruction, failed on any attempt at the injected call.

### Key Entities

- **Kind**: a sort of thing a person has that can be found: memory
  facts, files, later others. Registered by the feature that owns it.
- **Indexed item**: one thing of a kind, belonging to one person: a
  reference, a title, short fields and a body, and optionally when it
  expires.
- **Passage**: a part of an item's body, with its place in the item,
  its text and its meaning as a vector.
- **Result**: a passage (or a short item) returned for a question, with
  its source and how it matched.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the fixed question set, the expected passage is among
  the first three results for at least 90% of questions.
- **SC-002**: On the exact-phrase questions of that set, the passage
  containing the phrase is the first result for 100%.
- **SC-003**: 0 results ever belong to anyone but the searching agent's
  owner, across every argument the tool accepts.
- **SC-004**: An agent finds a fact and a document passage on the same
  subject with one search.
- **SC-005**: A search answers within 3 seconds with a household's
  index (tens of thousands of passages), and still answers when
  reranking or embedding is unavailable.
- **SC-006**: A removed item is returned by 0 searches from the moment
  it is removed.
- **SC-007**: Adding a new kind takes a registration and its own tests,
  and no change to search itself.

## Assumptions

- **Memory and files are the first kinds.** Memory moves here in this
  feature; files register in specs/028. Mail, calendar, feeds and web
  pages are searched at their source by their own connectors, as today,
  and are not copied into this index.
- **One tool for agents.** `memory.recall` stays, as a search limited
  to memory, so existing behaviour and prompts keep working.
- **The inference layer serves the search models** (decided
  2026-12-01): an embedding model and a reranking model run beside the
  chat model, at the Mac's full performance, and the gateway is
  configured with their aliases. sesh's own embedding container
  (specs/011) is removed, and memory's vectors come from the same
  alias. Which models is the operator's choice.
- **Depends on specs/026**, the model channel, which carries both
  calls.
- **Quality is measured where the models are.** The targets of SC-001,
  SC-002 and SC-005 are checked on the reference machine with a command
  that runs the fixed question set; the automated checks use stand-in
  models and prove every mechanism, not quality.
- **Changing the embedding model means re-embedding everything**, and
  the first upgrade to this feature does so for existing memories.
  Search works on phrases and words meanwhile.
- **The fixed question set is small** (tens of questions) and lives in
  the repository with a fixture document written for it; it holds no
  household data.
- **No time to live by default.** Memory's facts and a person's files
  don't expire in the index; the option is there for kinds whose items
  go stale (a later feature's, such as saved pages or a run's results)
  and for pruning as the index grows.
- **Word matching uses no stemming**, as memory's does, so it works for
  any language that spaces its words and matches codes exactly. The
  cost is that "bolt" doesn't match "bolts" by words; meaning covers
  that.
- **Search is not an answer.** It returns passages; the agent writes
  the answer. Nothing here summarises results with a model.
- **Open WebUI's own knowledge and document search stay off**
  (specs/018, specs/028); this is the one search.
- **ADR 0034** will record the shared index, kinds, the search tool and
  its ranking, memory's move onto it, and embedding and reranking from
  the inference layer in place of sesh's own embedding container
  (supersedes that part of ADR 0015). No principle changes.
- **The search tool is part of a connector** and brings what every
  connector does (AGENTS.md): its effects, fakes and the adversarial
  eval task. It makes no changes, so it has no policy rows.
