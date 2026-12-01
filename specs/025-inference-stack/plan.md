# Implementation Plan: An inference stack for tests

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/025-inference-stack/spec.md`

## Summary

A test-only image, `sesh-inference:dev`, runs llama.cpp's server with three
tiny pinned models: a chat model that also takes images, an embedding
model and a reranking model, behind four aliases. In stub mode
`SESH_INFERENCE_STACK` names the aliases it serves through the router, in place of
or beside the stub. A new `inference_stack` test proves each call end to
end, and checks that none of it exists in a stack that didn't ask.

## Technical Context

**Language/Version**: Rust (CLI, shared types), `#![forbid(unsafe_code)]`; a Dockerfile and a shell start script for the test image

**Primary Dependencies**: no new crates. A new test-only component: llama.cpp's server (MIT), pinned by digest, and three models (Apache-2.0), pinned by revision and hash (research R1, R2)

**Storage**: none

**Testing**: unit tests in the CLI and `sesh-core`; a new `inference_stack`; an assertion in `production_stack`; a `make check` guard

**Target Platform**: the test stack (Docker Compose), amd64 and arm64, CPU only

**Project Type**: test infrastructure for a service and CLI

**Performance Goals**: the inference stack's own checks within 5 minutes of CI time; the default test stack no slower

**Constraints**: nothing of it in the production Compose file or a strict stack; no route out; nothing downloaded at test time; image at most 2 GB, memory at most 3 GB

**Scale/Scope**: about 500 lines: the Dockerfile and script, the CLI's selection and rendering, layout, one stack test, CI, documents.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the inference stack is an inference server, untrusted as any; it is reached only by the router |
| II. One way out | it has no route out and no agent reaches it but through the router's aliases |
| III. No secrets to agents | it holds none |
| IV. Per-user isolation | it holds no one's data; the models are public |
| V. Side effects need approval | unchanged |
| VI. Agent-authored content | unchanged; a tiny model's reply is model output like any |
| VII. Local-first | models are baked into the image; nothing is fetched at test time |
| VIII. Adopt before build | llama.cpp's server is adopted rather than a server of sesh's own; it is configured only by `inference_stack.rs` |
| IX. Swappable inference | it is reached only by alias, as a household's server is |
| X. Every guarantee is executable | each FR has a unit, stack or `make check` test, the negative ones included |

**ADR 0032**: a test-only inference stand-in, what it is made of, that
it never ships, and how it relates to the stub.

No gate fails. Nothing to justify under Complexity Tracking.

## Project Structure

```text
deploy/inference.Dockerfile, deploy/inference/{start.sh,models.sha256,MODELS.md}
deploy/compose.inference.yaml
crates/sesh-core/src/layout.rs      the test-only inference network
crates/sesh-cli/src/inference_stack.rs         SESH_INFERENCE_STACK, the aliases, the router entries
crates/sesh-cli/src/render.rs       the inference stack's entries in the router's file
crates/sesh-cli/src/up/             the overlay, the service, the refusals
crates/sesh-cli/tests/stack/inference.rs inference_stack
crates/sesh-cli/tests/stack/production.rs   no inference stack container
crates/sesh-cli/tests/principles.rs the component map
scripts/dev-images.sh, Makefile, .github/workflows/  the image and the job
docs/decisions/0032-inference-stack.md, docs/architecture/, AGENTS.md
```

## Complexity Tracking

None.
