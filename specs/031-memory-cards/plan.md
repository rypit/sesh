# Implementation Plan: Memory cards in the chat

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-03 | **Spec**: [spec.md](spec.md)

## Summary

Two parts, each its own pull request.

**Part 1, the frames (US3, FR-001 to FR-004; ADR 0037).** Open WebUI's
content policy stops allowing frames from its own address and limits a
script's requests to Open WebUI; its HTML previews get a policy of their
own (`IFRAME_CSP`) under which they can send nothing. On the gateway's
approvals listener one middleware says who may frame each page: the
install's Open WebUI for a page made for a frame, nobody for any other.

**Part 2, the cards (US1, US2, FR-005 to FR-016).** The memories page
served for a frame, opened by a one-hour grant bound to the person and
the page; edit, forget and profile on it; `memory.show()`; the note
opens the card; a history of who changed each memory, when and where,
which never holds the memory's text and never reaches a model (schema
step 9).

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types); HTML with inline script on the gateway's own pages

**Primary Dependencies**: none new

**Testing**: unit tests in each crate; `agent_stack` and `secrets_google_stack` for the headers on a running stack (part 1); `memory_stack` for the card (part 2); a browser check on a running stack, described in each pull request

**Constraints**: Open WebUI is reached only through `webui.rs` (CLI) and `webui_chats.rs` (gateway); the frame rule is set in one place; no memory text in the audit log, a log or the history

## Constitution Check

- **II (no route but the gateway)**: unchanged; part 1 removes a way for a page to send content out of the chat.
- **VI (agent-written content is never configuration)**: who may frame a page comes from `sesh.toml` or `approvals_base_url`, never from a request.
- **VIII (one module per component)**: Open WebUI's policy lives in `webui.rs`; no new module reaches Open WebUI.
- **X (tests, negative ones included)**: a frame on another origin, a frame from a reply's text and a previewed script's request each have a test or a recorded browser check.

## Structure

- `crates/sesh-cli/src/webui.rs`: `content_security_policy`, `IFRAME_POLICY`
- `crates/sesh-cli/src/doctor/webui.rs`: both policies checked
- `crates/sesh-cli/src/config.rs`, `up/compose.rs`: `webui_origins`
- `crates/sesh-core/src/lib.rs`: `GatewaySettings::webui_origins`, `frame_ancestors()`
- `crates/sesh-gateway/src/pages/mod.rs`: `framed_page`, `who_may_frame`
- `deploy/compose.yaml`: `IFRAME_CSP`
- Part 2: `crates/sesh-gateway/src/pages/my_memories.rs`, `connectors/memory.rs`, the memory store, `up::STEPS`
