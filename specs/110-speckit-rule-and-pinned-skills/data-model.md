# Data model: Specs and ADRs come only from speckit, and three review skills fetched at a pin

No table, no setting, nothing the gateway stores. Three shapes of file.

## Pin (`.claude/skills/<skill>/pin`)

| Field | Rule |
|---|---|
| `repository` | once; `owner/name` on GitHub, letters, digits, `.`, `_`, `-` |
| `commit` | once; 40 lowercase hex digits; never a branch or tag |
| `path` | one or more; a file or folder of the upstream tree, `/`-separated, no empty, `.` or `..` part, no leading `/`, no `\`, none twice, none inside another |

Lines are `key=value`; `#` starts a comment line; any other key is
refused. Format in [contracts/pin.md](contracts/pin.md).

## Fetched folder (`target/pinned-skills/<skill>/`)

Each pinned path at its upstream place under the folder, every file a
plain file (0644), plus `.pin` (the repository and commit it came
from). Replaced whole by a fetch that passed; removed by a fetch that
was refused. Never tracked by git.

## The pins' map (in `crates/sesh-cli/tests/specs.rs`)

One row a sesh skill: its upstream repository, the licence as the README
says it, the paths its pin may take, and the upstream skill names that
may not be folders under `.claude/skills/`.

| sesh skill | repository | licence | paths | upstream names |
|---|---|---|---|---|
| `architecture-review` | `mattpocock/skills` | MIT | `LICENSE`, `skills/engineering/improve-codebase-architecture`, `skills/engineering/codebase-design`, `skills/engineering/domain-modeling`, `skills/productivity/grilling` | `improve-codebase-architecture`, `codebase-design`, `domain-modeling`, `grilling` |
| `rust-rules` | `leonardomso/rust-skills` | MIT | `LICENSE`, `SKILL.md`, `rules`, `references` | `rust-skills` |
| `rust-security-review` | `trailofbits/skills` | CC BY-SA 4.0 | `LICENSE`, `plugins/rust-review` | `rust-review` |

## A spec's shape (read from speckit's files, not stored)

| File | Must hold | Read from |
|---|---|---|
| `spec.md` | a line starting with the template's title; each `## … *(mandatory)*` line | `.specify/templates/spec-template.md` |
| `plan.md` | a line starting with the template's title; the line `## Constitution Check` | `.specify/templates/plan-template.md` |
| `tasks.md` | a line starting with the template's title; a task line (`- [ ] T` or ticked, three digits) | `.specify/templates/tasks-template.md` |
| `checklists/requirements.md` | a line starting with the checklist's title | `.claude/skills/speckit-specify/SKILL.md` |

Starting numbers: spec 103, ADR 0100.
