# 0075. VulnHunter scans sesh weekly; its small fixes merge on the owner's approval

- **Status**: Proposed; amended by 0090
- **Date**: 2026-12-14
- **Feature**: specs/077-vulnhunter
- **Supersedes / Amends**: amends 0076 d2 (decision 9 here); builds on
  ADR 0074 (Dependabot's merge) and specs/073 US6 (Actions pinned by
  commit)

## Context

sesh's threat model (#162) was followed by a VulnHunter baseline run by
hand, and the owner asked that it run every week, that its findings be
filed as issues labelled `security` and `vulnhunter`, that small fixes
come as pull requests, and that a fix merge once he approves it. He then
weighed keeping findings hidden from the public until they are fixed
against a scan that files and fixes by itself, and chose the second, with
a switch to keep a run private.
VulnHunter (capitalone/VulnHunter, Apache 2.0) is a set of Claude Code
skills; `/vulnhunt` scans, built for Opus.

Three risks shape the design. A finding filed in public tells anyone how
to attack an install before it is fixed, and on a public repository a
workflow's log, step summary and artifacts are public too. A model that reads code and writes issues or
code can be steered by what it reads, so it must not hold a token that
writes. A fix written by a model can pass every test and still leave
the hole open, so a person decides each merge.

## Decision

1. **Fetched at a pinned commit, not copied.** `.github/vulnhunter/pin`
   names `capitalone/VulnHunter` and one whole commit SHA; the workflow
   checks it out at that SHA, checks `HEAD`, and copies the skills to
   `~/.claude/skills/` before removing the checkout, so the scan reads
   sesh alone. `scripts/vulnhunter.py install` does the same for a person's
   Claude Code, and `.claude/skills/vulnhunter/` says how to run it here.
   Nothing to keep in step, no licence text to carry, and a tag that
   moves can't change what runs; moving the pin is a reviewed change.
2. **A weekly workflow, `.github/workflows/vulnhunter.yml`**, on a
   schedule and by hand, never on a pull request. Its jobs: `known` lists the issues a finding may already be (the threat
   model's and every `security` issue the owner or this workflow opened;
   no one else's text is read, since anyone can open an issue); `scan`
   runs `/vulnhunt` read-only with Anthropic's Claude Code Action and
   writes `findings.json`; `file` opens an issue per new finding; `fix`
   tries a fix for each (decision 14); `pr` pushes each fix that
   passes and opens its pull request; `tell` says on an issue why its
   fix opened none. `file`, `fix`, `pr` and `tell` don't run
   when publishing is off (decision 8).
3. **Claude never runs beside a token that writes.** `scan` and `fix`
   have `contents: read` only, keep no git credential, and give Claude
   only Read, Write, Edit, Grep, Glob (and Agent to scan): no shell.
   `file` and `pr` write, and run no model: only `scripts/vulnhunter.py`
   from main.
4. **What the model wrote is checked, never followed.** A finding is
   validated field by field and dropped if any is wrong; its text can't
   forge the workflow's marker, mention anyone or link another
   repository's issue. A finding is the same as an earlier one when its
   fingerprint (weakness, file, function) matches an issue's marker, or
   the model matched it to a listed issue: open, or closed as not
   planned, it isn't filed again; closed as fixed, it is filed again and
   says so. Ten new issues a run at most.
5. **A fix is small and stays in sesh's code.** At most 4 files and 150
   lines, only under `crates/`, `runtime/src/`, `executor/src/` or
   `deploy/`; no dependency or toolchain file, no binary, mode change,
   link, deletion or rename, no test line removed. The patch is checked
   where it was made and again, from a fresh checkout, before it is
   pushed. A refused fix stays on its issue for a person.
6. **Approve to merge.** `.github/workflows/security-fix-merge.yml`, on
   main, merges a pull request from a `vulnhunter/` branch, labelled
   `security-autofix`, only when the repository owner's latest review
   approves its head commit, every commit is the bot's or the owner's,
   it merges cleanly, and `ci` ran in full on that commit and passed,
   with no check failing or running. It merges that commit by SHA, then
   starts main's `ci`. Like ADR 0074 it checks nothing out and no pull
   request starts it: a review starts `security-fix-review.yml`, which
   holds no token, secret or Action (a review runs the pull request's
   copy of it), and the merge runs when that ends, when `ci` ends on a
   `vulnhunter/` branch, and daily.
   Its token may also write issues, so that the merge closes the issue
   the fix names: GitHub closes a linked issue only when whoever merges
   may close one, and says nothing when it may not, which left #249 open
   after #258 merged. No step writes an issue itself, and the job still
   runs no model and no code from a pull request.
7. **The bot's pushes get CI.** A push by the workflow's token starts no
   workflow, so `pr` starts `ci` on the branch by hand
   (`workflow_dispatch`), which runs every job.
8. **Publishing is on, with a switch to keep a run private.** A run
   files and fixes unless the repository variable `VULNHUNTER_PUBLISH` is
   `false`. Then it is a dry run: it opens no issue and no pull request,
   and nothing that says what was found goes where the public can read
   it. Its step summary and log say only how many findings were new,
   already filed or dropped, and the scan refuses to run under debug
   logging, which would print Claude's output. What was found, with what
   would have been filed, is encrypted (GnuPG, AES-256, with the
   repository secret `VULNHUNTER_RESULTS_KEY`) and kept as the artifact
   `vulnhunter-results` for 30 days; without the secret nothing is kept.
   In every run Claude's output is kept out of the log and the summary
   (`show_full_output` and `display_report` off).
9. **A fix's own run is its `ci-ok`.** main's rule requires `ci-ok`, which
   ADR 0076 gives only a pull request's run. A VulnHunter fix gets no
   pull request run, since what the workflow's token pushes and opens
   starts none, so `pr` starts `ci` by hand (decision 7), and that run,
   which runs every job, names its gate `ci-ok` too: only when it was
   started by `github-actions[bot]` on a `vulnhunter/` branch. Anyone
   else's manual run keeps the suffixed name.
10. **Anthropic by federation, not a stored key.** `scan` and `fix` ask
   GitHub for an identity token (`id-token: write`, no other job does)
   and the Claude Code action trades it for a short-lived Anthropic
   token under a federation rule, named by the repository variables
   `ANTHROPIC_FEDERATION_RULE_ID`, `ANTHROPIC_ORGANIZATION_ID` and
   `ANTHROPIC_SERVICE_ACCOUNT_ID`. The rule matches only this
   repository's `vulnhunter.yml` on `main` (by repository and owner id,
   `ref` and `workflow_ref`) and grants `workspace:inference`. A stored
   key would win over the rule, so `ANTHROPIC_API_KEY` is passed only
   while no rule is set; once one is, the secret can be deleted. Claude
   has no shell, so it can't ask for an identity token of its own.
   The owner's Claude plan can pay instead: while the secret
   `CLAUDE_CODE_OAUTH_TOKEN` (made by `claude setup-token`) is set, the
   action uses it over the rule and the key, and a run counts against the
   plan's usage limits. Only `scan` and `fix` name it, or any Claude
   credential; the jobs that write name none.
11. **The scan waits for its helpers, which run on Sonnet.** A run ends
   with Claude's turn, so a helper left in the background is cut off with
   its results unwritten: the first runs stopped at VulnHunter's first
   wave of trace helpers. `scan` turns background work off
   (`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS`), and the prompt tells Claude
   never to end its turn to wait. The lead stays on Opus, as VulnHunter
   asks; its helpers run on Sonnet (`CLAUDE_CODE_SUBAGENT_MODEL`), which
   costs far less over a full scan's dozens of helpers and may miss more
   or flag more falsely. The scan leaves out tests, what only tests use,
   and docs, reading only the trust-model files for context.

12. **The README says how many findings are open and when a scan last
   passed.** One badge counts open issues labelled `vulnhunter`, leaving
   out the fix pull requests that carry the label too. The other gives
   the day the newest `vulnhunter` run on main passed: when a run ends,
   `.github/workflows/vulnhunter-badge.yml` reads that day through
   GitHub's API and writes it, in shields.io's endpoint format, as the
   only commit of the branch `badges`, which it replaces each time. It
   runs no model, no Action and no code of the repository's, names no
   secret, and its token can only write the repository's contents and
   read its runs; it pushes nowhere but `badges`, which main's rule
   doesn't cover. A run that fails leaves the old day, so a badge that
   doesn't move says the scan stopped passing.
13. **A fix is formatted before it is pushed.** Claude has no shell, so
   it can't run `cargo fmt`, and a fix with one long line opened with
   `ci` failing (#257). The `pr` job, which runs no model, runs rustfmt
   on the Rust files a checked patch changes, after applying it and with
   the toolchain main's `rust-toolchain.toml` names, which a fix may not
   touch; rustfmt runs none of their code. The formatted change is
   checked again before the push. `fix` formats nothing: its tree is
   what Claude wrote, beside an identity token, and a toolchain file
   there would be Claude's to name.

14. **Every finding gets a fix tried, and its issue says what came of
   it.** A run tried three small fixes at most and nothing after: the
   run of 2026-12-21 filed nine findings, each issue saying a fix was
   coming, and six never got one until the owner asked where they were
   (#251 to #256). `fix` now tries each finding the run files, whatever
   size the scan judged its fix, and each finding found again whose
   issue is open with no fix yet, those first: ten a run at most, the
   most it files, three at a time. A finding found again is tried only
   on this workflow's own issue and its own marker: never an issue the
   owner opened, which may wait on his decision, and never on the
   model's word that two are the same. What may be pushed is unchanged
   (decision 5), so a fix that can't be made small opens nothing. Then
   `tell`, a job that runs no model and whose token writes issues and
   nothing else, comments on the issue: Claude's reason for changing
   nothing, or why the patch was refused, shown cut and made safe as a
   finding's text is; and labels it `autofix-declined`, which keeps
   later runs from trying again until the owner takes the label off. A
   try that didn't finish is said too, with no label, and tried again by
   the next run. An issue past a run's most says the next run tries it;
   none says a fix is coming that isn't.

The principles tests
`vulnhunter_runs_claude_without_a_way_to_write_and_from_a_pinned_copy`
`a_security_fix_merges_only_on_the_owners_approval_of_what_ci_tested`,
`vulnhunter_keeps_its_findings_private_when_publishing_is_off`
and `the_vulnhunter_badge_runs_no_code_and_writes_only_its_branch`
fail, and `ci_ok_passes_only_when_every_job_did` fails if the gate's
name reaches any other manual run if any of this is undone; `make vulnhunter-check` tests the script.

## Consequences

- A finding is public as soon as it is filed, before its fix merges, and
  its proofs of concept are an artifact any signed-in GitHub user can
  download for a week. The owner chose this for a scan that runs by
  itself.
- In a dry run, anyone can see that a scan ran and how many findings it
  had, not what they are. Only someone with the results key can read
  them, so the key is kept outside GitHub too (a password manager).
- A run with many findings is as many Opus sessions more, one a fix,
  on the same plan or workspace; a finding whose fix needs a decision
  costs one session, once, before it is left for a person.
- Each run is a long Opus session, with Sonnet helpers, billed to the
  workspace of the federation rule's service account (or of
  `ANTHROPIC_API_KEY` until a rule is set), or counted against the
  owner's Claude plan while `CLAUDE_CODE_OAUTH_TOKEN` is set. That token
  is a long-lived credential in the repository's secrets; only `scan` and
  `fix`, which hold no write token and no shell, get it. No key sits in the repository to leak; a run that
  isn't this workflow on `main` gets no token. VulnHunter warns that an account outside
  Anthropic's Cyber Verification Program may have scans blocked by
  real-time safeguards and flagged.
- The scan can't run exploit tests (no shell), so a finding rests on a
  static trace; the fix's own test runs in CI.
- GitHub must allow Actions to open pull requests; until it does, `pr`
  fails and the fixes stay as artifacts.
- The Duet routine that scanned by hand and drafted issues does the same
  work; once this workflow has run, it can stop.
- Outside reporters use `SECURITY.md`, which sends them to GitHub's
  private vulnerability reporting. The scan can't read private
  advisories, so it may file publicly a problem someone reported
  privately. While a private report is open, the owner sets
  `VULNHUNTER_PUBLISH` to `false` until the fix is on `main`.
