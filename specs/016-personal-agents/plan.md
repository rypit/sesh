# Implementation Plan: Personal agents only (multi-user, no Household)

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **Links:** each user may carry an Open WebUI email. `sesh up` resolves it to the account id and writes both to `users.toml`, which the gateway already reloads (R2).
- **The boundary:** the chat relay forwards a chat to a personal agent only when the signed Open WebUI user header maps to the agent's owner. Otherwise it answers 403 and audits the refusal, with no content (R3).
- **The model list:** `sesh up` turns on Open WebUI's model access control and grants each agent to its owner only, with `agent-main` granted to everyone (R1).
- **Agents:** `--owner` becomes required, and the guard against personal runtimes goes (R4).
- **No Household** (R9): no built-in owner or reserved name, no shared memory, documents, feeds, Google or site logins, no shared approval topic or ntfy account. `sesh up` stops on a leftover Household agent, naming the fix. Constitution 2.0.0.
- **Checks:** `sesh user list` shows the links, and the doctor's `webui-links` check names each gap and its fix (R5).

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`).

**Primary Dependencies**: none new.

**Storage**: two optional fields in `gateway/users.toml`. Model grants live in Open WebUI's own database.

**Testing**: unit tests (`sesh-core` users file, `relay::chat_access`, `webui.rs` against `FakeHttp`, `user.rs`, `agent.rs`, the doctor); `agent_stack` extended (R7).

**Target Platform**: the home server's stack.

**Project Type**: gateway and CLI changes, plus one Compose setting.

**Performance Goals**: one in-memory lookup per chat request.

**Constraints**:
- **Fail closed:** unknown, unlinked or unverifiable means refuse.
- **No values out:** no passwords, tokens or chat content are printed or logged.
- **Open WebUI is reached only through `webui.rs`.**

**Scale/Scope**: about 2 struct fields, 1 relay check, 3 CLI subcommands, 1 sync step in `up`, 1 doctor check, 1 Compose change, 1 ADR, a constitution amendment; the Household removed from about 40 files, mostly tests and fakes.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | The owner check is in the gateway. Open WebUI's grants are only a convenience. |
| II. One way out | Unchanged. The relay stays the only route from Open WebUI to a runtime. |
| III. Agents never see secrets | Nothing new reaches an agent. The sync uses the admin login the CLI already holds (014), and prints no value. |
| IV. Per-user isolation | **Strengthened and amended:** chats, like tool calls, are scoped to the agent's owner, and nothing is shared: the Household's shared accounts and data go. Version 2.0.0 (MAJOR: the product's scope changes). |
| V. Side effects need approval | Unchanged. The live view and approvals go to the owner. |
| VI. Agent content never becomes instructions | Unchanged. |
| VII. Each adopted component behind one module | Open WebUI is still reached only through `crates/sesh-cli/src/webui.rs`. |
| X. Every guarantee is executable | Unit tests for every row of `chat_access`, and `agent_stack` for the two-person case. |

**Gate**: passes, with IV and the Assistant mode amended in this feature (T001). ADR 0022 records the chat scoping rule and the Household's removal. Post-design re-check: passes.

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
crates/sesh-gateway/src/{owners.rs,connectors/{memory,docs,feeds}.rs,pages/*.rs,google.rs,notify.rs}  # Household removed
crates/sesh-cli/src/{ntfy.rs,secrets.rs,secret_cmd.rs,init.rs,credential.rs,feed.rs,memory.rs,google.rs,eval/*}  # Household removed
crates/sesh-stub-llm/src/fake_*.rs          # Household fixtures move to `eval`
crates/sesh-cli/tests/stack/*.rs            # Household fixtures move to users; agent_stack two-person steps
.specify/memory/constitution.md             # 2.0.0
docs/decisions/0022-personal-agents-in-the-chat.md
docs/architecture/solutions-architecture.md, AGENTS.md, README.md
```

**Structure Decision**: no new module or component; one concept removed. The CLI already reaches Open WebUI through `webui.rs`, and the gateway already reads `users.toml`. What talks to what is unchanged. The diagram's two Household labels change (`diagram.jsx` and `architecture.svg` together), and the architecture text gains the owner check and loses the Household.

## Complexity Tracking

None.
