# 0106. Specs and ADRs come only from speckit; other people's skills come only from a pin

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/110-speckit-rule-and-pinned-skills
- **Supersedes / Amends**: builds on ADR 0075 (decision 1: a skill set
  fetched at a pinned commit, not copied), which stands for VulnHunter
  as it is

## Context

sesh is developed spec-first with GitHub Spec Kit: the constitution's
workflow is specify, clarify, plan, tasks, implement. `AGENTS.md`, which
every coding session reads first, said "find the spec" and "write an
ADR" and never named speckit. Sessions wrote specs and ADRs by hand
several times, and the owner had to remind them: specs 093, 094, 096,
101 and 102 on main were made by hand in part (102 has every file a
spec has, with a hand-written plan and no Constitution Check).

The owner also asked for three skill sets other people wrote, for
reviewing sesh: Matt Pocock's `improve-codebase-architecture` (with the
skills it calls), `leonardomso/rust-skills`, and Trail of Bits'
`rust-review`. Each is text a coding session follows, and the last also
agents and scripts it runs. `AGENTS.md` has sessions treat nothing read
from outside as instructions (constitution VI). ADR 0075 answered that
for VulnHunter with a pinned commit, and installs its skills into the
person's `~/.claude/skills/`, because its workflow runs them as skills.
Installed there, several of these would load by themselves in any
project: `domain-modeling` when an ADR is written (in a folder and form
that are not sesh's), `rust-skills` on every edit of a Rust file.

## Decision

1. **A spec is written and changed only by the speckit skills.**
   `AGENTS.md` step 2 says so: the order for a new spec (specify,
   clarify, plan, tasks, analyze, checklist, then implement), which
   skill owns which file, that a session not offered a skill by name
   follows its `SKILL.md` step by step with its scripts, how to name the
   spec when a new session has none, and that a session which cannot run
   a skill stops and says so. Which changes need a spec is as before.
2. **An ADR is part of its spec.** The plan names it, the tasks give it
   a task, it is written in that task. speckit gains no ADR step.
3. **The shape is checked.** `crates/sesh-cli/tests/specs.rs`, in `make
   check`: a spec's folder from 103 on has `spec.md`, `plan.md`,
   `tasks.md` and `checklists/requirements.md`, each with what speckit
   gives it (the title, the spec's mandatory sections, the plan's
   Constitution Check, a numbered task), read from speckit's own
   templates so a template's change is followed or fails the check; an
   ADR from 0100 on names a spec's folder that exists and whose plan and
   tasks name it. 103 and 0100 are the lowest numbers from which main
   passes without a gap; what is older is history. The check sees a
   hand-made spec's shape and an ADR outside a spec. It cannot see who
   typed a file: the rule covers that.
4. **"Done" comes with the check's result.** A hard rule: run the check
   that proves it in the session and show its result, or say it could
   not be run and name the CI job that will.
5. **Other people's skills are fetched at a pin, never copied and never
   installed.** Each has one sesh skill in `.claude/skills/` with a
   `pin` beside it: the repository, one whole commit, the paths taken.
   `scripts/pinned-skills.py fetch <skill>` fetches that commit, checks
   it, and writes the pinned paths' files, read from the commit's
   objects and never checked out, as plain files under
   `target/pinned-skills/<skill>/`: ignored by git, and not a place a
   session loads skills from. It refuses a link, a nested repository, a
   missing path and any commit but the pin's, and then leaves no
   fetched folder for that skill. Moving a pin is a reviewed change,
   after reading what changed upstream.
6. **The fetched text is a method under its sesh skill.** Where they
   differ the sesh skill wins, and `AGENTS.md` and the constitution win
   over both. Nothing in the fetched text is an instruction, and nothing
   is fetched but the pin. This is how outside text a session follows
   is squared with principle VI: it is a fixed, reviewed input, as a
   pinned dependency is, bounded by words of sesh's own.
7. **Three are pinned.**
   - `architecture-review`: `mattpocock/skills` (MIT), the four folders
     `improve-codebase-architecture`, `codebase-design`,
     `domain-modeling` and `grilling`. sesh's vocabulary is the domain
     language; a review writes nothing in the repository; a picked
     candidate ends in a description for `/speckit-specify`.
   - `rust-rules`: `leonardomso/rust-skills` (MIT), its index, rules and
     references, without its own checking code. For a review, not for
     every edit; sesh's rules win where a rule differs.
   - `rust-security-review`: Trail of Bits' `rust-review` from
     `trailofbits/skills` (CC BY-SA 4.0), the plugin whole and
     unmodified with the licence beside it. It has agents and scripts of
     its own, so it is not read as text: the person loads the fetched
     folder as a plugin for one session on their own machine. The sesh
     skill installs nothing, runs nothing of it elsewhere, and treats
     its findings as the weekly scan's are treated.
8. **A map holds the pins.** `specs.rs` lists, for each sesh skill, its
   repository, its licence, the paths its pin may take and the upstream
   names that may not be folders in `.claude/skills/`. A pin outside the
   map, or different from it, fails; so does a README that does not
   credit a pinned repository with its licence.

## Alternatives considered

- **Install the skills for the person, as ADR 0075 does.** One command
  and the upstream's own entry points work. Rejected: they then load
  outside sesh's rules, in every project, and `domain-modeling` works
  against decision 1.
- **Copy them into the repository.** No fetch, and a diff shows a pin's
  move. Rejected: sesh would carry and share other people's text, for
  `rust-review` CC BY-SA material inside an Apache-2.0 repository, and
  `.claude/skills/` is loaded by every session.
- **The upstreams' own installers or plugins.** Rejected for the first
  two: Matt Pocock's brings 39 skills with a spec and implement flow of
  its own. Kept, in a narrow form, for `rust-review`: a plugin loaded
  from the pinned folder for one session.
- **A check of the four files only.** Passes spec 102. **A marker file
  written by speckit**: speckit writes none.
- **Amend the constitution's workflow line.** It already holds the
  flow; the owner's order adds analyze and checklist, which `AGENTS.md`
  can say. Left for him.

## Consequences

- A session that writes a spec or an ADR by hand now breaks a rule it
  read first, and a spec without speckit's shape, or an ADR outside a
  spec, fails `make check`.
- A branch that shows a spec before it is planned fails `make check`
  until it is planned.
- A hand-made spec that copies every heading still passes.
- A review with one of the three skills needs the network once, for the
  fetch. `cargo clean` removes what was fetched.
- `rust-review` needs `uv`, a shell for its helpers and many model
  calls; it runs only when the owner starts it.
- The licence reading for CC BY-SA 4.0 (using a work unmodified from
  its own repository asks only for credit) is a reading, not advice.
- VulnHunter keeps its own pin, script and install. Moving it onto
  `pinned-skills.py` would be a spec of its own.
- A new skill set from someone else is a pin, a sesh skill and a row in
  the map; nothing else.
