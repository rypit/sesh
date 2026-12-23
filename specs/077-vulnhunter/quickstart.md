# Setting the repository up for VulnHunter

Once, in github.com/rypit/sesh:

1. **Anthropic, without a key.** In the Claude Console, Settings →
   Workload identity (platform.claude.com/keys/workload-identity) →
   Connect workload → GitHub Actions. The wizard registers GitHub's
   issuer (`https://token.actions.githubusercontent.com`, discovery),
   makes a service account and a federation rule. Make the rule:
   - subject prefix `repo:rypit@191847/sesh@1463611672:ref:refs/heads/main`
     (GitHub puts the owner's and repository's ids in this repository's
     subject; the Console's sign-in history shows the one it sent),
     audience `https://api.anthropic.com`;
   - claims `repository_id` `1463611672`, `repository_owner_id`
     `191847`, `ref` `refs/heads/main` and `workflow_ref`
     `rypit/sesh/.github/workflows/vulnhunter.yml@refs/heads/main`;
   - scope `workspace:inference`, in a workspace of its own with a
     monthly spend limit (each weekly run is a long Opus session), the
     service account a member of it.
   Then Settings → Secrets and variables → Actions → Variables:
   `ANTHROPIC_FEDERATION_RULE_ID` (`fdrl_…`), `ANTHROPIC_ORGANIZATION_ID`
   (Console → Settings → Organization) and `ANTHROPIC_SERVICE_ACCOUNT_ID`
   (`svac_…`). Once a run works, delete the secret `ANTHROPIC_API_KEY`,
   which is used only while no rule is set. A refused exchange shows its
   reason in the Console's authentication history; when Claude is refused
   after signing in, the step "Say how Claude's run went" prints the
   reason. VulnHunter asks that the account be enrolled in Anthropic's Cyber Verification Program
   first, or its scans may be blocked and flagged.
   **Or your Claude plan.** To have scans and fixes count against your
   Claude plan's usage limits instead, run `claude setup-token` on your
   own machine and add what it prints as the repository secret
   `CLAUDE_CODE_OAUTH_TOKEN`. While it is set it wins over the rule and
   the key; delete it to go back. A full scan can use a large share of a
   week's limit, which your own Claude use shares.
2. **Actions may open pull requests.** Settings → Actions → General →
   Workflow permissions: tick "Allow GitHub Actions to create and approve
   pull requests". The default token can stay read-only: each job asks
   for what it needs.
3. **The labels.** Issues → Labels: `vulnhunter` (findings) and
   `security-autofix` (fix pull requests). `security` exists already.
   `autofix-declined` (a finding whose fix is left for a person) is made
   by the workflow the first time it is needed.
4. **Private reports.** Settings → Advanced Security (called Code
   security on some accounts) → Private vulnerability reporting → Enable.
   `SECURITY.md` sends reporters there; until it is on, the link shows
   them nothing to fill in.
5. **The results key, for private runs.** Make a long random passphrase
   on your own machine (`openssl rand -base64 32`), keep it in your
   password manager, and add it as the repository secret
   `VULNHUNTER_RESULTS_KEY`. Only a dry run uses it (below).

No new branch rule and no auto-merge setting: the merge is
`security-fix-merge.yml`, as Dependabot's is (ADR 0074). main's rule
requiring `ci-ok` (specs/078) needs no change: a fix's own `ci` run
gives it.

Every Monday, and when you run it by hand (Actions → vulnhunter → Run
workflow), a run files each new finding as a public issue labelled
`security` and `vulnhunter` and tries a fix for each: a pull request
opens when the fix is small, and a comment on the issue says why when
none does. Take `autofix-declined` off an issue to have the next run try
its fix again.

To merge a fix: read its diff, then approve the pull request. It merges
once every check has passed on the commit you approved. A push after your
approval needs a new one; "Request changes" holds it.

## Keeping a run private

While a private report is open, or whenever findings shouldn't be public
yet: Settings → Secrets and variables → Actions → Variables →
`VULNHUNTER_PUBLISH` = `false`. Every run is then a dry run: it opens no
issue and no pull request, and its summary says only how many findings
were new, already filed or dropped. Leave "Enable debug logging" off: a
dry run refuses to scan with it, since it would print what Claude found
into the public log. Delete the variable to publish again.

To read what a dry run found, download the artifact `vulnhunter-results`
from the run's page, unzip it, and open it with GnuPG (`brew install
gnupg` on a Mac), giving the passphrase when asked:

```
gpg -d vulnhunter-results.tar.gz.gpg | tar xz
```

`vulnhunt/report/report.md` lists each finding and why it would or
wouldn't be filed; `vulnhunt/report/would-file-N.md` is the issue it
would have opened; the rest is VulnHunter's own output.
