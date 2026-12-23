# Research: Specs and ADRs come only from speckit, and three review skills fetched at a pin

Read on 2026-12-23: sesh main at d6ff956, the main channel's drafts
(`sesh-handoff/skills-and-speckit-rule.md`), and each upstream at the
commit named below.

## R1. What a speckit-made spec folder looks like on main

- **Decision**: four files (`spec.md`, `plan.md`, `tasks.md`,
  `checklists/requirements.md`) and the headings speckit gives them;
  from spec 103.
- **Rationale**: specs 103, 104, 105, 106 and 108 on main have all of
  them, and so do 108 on `feature/folder-store` and 109 on its unmerged
  branch. 101 has no requirements checklist and a hand-written plan
  title; 102 has all four files, but its plan opens `# Plan:` and has
  no Constitution Check, so the four files alone would pass a spec that
  was made by hand in part. 093, 094 and 096 open `# Spec:`.
- **Alternatives considered**: the four files and the spec's title only
  (the main channel's idea): passes 102. Every `## ` heading of every
  template: the plan template's Project Structure and Complexity
  Tracking are dropped by some real plans, and the tasks template's
  phase headings are examples. A marker file written by a speckit
  script: speckit writes none, and adding one would change speckit.

## R2. What ties an ADR to a spec

- **Decision**: from ADR 0100, the ADR's `- **Feature**: specs/NNN-…`
  line names a folder that exists, and that spec's `plan.md` and
  `tasks.md` hold the ADR's number.
- **Rationale**: ADRs 0095 to 0102 all have the line, and each one's
  spec names it in both files (0104 on its branch too). speckit has no
  ADR step, so "written in a task of its spec" is checkable only as
  "its spec's tasks name it". 0099 belongs to spec 102, which is below
  the specs' starting number, so the ADRs start at 0100.
- **Alternatives considered**: checking git history for which commit
  added the ADR: CI checks out one commit. Requiring a ticked task:
  an ADR is on a branch before its task is ticked.

## R3. Fetching without checking out

- **Decision**: fetch the one commit into an empty repository and read
  the pinned paths' blobs with `git ls-tree` and `git cat-file`.
- **Rationale**: nothing of the upstream's is ever checked out, so no
  smudge filter, hook, link or submodule is acted on; a link is seen as
  mode 120000 and refused. git names an object by its hash, so the
  commit check also covers every blob read from it. `leonardomso/
  rust-skills` has a link at its root (`CLAUDE.md`), outside the pinned
  paths; the pinned paths of all three hold none today.
- **Alternatives considered**: `git checkout` and `shutil.copytree`, as
  `scripts/vulnhunter.py` does: follows links unless told not to, and
  materialises the whole tree. GitHub's tarball API: a second protocol,
  and no object hashes to check. A submodule: copies nothing into the
  repository, but puts the whole upstream in every clone's tree and in
  places a session may load skills from.

## R4. One script or VulnHunter's

- **Decision**: a new `scripts/pinned-skills.py`, general over pins;
  `scripts/vulnhunter.py install` stays as it is.
- **Rationale**: VulnHunter's install is part of a security workflow
  with its own checks (`principles.rs`), installs into
  `~/.claude/skills/` on purpose, and its pin also carries the threat
  model's issue. The scripts run with `python3 -I`, which keeps one
  from importing the other.
- **Alternatives considered**: moving VulnHunter onto the new script:
  a change to the weekly scan's trusted path, for no gain the owner
  asked for; it can follow in a spec of its own.

## R5. Why not install the upstream skills

- **Decision**: fetched under `target/pinned-skills/`, read by their
  sesh skill; never copied to `~/.claude/skills/` or `.claude/skills/`.
- **Rationale**: upstream front matter, at the pinned commits:
  `improve-codebase-architecture` has `disable-model-invocation: true`;
  `codebase-design`, `domain-modeling` and `grilling` do not, and
  `domain-modeling` says "Use when … recording or editing an ADR", in
  `docs/adr/` and its own form; `rust-skills` says "Use when editing
  .rs files or Cargo.toml" and its index is 38,730 bytes; `rust-review`
  offers itself "when auditing Rust crates". Installed for the person,
  each would load in every project and outside sesh's rules, and
  `domain-modeling` would work against the speckit rule this spec adds.
- **Alternatives considered**: installing only the ones that can't
  self-load: one of seven. Matt Pocock's own installer: brings the
  whole plugin (39 skills, with its own spec and implement flow, and a
  setup skill that writes `docs/agents/`).

## R6. The upstreams, as read

| Upstream | Commit | Licence (file read) | Taken | Left |
|---|---|---|---|---|
| `mattpocock/skills` | `688f28b1fffc493a91d0d92f4a41ec1a8a853194` (2026-12-23, main's head) | MIT, `LICENSE` | `skills/engineering/improve-codebase-architecture`, `skills/engineering/codebase-design`, `skills/engineering/domain-modeling`, `skills/productivity/grilling`, `LICENSE` | the other skills, the installer |
| `leonardomso/rust-skills` | `0e94a9e517cb2539bfd30694f5d785f610c27374` (2026-11-26, the head) | MIT, `LICENSE` | `SKILL.md`, `rules` (268 files), `references`, `LICENSE` | `checks/` (a crate and scripts that compile the rules' examples; "not part of the published skill"), `CLAUDE.md` (a link) |
| `trailofbits/skills` | `c8b882174a4a67ef0ff56ea9eb1f02fd62e764e5` (2026-12-10, the head) | CC BY-SA 4.0, `LICENSE`; the README says the same | `plugins/rust-review` (86 files: the skill, three agents, prompts, scripts), `LICENSE` | every other plugin |

- `improve-codebase-architecture` calls `codebase-design`, and after a
  pick `grilling` and `domain-modeling`: four folders, as the draft
  said. It reads `GLOSSARY.md` and `docs/adr/`, and writes a glossary,
  offers ADRs and writes an HTML report to the temp folder that loads
  Tailwind and Mermaid from CDNs.
- `rust-skills`' index says to fetch a rule from the repository's
  `master` branch when `rules/` is missing: never needed here, and
  forbidden by the sesh skill. It has `err-thiserror-lib` and
  `err-anyhow-app`; sesh's workspace uses `anyhow` and no `thiserror`.
- `rust-review` runs in the main conversation as
  `/rust-review:rust-review`, spawns named plugin subagents (a worker
  with Read, Write, Edit and Bash; two judges), runs its scripts with
  `uv run --no-project` (its `pyproject.toml` has no dependencies), and
  writes by default to `.rust-review-results/` in the reviewed
  repository. It finds its own folder from `CLAUDE_PLUGIN_ROOT`, then by
  searching `~/.claude` before the current folder, so a copy installed
  for the person would win over the fetched one. Claude Code's
  `--plugin-dir <path>` loads a plugin "for this session only"
  (`claude --help`, read 2026-12-23).

## R7. The licence reading for CC BY-SA 4.0

- **Decision**: fetch unmodified with the licence file beside it, keep
  no copy in sesh's repository, credit Trail of Bits and the licence in
  the README and in the sesh skill.
- **Rationale**: the licence's conditions (attribution, share-alike)
  attach to sharing the material or an adaptation of it. sesh shares
  neither: its repository holds a pointer (repository, commit, path)
  and words of its own about how to run it. The owner's reading
  (2026-12-23, as passed on): "We aren't going to modify the
  rust-review skill so we just have to mention that we use it with cc
  by as right?" This is a reading, not legal advice.
- **Alternatives considered**: copying the plugin into the repository:
  sesh would then share CC BY-SA material inside an Apache-2.0
  repository. Rewriting its method in sesh's words: an adaptation.

## R8. A session that has no skill by name

- **Decision**: `AGENTS.md` says such a session reads the skill's
  `SKILL.md` and follows it step by step, running its scripts.
- **Rationale**: this spec was made in a session whose skill list did
  not hold the repository's skills ("Unknown skill: speckit-specify"):
  the skills' files were followed and their scripts run
  (`resolve-template.sh`, `check-prerequisites.sh`, `setup-plan.sh`).
  Without the line, "the skill can't run" would stop every such
  session, or be read as leave to write by hand.
