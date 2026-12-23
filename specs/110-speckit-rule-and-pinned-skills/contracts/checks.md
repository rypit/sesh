# Contract: the checks in `crates/sesh-cli/tests/specs.rs`

Each check is a function over names and file contents, shown failing on
planted cases, then run over the repository. A failure is one line a
break, saying what and where.

| Test | Passes when | Planted cases that must fail |
|---|---|---|
| `every_spec_from_103_has_speckits_shape` | every `specs/NNN-*` folder with NNN ≥ 103 has the four files and their headings | (the repository itself) |
| `a_spec_made_another_way_fails` | n/a | each file missing in turn; `# Spec:` as the title; a mandatory section missing; a plan without `## Constitution Check`; tasks without a numbered task; a checklist with another title; and a folder below 103 is left alone |
| `the_shape_comes_from_speckits_own_files` | every title and heading the check looks for is a line of its template or of the specify skill | a template without its title; a spec template with no mandatory section; a plan template without the Constitution Check |
| `every_adr_from_0100_belongs_to_a_spec` | every `docs/decisions/NNNN-*.md` with NNNN ≥ 0100 names a spec's folder that exists, whose `plan.md` and `tasks.md` hold `NNNN` | (the repository itself) |
| `an_adr_outside_a_spec_fails` | n/a | no Feature line; a folder that is not there; a plan that doesn't name it; tasks that don't; and an ADR below 0100 is left alone |
| `every_pin_is_a_whole_commit_and_takes_only_its_paths` | each `.claude/skills/*/pin` has a row in the map and equals it in repository and paths, with a 40-hex commit; each row has its pin | a branch as the commit; a path the map lacks; another repository; a pin with no row |
| `no_upstream_skill_is_in_the_repository` | no folder under `.claude/skills/` has an upstream's name, and `target/` is ignored | (the repository itself) |
| `the_readme_credits_every_upstream` | the README holds each row's repository and licence | a README without one |
| `agents_md_names_the_speckit_flow_in_order` | step 2 of `AGENTS.md` names `/speckit-specify`, `-clarify`, `-plan`, `-tasks`, `-analyze`, `-checklist`, `-implement` in that order, each a folder under `.claude/skills/`, and says `SPECIFY_FEATURE_DIRECTORY` | a step without one of them; two in the wrong order |

`python3 -I scripts/pinned-skills.py selftest` (make's
`pinned-skills-check`) covers every row of [pin.md](pin.md).
