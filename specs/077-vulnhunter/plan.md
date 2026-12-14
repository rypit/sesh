# Plan: VulnHunter scans sesh weekly, and its fixes merge on approval

- `.github/vulnhunter/pin`: repository, commit, the threat model's issue.
  `scan.md` and `fix.md`: the prompts, rendered by the script.
- `scripts/vulnhunter.py` (Python, like `scripts/npm-check.py`; CI
  tooling, not the trusted plane): `pin`, `install`, `prompt`, `known`,
  `file`, `check-patch`, `pr`, `selftest`. `make vulnhunter-check` runs
  `selftest` in `make check`.
- `.github/workflows/vulnhunter.yml`: jobs `known` (issues: read),
  `scan` (contents: read; Claude Code Action, `--tools
  Read,Write,Edit,Grep,Glob,Agent`), `file` (issues: write; script only),
  `fix` (matrix; contents: read; Claude without Agent), `pr` (matrix;
  contents, pull-requests and actions write; script and git only).
  `file`, `fix` and `pr` run only when `vars.VULNHUNTER_PUBLISH` is
  `true`; then artifacts carry the known issues, the scan's results, the
  filed findings and each fix, for a week. Otherwise `scan` runs `file
  --dry-run` itself (counts to the summary, details to a report), seals
  its results with GnuPG and `secrets.VULNHUNTER_RESULTS_KEY`, and uploads
  only that, as `vulnhunter-results`, for 30 days.
- `.github/workflows/security-fix-review.yml`: the review signal, nothing
  else. `.github/workflows/security-fix-merge.yml`: the merge, modelled
  on `dependabot-merge.yml`.
- `.claude/skills/vulnhunter/SKILL.md`; the README's section and badge.
- `crates/sesh-cli/tests/principles.rs`: both workflows' rules and the
  dry run's secrecy, each shown failing on a planted break.

## Constitution Check

- I–V, VII, IX: untouched; this is CI, not the running stack.
- VI (agent-written content is never trusted): the scan's and the fix's
  output are model output; they are validated, sanitised and size- and
  place-checked by code, and nothing merges without a person.
- VIII (adopt before build): VulnHunter and the Claude Code Action are
  adopted as they are; sesh writes only the glue.
- X (every guarantee is executable): the principles tests and the
  script's self-tests.
- Languages: the script is CI tooling, like `npm-check.py`; nothing in
  the trusted plane changes.
