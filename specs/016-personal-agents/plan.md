# Implementation Plan: Personal agents in the chat (multi-user)

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **Links:** each household user may carry an Open WebUI email. `sesh up` resolves it to the account id and writes both to `users.toml`, which the gateway already reloads (R2).
- **The boundary:** the chat relay forwards a chat to a personal agent only when the signed Open WebUI user header maps to the agent's owner. Otherwise it answers 403 and audits the refusal, with no content (R3).
- **The model list:** `sesh up` turns on Open WebUI's model access control and grants each personal agent to its owner only, with `agent-main` and Household agents granted to everyone (R1).
- **Agents:**
  - `--owner` becomes required;
  - the guard against personal runtimes goes;
  - Household agents keep today's behaviour (R4).
- **Checks:** `sesh user list` shows the links, and the doctor's `webui-links` check names each gap and its fix (R5).

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`).

**Primary Dependencies**: none new.

**Storage**: two optional fields in `gateway/users.toml`. Model grants live in Open WebUI's own database.

**Testing**: unit tests (`sesh-core` users file, `relay::chat_access`, `webui.rs` against `FakeHttp`, `user.rs`, `agent.rs`, the doctor); `agent_stack` extended (R7).

**Target Platform**: the household stack.

**Project Type**: gateway and CLI changes, plus one Compose setting.

**Performance Goals**: one in-memory lookup per chat request.

**Constraints**:
- **Fail closed:** unknown, unlinked or unverifiable means refuse.
- **No values out:** no passwords, tokens or chat content are printed or logged.
- **Open WebUI is reached only through `webui.rs`.**

**Scale/Scope**: about 2 struct fields, 1 relay check, 3 CLI subcommands, 1 sync step in `up`, 1 doctor check, 1 Compose change, 1 ADR.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | The owner check is in the gateway. Open WebUI's grants are only a convenience. |
| II. One way out | Unchanged. The relay stays the only route from Open WebUI to a runtime. |
| III. Agents never see secrets | Nothing new reaches an agent. The sync uses the admin login the CLI already holds (014), and prints no value. |
| IV. Per-user isolation | **Strengthened:** chats, like tool calls, are now scoped to the agent's owner, and the stack test checks the cross-user refusal. |
| V. Side effects need approval | Unchanged. The live view and approvals go to the owner. |
| VI. Agent content never becomes instructions | Unchanged. |
| VII. Each adopted component behind one module | Open WebUI is still reached only through `crates/sesh-cli/src/webui.rs`. |
| X. Every guarantee is executable | Unit tests for every row of `chat_access`, and `agent_stack` for the two-person case. |

**Gate**: passes. ADR 0022 records the gateway's new scoping rule for chat (AGENTS.md: scoping rules). Post-design re-check: passes.

## Project Structure

### Documentation

```text
specs/016-personal-agents/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── cli.md     # sesh user add --email | link | unlink | list; sesh agent add --owner
│   └── relay.md   # the owner check
└── tasks.md
```

### Source code

```text
crates/sesh-core/src/lib.rs                 # User.email, User.webui_id, validation, by_webui_id
crates/sesh-gateway/src/relay.rs            # chat_access(); 403 + audit before forwarding
crates/sesh-cli/src/webui.rs                # list_users, set_model_grants, sync()
crates/sesh-cli/src/user.rs, main.rs        # add --email, link, unlink, list
crates/sesh-cli/src/agent.rs, main.rs       # --owner required; guard removed
crates/sesh-cli/src/up/mod.rs               # guard removed from preflight; webui::sync after open-webui
crates/sesh-cli/src/doctor/mod.rs           # webui-links
deploy/compose.yaml                         # BYPASS_MODEL_ACCESS_CONTROL / BYPASS_ADMIN_ACCESS_CONTROL = False
crates/sesh-cli/tests/stack/*.rs            # --owner household where agents are added; agent_stack two-person steps
docs/decisions/0022-personal-agents-in-the-chat.md
docs/architecture/solutions-architecture.md, AGENTS.md, README.md
```

**Structure Decision**: no new module or component. The CLI already reaches Open WebUI through `webui.rs`, and the gateway already reads `users.toml`. What talks to what is unchanged, so the diagram stays as it is. The architecture text's chat relay section gains the owner check.

## Complexity Tracking

None.
