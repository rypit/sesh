# Tasks: VulnHunter scans sesh weekly, and its fixes merge on approval

- [x] T001 Test first: the weekly workflow runs Claude only without a write token, git credential or shell, fetches VulnHunter at the pinned commit, checks each fix twice and starts its `ci`; the merge checks nothing out, isn't started by a pull request, merges the owner-approved commit `ci` tested and starts main's `ci`; the review signal holds nothing (`principles.rs`)
- [x] T002 Test first: the script's self-tests: the pin, sanitising, validation, fingerprints, what is filed again, the fix limits
- [x] T003 `.github/vulnhunter/` (pin, prompts) and `scripts/vulnhunter.py`; `make vulnhunter-check`
- [x] T004 `vulnhunter.yml`, `security-fix-review.yml`, `security-fix-merge.yml`; actionlint
- [x] T005 `.claude/skills/vulnhunter/`, the README's section and badge
- [x] T006 ADR 0075 and its row; `quickstart.md` for the repository's setup
- [x] T006a Test first: `SECURITY.md` exists and sends a report to private advisories, not to a public issue (`principles.rs`); write it, link it from the README
- [x] T006b Test first: a job that writes doesn't run when `VULNHUNTER_PUBLISH` is `false`, nothing is uploaded in the clear, Claude's output and debug logging are kept out, the results are sealed (`principles.rs`); a dry run says only how many (`selftest`); then the workflow and the docs
- [x] T006c Test first: `ci-ok` names a pull request's gate and the VulnHunter bot's own run's on a `vulnhunter/` branch, no other (`principles.rs`); then `ci.yml` and ADR 0075 d9
- [x] T006d Test first: `scan` and `fix` reach Anthropic by workload identity federation, the key only while no rule is set, and no other job asks for an identity token (`principles.rs`); then the workflow, ADR 0075 d10 and the quickstart
- [x] T006e Test first: after a Claude step fails, the run says why only when Claude was refused before it began, and nothing else reads its output (`selftest`, `principles.rs`); then the workflow
- [x] T006f Test first: when a published scan writes no findings.json, filing names the files it left and their sizes, never their contents, and a dry run names none (`selftest`); then the scan prompt asks for findings.json before any stop
- [x] T006g Test first: after every Claude step the run says how it went (ending, turns, cost, tool calls, helpers started and in the background), and only while publishing each tool call's target and Claude's last words, with `::` and tokens taken out (`selftest`, `principles.rs`); then the workflow
- [x] T006h Test first: the scan job turns background work off, `scan` and `fix` take the owner's plan token, which wins over the rule and the key, and no job that doesn't run Claude names a Claude credential (`principles.rs`); then the workflow, the scan prompt (wait for every helper, skip tests and docs), ADR 0075 d10 and d11 and the quickstart
- [x] T006i Test first: the badge workflow runs when a `vulnhunter` run ends or by hand, runs no Action or code, names no secret, gets only `contents: write` and `actions: read`, reads the newest passing scan on main and pushes only to `badges` (`principles.rs`); then `vulnhunter-badge.yml`, the README's badges and ADR 0075 d12
- [x] T006j Test first: the job that pushes a fix formats it with rustfmt after the patch is checked and applied, and checks it again before the push, and no job that runs Claude formats anything (`principles.rs`); then the workflow and ADR 0075 d13
- [x] T006k Test first: the merge job's token may write issues, so that GitHub closes the issue a merged fix names, and gets nothing else past what the merge needs (`principles.rs`); then the workflow and ADR 0075 d6
- [ ] T007 After merge: the owner's setup (quickstart), then a run by hand
