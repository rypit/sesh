# Spec: VulnHunter scans sesh weekly, and its fixes merge on approval

- **Feature**: 077-vulnhunter
- **Date**: 2026-12-14
- **Decision**: ADR 0075; the owner asked for VulnHunter's skills to be
  available to Claude in sesh (copied, or fetched from a pinned version),
  a weekly GitHub workflow that files findings as issues labelled
  `security` and `vulnhunter` and opens small fix pull requests, those
  merging once he approves, and VulnHunter named in the README with a
  badge. He then chose that it file and fix by itself, with a switch for
  dry runs that keep findings private (user story 7).

## Why

The threat model (#162) and a hand-run VulnHunter baseline found real
defects, but a scan run by hand happens when someone remembers, and
scheduled runs outside GitHub can't file issues by themselves.

## User stories

1. **A weekly scan.** Every Monday, VulnHunter scans main with Claude and
   each new finding becomes an issue labelled `security` and
   `vulnhunter`, saying where, how it is reached and the proposed fix. A
   finding already open, or closed as not planned, isn't filed again; one
   that comes back after its issue was fixed is, and says so.
2. **Every finding gets a fix tried.** For each finding a run files,
   and each it finds again whose issue is open with no fix yet (ten a
   run at most), Claude writes the fix and a test. A fix that is small
   and inside sesh's code opens a pull request labelled `security`,
   `vulnhunter` and `security-autofix`, with `ci` running on it. Where
   none opens, a comment on the issue says why, and an issue whose fix
   is left for a person is labelled `autofix-declined` and not tried
   again until the owner takes the label off.
3. **Approve to merge.** When the owner approves such a pull request, it
   merges by itself once every check has passed on the commit he
   approved. Without his approval, nothing merges.
4. **The same scan in Claude Code.** A session in this repository can
   install the pinned skills and run the same scan (`vulnhunter` skill).
5. **Said in the README.** The README names VulnHunter, links its
   findings, and shows the workflow's badge.
6. **A private way to report.** `SECURITY.md` says how to report a
   vulnerability privately (GitHub's private vulnerability reporting),
   what is in scope, and how the weekly scan fits in.
7. **A private run when needed.** When the owner switches publishing
   off (while a private report is open, say), every run is a dry run: it
   opens no issue and no pull request, the public log and summary say
   only how many findings there were, and the owner can download what
   was found, encrypted with a key only he holds, for 30 days.

## Requirements

1. VulnHunter is reached only at the commit `.github/vulnhunter/pin`
   names, and that commit is checked.
2. Claude runs only in jobs whose token can only read, with no git
   credential and no shell; jobs that write run no model.
3. Model output is validated before it is shown, and can't forge the
   workflow's marker, mention anyone or link another repository's issue.
4. A fix is pushed only when it is small and inside sesh's code (ADR 0075
   d5), checked twice, the second time from a fresh checkout.
5. The merge runs no code from a pull request, merges only the commit
   `ci` passed in full and the owner approved, and starts main's `ci`.
6. Every Action is pinned by commit (specs/073), and the workflow token's
   default is nothing.
7. A job that can open an issue or a pull request, or push, doesn't run
   when the repository variable `VULNHUNTER_PUBLISH` is `false`. Then
   nothing that says what was found is written to a log, step summary
   or artifact in the clear: Claude's output stays out of both, the scan
   won't run under debug logging, and the results are sealed with the
   secret `VULNHUNTER_RESULTS_KEY` or not kept.
8. A fix pull request can pass main's required `ci-ok`: the run its
   workflow starts on the fix branch names its gate `ci-ok`, and no other
   manual run does.
9. A run tries a fix for every finding it files, up to the most it
   files, and for a finding found again only on this workflow's own
   open issue, matched by its marker, with no fix branch and no
   `autofix-declined` label. No issue says a fix is coming that the run
   won't try. The job that tells an issue why no pull request opened
   runs no model, shows model-written text only cut and made safe, and
   its token writes issues and nothing else (ADR 0075 d14).

## Left out

- Draft security advisories for findings: the owner may open one by hand
  for a finding he wants to fix in a private fork; the workflow doesn't.

- Running exploit tests: the scan has no shell, so it stays read-only.
- `/vulnhunter-fix` and `/vulnhunt-fix-verify` in the workflow: the fix
  job follows the scan's proposed fix under sesh's own limits; verifying a
  fix independently is a later step.
- Bumping the pin automatically: Dependabot can't, and a new VulnHunter
  is reviewed before it runs. The run's summary says when the pin is
  behind upstream.
