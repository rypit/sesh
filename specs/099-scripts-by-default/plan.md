# Implementation Plan: Scripts on by default

**Branch**: `claude/project-thread-iekczv` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md) | **ADR**: [0097](../../docs/decisions/0097-scripts-are-on-unless-the-operator-turns-them-off.md)

## Summary

One default changes, and what reads it follows:

1. `sesh-core`: `Agent.scripts` reads `true` when the line is absent
   and is written only when `false` (`SCRIPTS_BY_DEFAULT`).
2. `sesh-cli`: `sesh agent add` gives scripts and takes `--no-scripts`;
   it says which way; `sesh eval` takes `--no-scripts` in place of
   `--scripts`.
3. The stack tests turn scripts off for the agent each group runs
   without them, in place of granting them to the other.
4. The words: the constitution (PATCH), ADR 0044's status, ADR 0097,
   the README, `AGENTS.md`, `solutions-architecture.md`, the core
   contract, the eval's Compose comments, the Makefile.

## Technical Context

**Language/Version**: Rust (workspace toolchain)
**Testing**: `cargo test -p sesh-core -p sesh-cli`; the stack groups in CI
**Constraints**: no migration, no alias (ADR 0043 d30)

## Decisions

- **D1**: The default lives in one constant in `sesh-core`, read by
  serde's default, by `skip_serializing_if`, and by `sesh agent add`,
  so the file, the CLI and the gateway can't disagree.
- **D2**: `--no-scripts` on `add` and `eval`, `--scripts on|off` on
  `set`, as clap's flags read most plainly; `--scripts` on `add` and
  `eval` is gone.
- **D3**: The gateway, `sesh up`, the overlay and the doctor are
  unchanged: they already follow `Agent.scripts`.
- **D4**: Stack groups: `household_stack` turns sam's off (ben's are
  on by default), `strict_stack` ben's (sam's on), `lifecycle_stack`
  sam's (ben's on, so its removal still takes an executor), the
  inference groups sam's (the tiny models are tried on direct calls).
  `eval_stack`'s first run is with scripts, its second `--no-scripts`,
  its interrupted run with scripts.

## Constitution Check

- I. Trusted zone: the executor stays untrusted; it now exists for
  every agent with scripts. Reworded, PATCH 4.0.2 (the owner may read
  it as more; the PR asks).
- II. No route but the gateway: unchanged; a script's calls go to the
  gateway's executor port and through the kernel.
- III to X: unchanged. No component, network kind or module reaching a
  component is added (principle VIII's map unchanged).

## Project Structure

`crates/sesh-core/src/lib.rs`, `crates/sesh-cli/src/{agent,main,setup}.rs`,
`crates/sesh-cli/src/up/mod.rs` (tests), `crates/sesh-cli/src/eval/{mod,store}.rs`,
`crates/sesh-cli/tests/stack/{support,household,strict,lifecycle,inference,eval}.rs`,
`deploy/eval/*.yaml` (comments), docs as above.

## Complexity Tracking

None.
