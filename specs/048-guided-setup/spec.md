# Feature Specification: A guided setup

**Feature Branch**: `claude/hopeful-volta-b0qdi4`
**Created**: 2026-12-12
**Status**: Draft
**Input**: The person asked: "Let's make setup super easy!" Asked which part first, they chose a guided `sesh setup`: one command that asks, in place of `sesh init`, `sesh user add`, `sesh agent add` and `sesh up` typed in order. Installing without a local build, the phone and Google steps, and a developer's environment were offered and not chosen.

**Numbering**: `main` holds up to `specs/047` and ADR 0048 (checked 2026-12-12). This is `specs/048`; its ADR is 0049. It changes no schema.

## Why

To reach a first chat today the operator types five commands in the
right order, the first with eight flags:

```bash
sesh init --inference-url http://<server>/v1 \
  --model <chat model> --context <tokens> \
  --embed-model <embedding model> --embed-dimensions <size> --embed-context <tokens> \
  --rerank-model <reranking model> --rerank-context <tokens>
sesh user add me --email me@example.net
sesh agent add max --features web,weather,… --owner me --runtime agents-sdk
sesh up
sesh doctor
```

Each flag is a fact the operator looks up elsewhere: the models' exact
names on their server, the embedding model's vector size, three
context limits, the list of features. A wrong order or a forgotten
flag is found one refusal at a time; a missing Docker is found after
all of it. Yet the inference server can list its own models, and an
embedding says its own size.

## User Scenarios & Testing

The person involved is the operator, at a terminal on the server.

### User Story 1 - One command from nothing to a chat (Priority: P1)

The operator runs `sesh setup`. It checks Docker and sesh's images
first. It asks for the inference server's address, lists the models
that server has and asks which is the chat, the embedding and the
reranking model; it measures the embedding model's vector size; it
asks each model's context limit, offering the server's own figure
where the server gives one. It asks who the first person is and what
their agent is called and may use. It shows the whole plan, and on a
yes writes it, starts the stack, runs the doctor and says where to
sign in.

**Why this priority**: it is the whole request.

**Independent Test**: with a fake inference server that lists three
models and answers an embedding, answers piped to `sesh setup` produce
the same `sesh.toml`, users file and agents file as the five commands
above, and the closing lines name the chat's address and the account
to sign in as.

**Acceptance Scenarios**:

1. **Given** no install, **When** the operator answers every
   question and says yes, **Then** `sesh.toml` holds the three
   aliases, the measured vector size and the three context limits;
   there is one person, linked to the email they gave, which is also
   the Open WebUI admin account; and one agent of theirs with a
   runtime.
2. **Given** the server lists `qwen3`, `bge-m3` and
   `bge-reranker-v2-m3`, **Then** each question lists them numbered,
   the embedding question offers `bge-m3` and the reranking question
   `bge-reranker-v2-m3` as the answer on Enter, and a number or a
   listed name is taken.
3. **Given** the server's list carries a context limit for a model,
   **Then** that figure is the answer on Enter; **given** none, the
   operator types one, and a figure outside 256 to 4,000,000 is asked
   again.
4. **Given** the operator answers no at the plan, or the answers end
   early, **Then** nothing was written or started.
5. **Given** `sesh setup --stub`, **Then** no inference question is
   asked and the install uses the stub.

### User Story 2 - What is wrong is said before anything is asked (Priority: P1)

Docker is not installed, or not running, or older than sesh needs, or
sesh's images are not built. `sesh setup` says which, and what to do,
before its first question, and exits with the prerequisite code.

**Independent Test**: with a Compose seam whose engine is missing,
stopped, at version 24, or without the gateway image, `sesh setup`
asks nothing, writes nothing and names the remedy.

**Acceptance Scenarios**:

1. **Given** no Docker, **Then** the message says to install it, and
   the exit code is 3.
2. **Given** Docker Engine 24, **Then** the message says sesh needs 25
   or later.
3. **Given** no gateway image, **Then** the message says `make
   images`.

### User Story 3 - Run again, it carries on (Priority: P2)

`sesh up` failed halfway (the inference server was asleep), or the
operator stopped at the plan. They run `sesh setup` again. What is
already there is kept and said; only what is missing is asked; the
stack is started and checked.

**Independent Test**: after a complete setup, a second `sesh setup`
with no answers at all asks nothing, changes no file and goes on to
start the stack.

**Acceptance Scenarios**:

1. **Given** a complete `sesh.toml`, **Then** no inference question
   is asked and the file is unchanged.
2. **Given** a person and no agent, **Then** only the agent is asked
   for, and it is that person's.
3. **Given** a `sesh.toml` that lacks part of the inference
   configuration, **Then** the inference questions are asked again.

### Edge Cases

- The server can't be reached, or answers with an error: the reason
  is said and the address is asked again.
- The server wants a key (401 or 403): the operator is asked for the
  name of an environment variable that holds it. The value is read
  from the environment for the questions and by `sesh up`, as today;
  it is never typed, written or shown.
- The server lists no models, or not as the OpenAI-compatible API
  does: each model's name is typed.
- The embedding can't be made: the reason is said and the vector size
  is typed.
- The server is on this machine (`localhost`, `127.0.0.1`): the
  questions reach it as typed; `sesh.toml` gets
  `host.docker.internal` in its place, which is how the stack's
  router reaches this machine, and setup says so. An address typed as
  `host.docker.internal` is asked at `localhost`.
- A name, an email or a feature that isn't valid is asked again with
  the reason, not refused at the end.
- Several people and no agent: setup asks whose the agent is.
- An install that already has accounts keeps its admin account: the
  first person's email becomes the admin's only when setup makes the
  install.
- A model id, as the server lists it, is text from outside: it is
  shown as a choice and written as the alias's model, never run or
  read as a setting. Ids with control characters are not listed.

## Requirements

### Functional Requirements

- **FR-001**: `sesh setup` MUST do, in order: check prerequisites,
  ask what is missing, show the plan, and on a yes write the
  configuration, the first person and their agent, start the stack
  and run the doctor's checks.
- **FR-002**: Before its first question it MUST check that Docker
  answers, that its engine is version 25 or later, and that the
  gateway image answers; a failure names the remedy and exits 3.
- **FR-003**: It MUST write through what `sesh init`, `sesh user add`
  and `sesh agent add` use, so that the result is the same as theirs,
  and start through what `sesh up` uses. It has no rule of its own
  about what a valid install is.
- **FR-004**: Nothing is written or started before the operator's yes
  to the plan. The plan shows every setting that will be written and
  no secret.
- **FR-005**: It MUST ask the inference server for its models with
  the OpenAI-compatible API's model list, and for the embedding
  model's vector size with one embedding of a fixed word. It calls no
  engine's own API.
- **FR-006**: A context limit is the operator's answer. Where the
  server's model list carries one for the model, under a field setup
  knows, it is offered as the answer on Enter. Setup knows the fields
  `max_model_len`, `context_length`, `context_window` and
  `max_context_length`.
- **FR-007**: The key of an inference server is given only as the
  name of an environment variable; setup writes the name (`[inference]
  api_key_env`) and never the value. `sesh init` takes the same as
  `--api-key-env`.
- **FR-008**: The first agent has a runtime and no scripts. The
  features offered on Enter are those the gateway image serves that
  need no account of the person's connected first; `all` grants every
  served feature; a comma list grants those named.
- **FR-009**: What exists is kept: a complete `sesh.toml`, people,
  agents. Setup says what it kept and asks nothing about it.
- **FR-010**: It ends with where the chat is, which account signs in,
  where its password is kept (never the password), and a pointer to
  the next steps (the phone, Google, `sesh eval`). The account is
  named by its email, which `secrets.env` keeps beside the secrets
  but which is an address, not a secret; it is the one value of that
  file setup prints.
- **FR-011**: `sesh init` and its rules are unchanged (specs/029): it
  is the way for a script, and takes every setting as a flag.

- **FR-012**: On a terminal, setup opens with a banner in the manner
  of an nfo file: the name shaking into place out of noise and
  glitching twice; around it a circuit of nodes and traces, with
  pulses that leave a node on one side, pass through the name and
  reach a node on the other, as an agent's calls pass through the
  gateway (no trace joins the two sides any other way); the pulses
  start from nodes picked afresh at each showing, on either side; and a few
  lines of what sesh is that decrypt under it. It is monochrome, in
  the terminal's greys. It is animated where the terminal takes it, a
  still plain picture under `NO_COLOR` or `TERM=dumb`, and absent
  when the output is not a terminal. It is at most 72 columns, takes
  about two seconds, and comes after the prerequisites are checked.
  It is decoration: no question and no fact the operator needs is in
  it. (Asked for by the person, 2026-12-12, who chose this look over
  a night sky, falling digits, a layered network, matrix arithmetic
  and a ripple.)

## Success Criteria

- **SC-001**: From a built checkout, a first chat needs one command
  and no flag.
- **SC-002**: The operator looks up, outside the terminal, at most
  the context limits the server doesn't report; never a model's exact
  name or a vector size.
- **SC-003**: Piped the same answers, `sesh setup` and the five
  commands write the same `sesh.toml`, users and agents (the tokens
  and keys aside).
- **SC-004**: On a real stack, `sesh setup` run on a set-up install
  asks nothing, changes no file, starts the stack and runs the
  doctor's checks (`lifecycle_stack`). A first run on a real stack is
  the person's to try: the stack tests make their installs with
  test-only features and no linked first person, which setup does not
  offer.

## Assumptions

- The first person is also the install's Open WebUI admin: one
  account to sign in to for a household's first try. More people are
  added with `sesh user add`, as today.
- No terminal library: questions are lines, answers are lines. It
  works over SSH and with piped answers.
- Out of scope, each its own spec if wanted: published images and a
  `sesh` binary; a walk through Tailscale, ntfy and Google; a
  developer's environment.
