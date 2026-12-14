# Spec: VulnHunter scans sesh weekly, and its fixes merge on approval

- **Feature**: 077-vulnhunter
- **Date**: 2026-12-14
- **Decision**: ADR 0075; the owner asked for VulnHunter's skills to be
  available to Claude in sesh (copied, or fetched from a pinned version),
  a weekly GitHub workflow that files findings as issues labelled
  `security` and `vulnhunter` and opens small fix pull requests, those
  merging once he approves, and VulnHunter named in the README with a
  badge.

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
2. **Small fixes come as pull requests.** For up to three new findings a
   week whose fix is small, Claude writes the fix and a test, and a pull
   request labelled `security`, `vulnhunter` and `security-autofix`
   opens, with `ci` running on it.
3. **Approve to merge.** When the owner approves such a pull request, it
   merges by itself once every check has passed on the commit he
   approved. Without his approval, nothing merges.
4. **The same scan in Claude Code.** A session in this repository can
   install the pinned skills and run the same scan (`vulnhunter` skill).
5. **Said in the README.** The README names VulnHunter, links its
   findings, and shows the workflow's badge.
6. **A private way to report.** `SECURITY.md` says how to report a
   vulnerability privately (GitHub's private vulnerability reporting),
   what is in scope, and how the weekly scan's public issues fit in.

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

## Left out

- Running exploit tests: the scan has no shell, so it stays read-only.
- `/vulnhunter-fix` and `/vulnhunt-fix-verify` in the workflow: the fix
  job follows the scan's proposed fix under sesh's own limits; verifying a
  fix independently is a later step.
- Bumping the pin automatically: Dependabot can't, and a new VulnHunter
  is reviewed before it runs. The run's summary says when the pin is
  behind upstream.
