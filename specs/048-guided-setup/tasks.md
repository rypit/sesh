---
description: "Task list for spec 048: a guided setup"
---

# Tasks: A guided setup

**Input**: `specs/048-guided-setup/` (spec, plan), ADR 0049

**Tests**: test-first (the constitution). `cli/` is `crates/sesh-cli/src/`. Run one `cargo test` process at a time.

## Phase 1: The probe

- [x] T001 [US1] `cli/setup/probe.rs` tests, failing: the model list is read from `GET <base>/models` (`data[].id`), with a context hint from each known field and none from `meta.n_ctx_train`; ids with control characters or over 200 bytes are dropped; 401 and 403 are "wants a key"; another status, a transport error and a body that isn't a list each say why (FR-005, FR-006; ADR 0049 d4, d5).
- [x] T002 [US1] Tests, failing: the vector size is the length of `data[0].embedding` from `POST <base>/embeddings` with the model and the input `sesh`; an error or an empty vector is none. `for_host` and `for_stack` translate `localhost`, `127.0.0.1` and `host.docker.internal` and leave another host alone (ADR 0049 d7).
- [x] T003 [US1] `cli/setup/probe.rs`: `models`, `vector_size`, `for_host`, `for_stack`. T001 and T002 pass.

## Phase 2: The questions

- [x] T004 [US1] `cli/setup.rs` tests, failing: with a fake server listing `qwen3`, `bge-m3`, `bge-reranker-v2-m3` and answers on Enter where a default is offered, `plan` returns the three models, the measured size, the offered and the typed limits, the person and the agent; `apply` writes what `init::run`, `user::add` and `agent::add_with` write for the same values (SC-003); no file exists before `apply` (FR-004).
- [x] T005 [US1] Tests, failing: a wrong address, an invalid name, email, limit and feature are each asked again; input that ends early is a refusal and nothing is written; `--stub` asks no inference question; a server that wants a key is asked for a variable's name, and only the name is written (FR-007).
- [x] T006 [US3] Tests, failing: after `apply`, a second `plan` with no input asks nothing and `apply` changes no file; a person without an agent is asked only for the agent; an incomplete `sesh.toml` is asked about again (FR-009).
- [x] T007 `cli/init.rs`: `InitOptions.api_key_env`, written to `[inference] api_key_env`; `sesh init --api-key-env` (plan D7), with its test.
- [x] T008 [US1] `cli/setup.rs`: `Io`, `plan`, `Plan::lines`, `apply`, `closing`. T004 to T006 pass.

## Phase 3: The command

- [x] T009 [US2] `cli/host/compose.rs`: `Compose::engine_version`; `cli/setup.rs` tests, failing, then `prerequisites`: no Docker, a stopped Docker, engine 24 and a missing gateway image each name their remedy (FR-002).
- [x] T010 [US1] `cli/main.rs`: `sesh setup [--stub]`: prerequisites (exit 3), plan, the yes, apply, `up::run`, the doctor's checks (moved into a function, plan D8), the closing lines (FR-001, FR-010).
- [x] T011 [US3] `crates/sesh-cli/tests/stack/lifecycle.rs`: a step that runs `sesh setup` on the group's install, with no answers: nothing asked, no file changed, the stack started and the doctor's checks run (SC-004). Written; not yet run (T013). What it prints holds no value of `secrets.env` but the admin's email, which the closing lines name (FR-010).

- [x] T016 `cli/setup/banner.rs` (FR-012), tests first: every frame is one size, at most 72 columns, and the same picture with and without colour; the name and the words are whole only once they settle, the still picture holds no noise, and the name is lowercase; every colour is a grey; no trace crosses the name or shares a cell, each ends beside it, and the still picture holds no pulse; nothing is drawn off a terminal, a plain still under `NO_COLOR` or `TERM=dumb`; each frame but the last is drawn over. `cli/main.rs` plays it after the prerequisites.

## Phase 4: The words

- [x] T012 `README.md` (Try it), `AGENTS.md` (Commands), `docs/architecture/solutions-architecture.md` (the inference row), `specs/029-inference-setup` is history and stays.
- [ ] T013 `make check`; `lifecycle_stack` in CI. Done in the session that wrote this: fmt, clippy, the CLI's unit tests and the principles tests, and the real binary driven with piped answers against a stand-in `docker` and a local model server, up to the first Compose command. Not done there (no Docker daemon): the Compose and stack parts.
- [ ] T015 The person runs `sesh setup` once on a real server, from nothing to a chat (SC-001).
- [ ] T014 The person reads ADR 0049 and says whether it is accepted.
