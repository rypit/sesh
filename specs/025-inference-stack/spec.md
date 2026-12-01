# Feature Specification: An inference stack for tests

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "For CI, we could explore a lightweight inference stack to use as a stand-in for testing. Tiny models. … We could also include a small/lightweight chat model to it. It needs to be tiny. … Make the small AI stack a separate issue and let's take that on first."

**Issue**: #76

**Name**: the inference stack (the household, 2026-12-01; first drafted as "the tiny stack"). "Tiny" describes its models. A household's own server is "the inference server".

**Numbering**: `main` holds up to `specs/024`, ADR 0031 and schema step 6 (checked 2026-12-01, no open pull requests). This feature is `specs/025`, with ADR 0032 and no schema change. It is built first; the gateway's model channel (`specs/026`), search (`specs/027`, #75) and files (`specs/028`) follow and use it.

## Context

In a household, sesh's models are served by an inference server on the
machine's own hardware, behind the alias router. Tests have no such
server. Every stack test and every `sesh eval` run in CI talks to the
stub model server instead, which plays scripted answers.

The stub is the right tool for exact behaviour: "this agent calls this
tool with these arguments, then says this". It proves nothing about
real inference:

- that the router passes each kind of call to an inference server and
  back in the shape sesh expects: a chat, a streamed chat, an
  embeddings call, a rerank call;
- that real vectors and real scores do what search needs;
- that an upgrade of the router or a change in sesh's requests didn't
  break any of that.

The next features lean on real inference more than anything before
them. Embedding and reranking move to the inference layer behind
aliases, and sesh's own embedding container is retired (specs/027);
the gateway gets a channel of its own to models (specs/026); files are
read by a model (specs/028). Without a stand-in, CI would test all of
it against made-up numbers and scripted text.

So tests get a small inference stack of their own: tiny models, served
where a household's inference server would be, used only in tests. It
sits beside the stub, not in its place.

## User Scenarios & Testing *(mandatory)*

The people involved are whoever develops sesh (a person or an agent
session) and the reviewer reading CI's result. No household user is
involved: nothing here ships to a household.

### User Story 1 - CI proves the real path for search's models (Priority: P1)

A change is pushed. CI starts the test stack with the inference stack in
place of an inference server. A test asks the router for vectors for
three sentences and gets three vectors of the size the tiny embedding
model declares; two sentences that mean the same are closer than two
that don't. Another asks the router to rerank two passages against a
question, and the obviously relevant one scores higher. Both went
through the router with the aliases a household would use.

**Why this priority**: It answers the open question the search feature
depends on (does the router carry embeddings and rerank calls, and in
what shape), and it is what lets search be tested on real numbers.

**Independent Test**: With the inference stack up, an embeddings call and a
rerank call through the router succeed with the expected shapes and
the two sanity comparisons hold.

**Acceptance Scenarios**:

1. **Given** the test stack with the inference stack, **When** a caller with
   a router key asks the `sesh-embed` alias for embeddings of several
   texts, **Then** it gets one vector per text, all of the declared
   size.
2. **Given** two texts with the same meaning and one unrelated,
   **When** they are embedded, **Then** the two alike are closer to
   each other than either is to the third.
3. **Given** a question, a passage that answers it and one that
   doesn't, **When** the `sesh-rerank` alias is asked to score them,
   **Then** the answering passage scores higher.
4. **Given** the same calls repeated, **When** the results are
   compared, **Then** they are the same every time.

---

### User Story 2 - A real model answers a chat, end to end (Priority: P1)

A test sends a short chat to the `agent-main` alias through the router,
once plainly and once streamed. A tiny chat model answers. The test
checks that an answer came, in the shape sesh's runtime and relay
expect, within the time allowed. It doesn't check what the answer
says. A further test sends the request an agent turn sends, tools
included, and checks the reply is well formed whether or not the tiny
model chose to call a tool.

**Why this priority**: It is the one path every feature rests on, and
today only scripted answers have ever travelled it in CI.

**Independent Test**: With the inference stack up, a plain chat, a streamed
chat and a chat with tools offered each return a well-formed reply in
time.

**Acceptance Scenarios**:

1. **Given** the inference stack, **When** a chat is sent to `agent-main`
   through the router, **Then** a non-empty answer comes back in the
   standard reply shape.
2. **Given** the same chat streamed, **When** the reply is read,
   **Then** it arrives as a well-formed stream that ends properly.
3. **Given** a chat with tools offered, **When** the reply comes,
   **Then** it is either an answer or a tool call in the standard
   shape; a test fails only on a malformed reply, never on the model's
   choice.
4. **Given** one agent turn through the runtime with the tiny chat
   model, **When** it ends, **Then** the turn completed without an
   error, whatever the answer said.

---

### User Story 3 - It can never reach a household (Priority: P1)

A household's operator runs `sesh up`. Nothing of the inference stack is
started, pulled or referred to: it exists only in the test overlay.
The stack that runs with the household's protections (`SESH_STUB_STRICT`,
`production_stack`) doesn't include it either. The tiny models
themselves hold nothing of anyone's: they are public models, pinned.

**Why this priority**: A test fixture that leaks into a real stack is
worse than no fixture. The rule has to be checked, not assumed.

**Independent Test**: The production Compose file names no inference-stack
service or image; `production_stack` shows none running; `sesh doctor`
on a non-test stack reports nothing about it.

**Acceptance Scenarios**:

1. **Given** the production Compose file, **When** it is read, **Then**
   it names no inference-stack service, image, network or setting.
2. **Given** a stack started without the test overlay, **When** its
   services are listed, **Then** none is the inference stack.
3. **Given** the inference stack running in a test, **When** its network is
   inspected, **Then** it can be reached only by the router and can
   reach nothing itself.

---

### User Story 4 - A developer chooses per test: the stub or the inference stack (Priority: P2)

A developer runs a stack test locally. By default the stub answers, as
today, and nothing is slower. With one setting, the aliases are served
by the inference stack instead. A test that needs exact scripted behaviour
keeps the stub; a test that needs real inference says so. Both can be
used in one test run: the stub for the agent's scripted conversation,
the tiny models for embeddings and reranking.

**Why this priority**: It makes the inference stack usable day to day, and
keeps today's tests exactly as fast and exact as they are.

**Independent Test**: The same stack test passes with the stub alone
and, with the setting on, with embeddings served by the inference stack
while the scripted conversation still comes from the stub.

**Acceptance Scenarios**:

1. **Given** no setting, **When** the test stack starts, **Then** the
   stub serves every alias as today and the inference stack isn't started.
2. **Given** the setting, **When** the test stack starts, **Then** each
   alias is served by the stub or by the inference stack as the test asked,
   alias by alias.
3. **Given** a developer's Mac or an x86 CI machine, **When** the
   inference stack is built and run, **Then** it works on both, on the CPU.

---

### User Story 5 - It stays tiny, pinned and legal (Priority: P2)

The reviewer can see what the inference stack is made of: which server and
which models, each pinned to an exact revision and checked by hash when
the image is built, each with its licence recorded. Nothing is
downloaded when tests run. Its image size, memory and the time it adds
to CI are measured and under a stated cap; a change that breaks a cap
fails.

**Why this priority**: Test fixtures grow quietly. A cap and a list
keep this one honest.

**Independent Test**: The image build fails on a hash mismatch; a check
compares the image's size and the stack's memory limit with the caps;
the licences are listed in the repository.

**Acceptance Scenarios**:

1. **Given** the image build, **When** a model file's hash differs from
   the pinned one, **Then** the build fails.
2. **Given** the built image, **When** tests run, **Then** nothing is
   fetched from outside.
3. **Given** the caps, **When** the image or its memory limit exceeds
   one, **Then** a check fails.
4. **Given** each model and the server, **When** the repository is
   read, **Then** its source, revision and licence are recorded, and
   each licence allows this use.

---

### User Story 6 - A tiny model that can see, if one fits (Priority: P3)

Files will be read by a model that takes images (specs/028). If a
vision model exists that is small enough for the caps and has a usable
licence, the inference stack serves it behind an alias and a test sends it a
small image and gets text back. If none fits, that purpose stays on the
stub in tests, and this feature records why.

**Why this priority**: Useful for a later feature, and not certain to
be possible within "tiny".

**Independent Test**: Either a vision call through the router returns
text for a test image, or the decision not to include one is recorded
with the sizes and licences found.

**Acceptance Scenarios**:

1. **Given** a vision model within the caps, **When** an image is sent
   to its alias through the router, **Then** text comes back in the
   standard shape.
2. **Given** none within the caps, **When** this feature is done,
   **Then** the finding is recorded and nothing is added.

---

### Edge Cases

- **A tiny chat model gives a different answer on another machine**:
  no test may depend on what it says, only on the shape and the time.
  Settings that reduce variation (no sampling, a fixed seed) are used
  anyway.
- **A tiny model returns nonsense or an empty answer**: an empty
  answer fails the "an answer came" check and is retried once; if a
  model does this often it is the wrong model.
- **CI is slow on a busy runner**: time limits for inference-stack tests are
  generous, and a test that needs real speed doesn't belong here.
- **The router refuses or reshapes a rerank call**: that is the finding
  this feature exists to make; it is recorded, with the way sesh will
  make the call instead.
- **A test accidentally depends on the inference stack**: with the setting
  off it must fail clearly ("this test needs the inference stack"), not
  hang.
- **The eval suite (`sesh eval`)**: stays on the stub's scripts in CI;
  running it against the tiny chat model would only measure a tiny
  model.
- **A model's licence changes upstream**: the pin is to a revision, and
  the recorded licence is that revision's.

## Requirements *(mandatory)*

### Functional Requirements

**What it serves (US1, US2, US6)**

- **FR-001**: The test stack MUST be able to include an inference
  stand-in that serves, through the alias router and with the aliases a
  household uses: an embedding model (`sesh-embed`), a reranking model
  (`sesh-rerank`) and a chat model (`agent-main`).
- **FR-002**: An embeddings call through the router MUST return one
  vector per text, of the model's declared size, and the same vectors
  for the same texts every time.
- **FR-003**: A rerank call through the router MUST return a score for
  each passage, and the same scores for the same input every time.
- **FR-004**: A chat call through the router, plain and streamed, with
  and without tools offered, MUST return a well-formed reply.
- **FR-005**: Each model MUST be as small as does the job: the caps of
  FR-013 bound them together.
- **FR-006**: A vision model MUST be included only if one fits the caps
  and has a usable licence; otherwise the finding MUST be recorded.

**Beside the stub (US4)**

- **FR-007**: With no setting, the test stack MUST behave exactly as
  today: the stub serves every alias and the stand-in isn't started.
- **FR-008**: A test run MUST be able to choose, alias by alias,
  whether the stub or the stand-in serves it, so scripted conversations
  and real embeddings can be used together.
- **FR-009**: Tests against the tiny chat model MUST assert only that a
  reply came, well formed and in time; never its wording or its choice
  to call a tool.
- **FR-010**: A test that needs the stand-in MUST fail with a clear
  message when it isn't running.

**Never in a household (US3)**

- **FR-011**: The stand-in MUST exist only in the test overlay. The
  production Compose file, `sesh up` for a household, and the strict
  test stack MUST NOT start, name or depend on it, and a check MUST
  fail if they do.
- **FR-012**: The stand-in MUST hold no secret, MUST be reachable only
  by the router, and MUST have no route out.

**Tiny, pinned, legal (US5)**

- **FR-013**: The stand-in's image size, its memory limit and the time
  it adds to CI MUST each have a cap, written down and checked.
  Values: 2 GB of image, 3 GB of memory, 5 minutes of CI time for the
  inference stack's own checks.
- **FR-014**: Every model MUST be baked into the image at a pinned
  revision, each file checked against a recorded hash at build time;
  nothing is downloaded when tests run.
- **FR-015**: The source, revision and licence of the server and of
  each model MUST be recorded in the repository, and each licence MUST
  allow use in this project's tests.
- **FR-016**: The stand-in MUST build and run on x86 CI machines and on
  Apple-silicon developer machines, using the CPU only.

**Findings and tests**

- **FR-017**: This feature MUST record, for the pinned router: whether
  it carries an embeddings call and a rerank call to an OpenAI-style
  inference server, the request and reply shape of each, and what sesh
  must do where it doesn't.
- **FR-018**: Every rule above MUST have a test or a check
  (constitution X), including the negative ones: nothing of the
  stand-in in the production file or a non-test stack; no route out; a
  hash mismatch fails the build; the default test stack is unchanged.
- **FR-019**: The stand-in's own checks MUST pass 20 times in a row in
  CI before any other test is allowed to depend on it.

### Key Entities

- **Inference stack**: the test-only inference stand-in: a server and its
  models, behind the router.
- **Tiny model**: one pinned public model, for one job: embedding,
  reranking, chat, perhaps vision.
- **Selection**: which aliases a test run serves from the stub and
  which from the inference stack.
- **Caps**: the limits on the image's size, the memory and the CI time.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An embeddings call, a rerank call and a chat (plain and
  streamed) each succeed through the router against real models in CI,
  in 20 of 20 consecutive runs.
- **SC-002**: The open question about the router and rerank calls is
  answered in writing, with the request shape sesh will use.
- **SC-003**: With the setting off, every existing stack test takes no
  longer than before, and its results are unchanged.
- **SC-004**: 0 references to the inference stack in the production Compose
  file or in a stack started without the test overlay.
- **SC-005**: The image, its memory limit and its added CI time are
  within their caps.
- **SC-006**: Every model and the server has a recorded source,
  revision, hash and licence.

## Assumptions

- **It stands in for the inference server, not for the stub.** The
  stub keeps every scripted conversation, the eval suite's scripts and
  the fakes of outside services.
- **The existing embedding image is the starting point** for the
  embedding model: a small multilingual model, already pinned and
  hashed, which specs/027 retires from the product. Whether the
  inference stack reuses that server or one that holds several models is for the
  plan.
- **"Tiny" for chat means small enough to answer a short prompt in a
  few seconds on a CI machine's CPU.** It will often answer badly; that
  is accepted (FR-009).
- **Which models** is decided in the plan, by size, licence and speed.
  The spec names none.
- **Other features decide their own use of it.** This feature delivers
  the stack and its own checks; specs/026 to specs/028 say which of
  their tests run on it.
- **Quality on a household's real models stays the reference machine's
  job** (#70, and specs/027's check command).
- **ADR 0032** will record the stand-in as a test-only component: what
  it is, that it never ships, and how it relates to the stub. No
  principle changes; the constitution's rule that stub mode's
  relaxations are listed and absent from the strict stack applies to
  it.
