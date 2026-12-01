# Implementation Plan: Inference configuration is required at setup

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

`sesh.toml` gains `[context]`, tokens per alias. A real install is
complete only with three models, the embedding model's vector size and
their context limits. `sesh init` takes each as a flag and refuses an
incomplete result; `sesh up` refuses an incomplete install before doing
anything; `sesh doctor` fails `inference-setup`. `sesh up` writes the
limits into the gateway's settings, and the model channel keeps each
call within its model's limit: a text call that can't fit is refused as
too long, and texts to embed or score are cut.

## Technical Context

**Language/Version**: Rust (CLI, gateway, shared types), `#![forbid(unsafe_code)]`

**Primary Dependencies**: none new

**Storage**: none; no schema change

**Testing**: unit tests beside the code; `channel_stack` checks the gateway's settings hold the limits

**Constraints**: commands that don't start the stack keep loading an incomplete `sesh.toml`; stub mode asks the operator for nothing

**Scale/Scope**: about 400 lines of Rust and tests

## Constitution Check

| Principle | How this holds |
| --- | --- |
| VI. Configuration from its owner | limits and models come only from `sesh.toml`, the operator's file; nothing an agent wrote sets them |
| VII. Local-first | every alias is on the household's own server |
| IX. Swappable inference | a model's size and limit are settings beside its alias; nothing in code knows a model |
| X. Every guarantee is executable | each FR has a unit test; the refusal in `sesh up` is tested before any Compose call |

**ADR 0035** is written with the code.

## Design

- **`Config`** (`crates/sesh-cli/src/config.rs`): `context:
  BTreeMap<String, u32>`; `validate` checks keys and values (FR-001);
  `missing_inference() -> Vec<Missing>` lists FR-002's gaps, each with
  its TOML line and its `sesh init` flag; `context_limits()` gives the
  limits as the gateway should have them (the stub's and the inference
  stack's own in stub mode; `sesh-vision` following `agent-main`).
- **`sesh init`**: flags `--context`, `--embed-model`,
  `--embed-dimensions`, `--embed-context`, `--rerank-model`,
  `--rerank-context`; refuses an incomplete result (FR-003).
- **`sesh up`**: `missing_inference` first, before the lock's work
  (FR-004); `effective_gateway` sets `channel.context` (FR-008).
- **`sesh doctor`**: `inference-setup`, from the config alone (FR-006).
- **`ChannelSettings.context`** (`sesh-core`): alias to tokens, written
  by `sesh up`.
- **`model.rs`**: `Failure::TooLong`; `tokens(bytes) = bytes / 3 + 1`;
  a text call's estimate is its instructions, data line, content and
  512 for each image; the reply's `max_tokens` is capped by what is
  left; texts and passages are cut to `limit * 3` bytes at a character
  boundary (FR-009 to FR-012).

## Project Structure

```text
specs/029-inference-setup/   spec.md, plan.md, tasks.md
crates/sesh-core/src/lib.rs          ChannelSettings.context
crates/sesh-cli/src/config.rs        [context], missing_inference, context_limits
crates/sesh-cli/src/init.rs, main.rs the flags and the refusal
crates/sesh-cli/src/up/              the refusal; the gateway's settings
crates/sesh-cli/src/doctor/          inference-setup
crates/sesh-cli/src/inference_stack.rs  the tiny models' limits
crates/sesh-gateway/src/model.rs     TooLong, the estimate, the cuts
docs/                                ADR 0035, the architecture document, AGENTS.md, README
```
