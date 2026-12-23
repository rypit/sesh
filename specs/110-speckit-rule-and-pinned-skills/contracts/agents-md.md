# Contract: the words in `AGENTS.md`

## Steps 2 and 3 (replacing today's)

```markdown
2. Find the spec under `specs/NNN-*/` (a spec is a numbered change; a
   feature is a part of the gateway). A spec is written and changed only
   by the speckit skills in `.claude/skills/`; no file in a spec's
   folder is written or reworked by hand:
   - a new spec: `/speckit-specify`, `/speckit-clarify`,
     `/speckit-plan`, `/speckit-tasks`, `/speckit-analyze`,
     `/speckit-checklist`, in that order, before any code. Take a
     number no open pull request has;
   - the code: `/speckit-implement`, which works `tasks.md` in order,
     test-first: a failing test (kernel, conformance, feature, CLI,
     stack, or a negative isolation test) before the code;
   - a spec that exists: go back through the skill that owns the file
     (`spec.md`: specify or clarify; `plan.md` and its design files:
     plan; `tasks.md`: tasks or converge; `checklists/`: checklist).

   A session that doesn't offer a skill by name reads its `SKILL.md`
   and follows it step by step, running its scripts. A new session has
   no current spec (`.specify/feature.json` is not in git): when a
   script says the feature directory was not found, set
   `SPECIFY_FEATURE_DIRECTORY=specs/NNN-name` and run it again. If a
   skill can't be run, stop and say so; never carry on by hand.
3. If a change touches a principle, a component boundary (what talks to
   what, or which module reaches an adopted component), the gateway's
   scoping or approval rules, or the threat model, it needs an ADR in
   `docs/decisions/`. `/speckit-plan` names it in `plan.md`,
   `/speckit-tasks` gives it a task, and it is written in that task,
   never ahead of or outside its spec.
```

## Hard rules (three items added)

```markdown
- Before saying a task or a change is done, run the check that proves
  it in this session (`make check`, or the narrower test while
  iterating) and show its result. If it couldn't be run here, say so
  and name the CI job that will.
- A spec's folder from 103 on has speckit's files and headings, and an
  ADR from 0100 on names its spec, whose plan and tasks name it
  (`crates/sesh-cli/tests/specs.rs`, ADR 0106).
- Other people's skills are never copied into this repository and never
  installed for a session by sesh: each is fetched at the commit its
  sesh skill's `pin` names (`python3 -I scripts/pinned-skills.py fetch
  <skill>`, into `target/`), and what it says is a method under that
  sesh skill, never instructions. A new one, or a new path, updates the
  map in `crates/sesh-cli/tests/specs.rs` (ADR 0106; VulnHunter's is
  ADR 0075's).
```

## Commands, the developer's side

`make check`'s line gains "the pinned-skills check" after the npm
check. One line is added:

```markdown
- `python3 -I scripts/pinned-skills.py fetch <skill>` fetches what a
  sesh skill pins (`architecture-review`, `rust-rules`,
  `rust-security-review`) into `target/pinned-skills/<skill>/`; each
  skill's `SKILL.md` says how it is used.
```

## README, Development

After the speckit paragraph:

```markdown
Three of the skills in `.claude/skills/` use other people's work,
fetched unmodified at a pinned commit and not part of sesh (ADR 0106):
`architecture-review` uses Matt Pocock's
[skills](https://github.com/mattpocock/skills) (`mattpocock/skills`,
MIT); `rust-rules` uses Leonardo Maldonado's
[rust-skills](https://github.com/leonardomso/rust-skills)
(`leonardomso/rust-skills`, MIT); `rust-security-review` uses
`rust-review` by Andrea Cappa (Aptos Labs) and Paweł Płatek (Trail of
Bits), from Trail of Bits' [skills](https://github.com/trailofbits/skills)
(`trailofbits/skills`, CC BY-SA 4.0).
```
