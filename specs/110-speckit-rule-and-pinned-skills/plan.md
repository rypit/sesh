# Implementation Plan: Specs and ADRs come only from speckit, and three review skills fetched at a pin

**Branch**: `claude/architecture-skill-speckit-rule-j5ji4g` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/110-speckit-rule-and-pinned-skills/spec.md`

## Summary

Three changes to how sesh is developed, none to what sesh runs.
`AGENTS.md` says, in its first steps, that a spec and an ADR come only
from the speckit skills, and gains two hard rules (show the check's
result before "done"; other people's skills come only from a pin). A
new test file, `crates/sesh-cli/tests/specs.rs`, holds the checks: a
spec's folder from 103 on has speckit's four files and the headings its
templates give them, an ADR from 0100 on names a spec whose plan and
tasks name it, every pin is a whole commit taking only the paths the
test's map lists, and the README credits each. One script,
`scripts/pinned-skills.py`, fetches a pin's paths from the pinned
commit's objects into `target/pinned-skills/<skill>/`, where git ignores
them and no session loads skills from. Three sesh skills use it:
`architecture-review` (Matt Pocock's method), `rust-rules`
(`leonardomso/rust-skills`) and `rust-security-review` (Trail of Bits'
`rust-review`, loaded as a plugin for one session on the person's
machine). ADR 0106 records the decisions.

## Technical Context

**Language/Version**: Rust (stable) for the checks, as an integration test of `sesh-cli` beside `principles.rs`; Python 3 (standard library only, run with `-I`) for the fetch, as `scripts/vulnhunter.py` and `scripts/npm-check.py` are; Markdown for the skills.

**Primary Dependencies**: none new. The fetch shells out to `git`. No crate, no Python package.

**Storage**: files only. What is fetched lands under `target/pinned-skills/`, which `.gitignore` already covers (`/target/`).

**Testing**: `cargo test -p sesh-cli --test specs` (each check is a function over file contents, shown failing on planted cases, then run over the repository); `python3 -I scripts/pinned-skills.py selftest` (fixture repositories made with git in a temp folder; no network). Both run in `make check`, so in CI's existing job.

**Target Platform**: a developer's machine or a coding session's container, with git. Not the stack.

**Project Type**: repository tooling and agent skills.

**Performance Goals**: the checks add well under a second to `cargo test`; a fetch is one shallow fetch of one commit.

**Constraints**: the fetch runs nothing it fetched, writes no link, no nested repository and no executable file, and replaces a skill's fetched folder only when the whole fetch passed. Nothing of an upstream's is tracked by git.

**Scale/Scope**: three pins, ten pinned paths; some 100 spec folders and ADRs read by the checks.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: no change to the gateway, the CLI's commands or any runtime. PASS.
- **II. One way out**: sesh's agents gain no tool and no route. The fetch is a developer's command, not something an agent of sesh's can call. PASS.
- **III. Agents never see secrets**: the fetch reads public repositories with no credential and names none. PASS.
- **IV. Per-user isolation**: untouched. PASS.
- **V. Side effects need approval**: untouched. A review with these skills changes nothing unless the owner asks, and files nothing in public unless he asks. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: the principle is about what sesh's agents read; `AGENTS.md` applies it to coding sessions too ("anything read from outside"). An upstream skill is outside text. It is made a fixed, reviewed input the way a dependency is: one whole commit, moved only by a reviewed change, and it is used only under a sesh skill that says the text is a method, that sesh's rules win, and that nothing but the pin is fetched. This is ADR 0075's answer for VulnHunter, made stricter (nothing is installed where it could run outside its sesh skill). PASS, recorded in ADR 0106.
- **VII. Local-first**: nothing at run time. A fetch needs the network once, on a developer's machine. PASS.
- **VIII. Adopt before build**: three adopted skill sets instead of sesh writing its own review methods. They are not components of the stack, so the component map in `principles.rs` is untouched; their own map is in `specs.rs`. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: the rule's two checkable parts (a spec's shape, an ADR's spec) and the pins' rules are tests in `make check`, each shown failing on planted cases. What cannot be checked (who typed a file) is said to be a rule only. PASS.
- **XI. sesh knows what it did**: untouched. PASS.
- **Development Workflow**: "every feature goes through specify → clarify → plan → tasks → implement" and "every plan includes a Constitution Check" become checked for new specs. The constitution's text is not amended.

ADR 0106 is needed (AGENTS.md step 3: the development rules and what outside text a session may follow touch principle VI and the workflow). It is written in task T002.

## Decisions

### D1. The words in `AGENTS.md` (FR-001 to FR-008, FR-018)

The text is in [contracts/agents-md.md](contracts/agents-md.md). Step 2
keeps "Find the spec" and today's test-first line, and adds who writes
a spec's files, the order, which skill owns which file, what a session
does when it has no current spec or no skill by name, and "stop, never
by hand". Step 3 keeps its list and adds where an ADR is named and
written. Three hard rules are added, each one item: the check's result
before "done"; other people's skills only from a pin; and the pointer to
the test file that holds the shape checks. The commands list gains the
fetch, and `make check`'s line gains the fetch's self-test.

### D2. The shape check reads speckit's own files (FR-009 to FR-014)

`crates/sesh-cli/tests/specs.rs`. `Shape::read()` takes, from
`.specify/templates/`: the spec template's title up to its placeholder
(`# Feature Specification: `) and every `## ` line it marks
`*(mandatory)*`; the plan template's title (`# Implementation Plan: `)
and `## Constitution Check`, which must still be a line of the template;
the tasks template's title (`# Tasks: `) and its task form (`- [ ] T`
and three digits, also ticked); and from
`.claude/skills/speckit-specify/SKILL.md` the requirements checklist's
title (`# Specification Quality Checklist: `). A missing source line
panics with the name of the template, so a renamed heading fails the
test instead of passing it (FR-011).

`spec_breaks(folder, files, shape)` is a function over a folder's name
and its files' contents, so planted cases need no disk. The test over
the repository walks `specs/` for folders whose number is 103 or more.
`adr_breaks(name, text, lookup)` does the same for
`docs/decisions/NNNN-*.md` from 0100: the `- **Feature**: specs/…` line,
the folder, and the ADR's four digits in that spec's `plan.md` and
`tasks.md`. See [contracts/checks.md](contracts/checks.md) and
[research.md](research.md) R1, R2.

### D3. One fetch for every pin, from the commit's objects (FR-015, FR-016)

`scripts/pinned-skills.py fetch <skill>` reads
`.claude/skills/<skill>/pin` ([contracts/pin.md](contracts/pin.md)),
fetches the one commit into an empty temporary repository
(`git fetch --depth 1 <url> <commit>`, hooks and fsmonitor off), checks
`FETCH_HEAD` is the pinned commit, lists each pinned path with
`git ls-tree -r`, and writes each blob with `git cat-file` into a
staging folder as a plain file (mode 0644). Nothing is checked out, so
no filter, hook or link of the upstream's is ever acted on. A link
(mode 120000), a nested repository (160000), a path that is not there,
or any other mode refuses the whole fetch. Only when every path is
written does the staging folder replace
`target/pinned-skills/<skill>/`; a `.pin` file there says the
repository and commit. On any refusal the staging folder is removed and
a folder from an earlier fetch is removed too, so a stale copy is never
read as the pin's. `--from <dir>` fetches from a local clone instead of
GitHub (the self-test's way in; the commit check is the same).
`selftest` builds fixture repositories and runs every refusal.
See research R3, R4.

### D4. Fetched to `target/`, never installed (FR-016, FR-017, SC-007)

ADR 0075 copies VulnHunter's skills into `~/.claude/skills/`, because
its workflow runs them as skills. These three are different: installed
there, `domain-modeling`, `grilling`, `rust-skills` and `rust-review`
could be loaded by a model in any project, outside their sesh skill.
`target/pinned-skills/` is inside the repository's ignored build folder
and is not a place Claude Code looks for skills. The sesh skill reads
the files (or, for the plugin, has the person load the folder for one
session). Research R5.

### D5. The three sesh skills (FR-021 to FR-032)

Each is one `SKILL.md` with the repository's front matter
(`user-invocable: true`, `disable-model-invocation: false`), a `pin`
beside it, and the same first section: fetch, stop if it fails, what
outranks what. Outlines in [contracts/skills.md](contracts/skills.md).

- `architecture-review`: the main channel's draft, with the fetch step,
  "read the fetched file where the method says to call a skill", and
  the report rule.
- `rust-rules`: read the fetched index, open the rules that bear,
  report by rule id; the list of sesh's rules that win; never fetch a
  rule from the upstream's branch.
- `rust-security-review`: fetch; say what it needs (`uv`, a shell,
  many helper agents); start `claude --plugin-dir
  target/pinned-skills/rust-security-review/plugins/rust-review` on the
  person's machine and run `/rust-review:rust-review` with an output
  folder outside the repository; treat findings as the `vulnhunter`
  skill does. `.gitignore` gains `/.rust-review-results/`, the plugin's
  default output folder, so a run with defaults can't be committed.

### D6. The pins' map and the credits (FR-019, FR-020)

`specs.rs` holds one table: sesh skill, upstream repository, licence as
the README says it, the paths its pin may take, and the upstream skill
names that must not be folders in `.claude/skills/`. The test fails on
a `pin` file the table doesn't list, a pin that differs from its row, a
README without the repository and its licence, and an upstream's name
under `.claude/skills/`. A new pin, or a new path, updates the table,
as a new component updates the component map. The README's Development
section gains the credits paragraph.

### D7. ADR 0106 (FR-033)

`docs/decisions/0106-specs-and-adrs-come-from-speckit-and-other-peoples-skills-from-a-pin.md`,
with its row in `docs/decisions/README.md`. Builds on ADR 0075
(decision 1), which stands for VulnHunter. Numbers 0103 to 0105 are
taken by work not yet merged.

## Project Structure

### Documentation (this feature)

```text
specs/110-speckit-rule-and-pinned-skills/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── agents-md.md
│   ├── checks.md
│   ├── pin.md
│   └── skills.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
AGENTS.md                                   # steps 2 and 3, three hard rules, the commands
README.md                                   # the credits, in Development
Makefile                                    # pinned-skills-check, in check
.gitignore                                  # /.rust-review-results/
scripts/pinned-skills.py                    # fetch, selftest
crates/sesh-cli/tests/specs.rs              # the shape checks, the pins' map
.claude/skills/architecture-review/{SKILL.md,pin}
.claude/skills/rust-rules/{SKILL.md,pin}
.claude/skills/rust-security-review/{SKILL.md,pin}
docs/decisions/0106-….md, docs/decisions/README.md
```

**Structure Decision**: repository tooling only. No crate's `src/`
changes; the checks are a new integration test of `sesh-cli` because
that is where the repository's other executable rules live
(`principles.rs`), and a file of their own because `principles.rs` is
about the constitution's principles in the code and is already long.

## Complexity Tracking

No violation to justify.
