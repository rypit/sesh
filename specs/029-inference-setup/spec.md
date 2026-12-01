# Feature Specification: Inference configuration is required at setup

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "The gateway should be aware of the models' context limits probably, right? How should those be configured" and "we will make inference configurations required during setup". Decided on 2026-12-01: `sesh init` requires the embedding model with its vector size, the reranking model and a context limit for each model; `sesh up` refuses an install that lacks them, naming what is missing.

**Numbering**: `main` holds up to `specs/027`, ADR 0034 and schema step 7 (checked 2026-12-01, no open pull requests). This feature is `specs/029`; its ADR is 0035 and it changes no schema. Files in and out stays `specs/028` and is built after it; its ADR becomes 0036 (schema step 8).

## Context

Since specs/027 the models that search needs come from the household's
inference server, named by the operator. Until they are named, a real
install finds things by phrases and words only, memory's recall is
weaker than it was, and `sesh doctor` only warns. Nothing tells the
operator at setup that three models are needed, not one.

sesh also knows nothing of how much a model can take. The gateway's own
calls (specs/026) carry content whose size is bounded only by limits
written into each purpose. A model with a small window answers such a
call with an error, or cuts the content without saying. Files
(specs/028) will send whole documents on this channel.

So setup asks for everything inference needs, once, and the gateway
keeps every call within the model's limit.

## User Scenarios & Testing *(mandatory)*

The person involved is the admin who sets the stack up.

### User Story 1 - Setup asks for every model, once (Priority: P1)

The admin runs `sesh init` for a real inference server. It asks for the
chat model, the embedding model and its vector size, the reranking
model, and how many tokens each model takes. With any of them missing
it writes nothing and says which.

**Why this priority**: an install that starts half-configured works
worse than the admin expects, silently.

**Independent Test**: run `sesh init` with only a URL and a chat model;
it fails and names each missing setting. Run it with all of them; the
written `sesh.toml` holds them.

**Acceptance Scenarios**:

1. **Given** no `sesh.toml`, **When** the admin runs `sesh init` with
   a URL and a chat model only, **Then** nothing is written and the
   message names the embedding model, its vector size, the reranking
   model and the three context limits, each with the flag that sets it.
2. **Given** all of them, **When** `sesh init` runs, **Then**
   `sesh.toml` holds the three aliases, the vector size and a context
   limit for each alias, and a second run changes nothing.
3. **Given** `--stub`, **When** `sesh init` runs, **Then** it needs
   none of them: the stub's stand-ins and their limits are used.

### User Story 2 - An install that lacks them doesn't start (Priority: P1)

An install made before this feature has only a chat model. The admin
upgrades and runs `sesh up`. It stops before changing anything and
prints the lines to add to `sesh.toml`.

**Why this priority**: the alternative is a stack that runs for months
without meaning search because a warning was missed.

**Independent Test**: with a real-server `sesh.toml` that names only
`agent-main`, `sesh up` exits non-zero before any container is started
or any file written, and its message holds the lines to add.

**Acceptance Scenarios**:

1. **Given** such a `sesh.toml`, **When** `sesh up` runs, **Then** it
   fails before the first Compose or database command, and prints a
   block of TOML with every missing setting.
2. **Given** the same install, **When** the admin runs `sesh backup`,
   `sesh doctor`, `sesh audit` or `sesh secret list`, **Then** they
   work as before; `sesh doctor` fails its `inference-setup` check with
   the same list.
3. **Given** the settings added, **When** `sesh up` runs, **Then** it
   proceeds.

### User Story 3 - No call exceeds its model (Priority: P2)

The gateway knows each model's context limit. A call of its own whose
content can't fit is refused before it is sent, with a reason of its
own. Text to embed or to score is cut to what the model takes, since a
passage's start is what a vector is made from anyway.

**Why this priority**: it turns an error from the model, or a silent
cut, into something the gateway decides and records.

**Independent Test**: with a context limit of 600 tokens for the text
alias, a text call of 4,000 bytes is refused as too long and nothing is
sent; with 512 for the embedding alias, a 6,000-byte passage is sent
cut, and a vector comes back.

**Acceptance Scenarios**:

1. **Given** a text purpose and content larger than its model's limit
   allows, **When** the call is made, **Then** it fails as "too long",
   nothing is sent, and its audit row says so.
2. **Given** texts to embed, one longer than the model takes, **When**
   the call is made, **Then** that text is sent cut at a character
   boundary and every text gets its vector.
3. **Given** a question and passages to score, **When** a passage with
   the question would exceed the limit, **Then** the passage is cut;
   **and when** the question alone exceeds it, **Then** the call fails
   as too long.
4. **Given** a text call that fits, **When** it is sent, **Then** the
   reply's budget is no more than what is left of the model's window.

### Edge Cases

- `sesh-vision` isn't named: it follows `agent-main`'s model and its
  context limit. Named, it needs a limit of its own.
- A context limit for an alias that isn't in `[aliases]`: refused.
- A limit outside 256 to 4,000,000 tokens: refused.
- Stub mode, and the test-only inference stack: the limits are the
  stand-ins' and the tiny models' own, set by sesh; the operator sets
  nothing.
- The gateway estimates tokens from bytes (one token for every three
  bytes of text, which over-counts for most languages). It never asks
  the model to count.
- An operator who gives a limit larger than the server really has gets
  the model's own error, as today; `sesh doctor`'s `model-channel`
  check still shows whether each alias answers.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `sesh.toml` MUST be able to hold a context limit, in
  tokens, for each alias (`[context]`). A key that isn't an alias, or a
  value outside 256 to 4,000,000, MUST be refused.
- **FR-002**: A real (non-stub) install is complete only with:
  `agent-main`, `sesh-embed` and `sesh-rerank` under `[aliases]`; the
  embedding model's vector size (`[gateway.search] dimensions`); and a
  context limit for each of the three, for every other chat alias the
  operator added, and for `sesh-vision` if it is named. Each is said by
  the operator: sesh asks the inference server for none of them, since
  the OpenAI-compatible API reports neither a model's context limit nor
  its vector size.
- **FR-003**: `sesh init` MUST take each of these as a flag, MUST
  refuse to create or change `sesh.toml` when the result would be
  incomplete, and MUST name every missing setting with its flag.
- **FR-004**: `sesh up` MUST refuse an incomplete install before it
  starts, stops or writes anything, printing the settings to add as
  TOML.
- **FR-005**: Commands that don't start the stack (`backup`, `restore`,
  `doctor`, `audit`, `secret`, `user`, `agent`, and the rest) MUST keep
  working on an incomplete install.
- **FR-006**: `sesh doctor` MUST have an `inference-setup` check that
  fails with the same list on an incomplete install.
- **FR-007**: In stub mode nothing is required of the operator. The
  stub's stand-ins, and the test-only inference stack's models, get
  their limits from sesh.
- **FR-008**: The gateway MUST know the limit of every alias it may
  call, from its settings, written by `sesh up`.
- **FR-009**: A text call whose instructions, content and images are
  estimated to exceed its model's limit MUST be refused before sending,
  with a failure distinct from every other, and audited as such.
- **FR-010**: A text call's reply budget MUST be at most what the
  estimate leaves of the model's window.
- **FR-011**: A text to embed, and a passage to score, MUST be cut to
  what the model's limit allows, at a character boundary. A question
  that alone exceeds the limit MUST fail the call as too long.
- **FR-012**: With no limit known for an alias (a gateway run without
  `sesh up`, as the eval's is), calls are sent as before.
- **FR-013**: Every rule above MUST have a test (constitution X).

### Key Entities

- **Context limit**: how many tokens one model takes in a call, said by
  the operator per alias.
- **Complete inference configuration**: FR-002's set.

## Success Criteria *(mandatory)*

- **SC-001**: An admin who follows `sesh init`'s message reaches a
  complete configuration in one more run.
- **SC-002**: No real install starts without an embedding model, its
  vector size, a reranking model and their context limits.
- **SC-003**: No call of the gateway's reaches a model with more than
  its limit, by the gateway's estimate.

## Assumptions

- All aliases are served by the one inference server `sesh.toml` names.
- A model's vector size and context limit are facts about the model
  that the operator can read from its card; sesh doesn't look them up.
- The agent runtime's own turns aren't shortened by this feature. It
  gets `agent-main`'s limit in the gateway's settings for later use
  (files, specs/028).
- **ADR 0035** records: what a complete inference configuration is and
  where it is enforced; context limits as settings per alias; the
  gateway's estimate, and what it does with a call that doesn't fit.
