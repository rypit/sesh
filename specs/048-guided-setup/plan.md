# Implementation Plan: A guided setup

**Branch**: `claude/hopeful-volta-b0qdi4` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md) | **ADR**: [0049](../../docs/decisions/0049-setup-asks-the-inference-server.md)

## Summary

One new command in the operator's CLI, in three parts, test-first:

1. **The probe** (`crates/sesh-cli/src/setup/probe.rs`): the model
   list and the vector size from an OpenAI-compatible server, over
   the existing `Http` seam, and the two translations of this
   machine's address. Pure but for the seam; tested with `FakeHttp`.
2. **The questions** (`crates/sesh-cli/src/setup.rs`): `plan` reads
   answers as lines from a `BufRead` and writes questions to a
   `Write`, and returns a `Plan`; it writes no file. `apply` calls
   `init::run`, `user::add` and `agent::add_with`. Tested with a
   string of answers and a temporary directory.
3. **The command** (`main.rs`): prerequisites (a new `Compose`
   method, `engine_version`, and `gateway_image::features`), `plan`,
   the yes, `apply`, then the same `up::run` and doctor run the other
   commands use, and the closing lines.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none new; the files `sesh init`, `sesh user add` and `sesh agent add` write

**Testing**: unit tests in `setup.rs` and `setup/probe.rs`; `lifecycle_stack` runs `sesh setup` on its set-up install

**Constraints**: no secret in any output; nothing written before the yes; no terminal library

## Decisions

- **D1 Lines, not a terminal UI.** `Io { input: &mut dyn BufRead,
  out: &mut dyn Write }`. A question is `text [default]: `; Enter
  takes the default; the end of input where an answer is needed is a
  `secrets::Refusal` ("nothing was written"), exit 2.
- **D2 Plan, then apply.** `Plan` holds `Option<InitOptions>`,
  `Option<Person>` and `Option<FirstAgent>`: `None` is "kept". Every
  answer is checked when given, by the same functions the commands
  use (`valid_user_name`, `normalize_email`, `valid_agent_name`, the
  served list), so `apply` does not fail on an answer.
- **D3 Inference is asked when** there is no `sesh.toml`, or its
  `missing_inference()` is not empty. `--stub` only makes a new
  install; with a `sesh.toml` it is kept and said.
- **D4 Defaults on Enter.** Reranking: the one listed id that holds
  `rerank`; embedding: the one other id that holds `embed`, `bge`,
  `e5-`, `gte-` or `minilm`; chat: the one id that is neither. A
  guess from a name, shown to the operator, never taken unseen. More than one candidate: no default. A person's
  name: `$USER` when it is a valid name. The agent's id: `assistant`.
- **D5 The admin email** is the first person's only when there was
  no `secrets.env` before this run. *Withdrawn by ADR 0067: the admin
  email is never a person's.*
- **D6 `engine_version`** on the `Compose` trait: `docker version
  --format {{.Server.Version}}`. A spawn error is "not installed"; a
  failure is "not running"; a major below 25 is "too old" (the same
  bound `old_docker_hint` names).
- **D7 `InitOptions.api_key_env`**, and `sesh init --api-key-env`.
- **D8 The doctor's run moves** out of `main`'s match arm into a
  function both commands call.

## Constitution Check

| Principle | |
| --- | --- |
| I, II, III | Complies. The CLI is trusted-plane Rust; no agent gains a route; no secret value is printed, and the server's key is only named. |
| IV, V | Unchanged: the agent is made by `agent::add_with`, owned by the person. |
| VI | Complies. Model ids are outside text: shown as choices, written as an alias's model, filtered for control characters (ADR 0049 d5). |
| VII | Complies. The one request body sent is the word `sesh`, to the operator's own server. |
| VIII | Complies. No dependency; the probe is one module. |
| IX | Complies. Only the OpenAI-compatible API is called; a context hint is optional and confirmed. |
| X | Unit tests for each scenario; a stack group runs `sesh setup` on its install. |

## Complexity Tracking

None.
