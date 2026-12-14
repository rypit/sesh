# Setting the repository up for VulnHunter

Once, in github.com/rypit/sesh:

1. **The key.** Settings → Secrets and variables → Actions → New
   repository secret: `ANTHROPIC_API_KEY`, an Anthropic API key from
   console.anthropic.com. Give it its own workspace with a monthly spend
   limit: each weekly run is a long Opus session. VulnHunter asks that the
   account be enrolled in Anthropic's Cyber Verification Program first,
   or its scans may be blocked and flagged.
2. **Actions may open pull requests.** Settings → Actions → General →
   Workflow permissions: tick "Allow GitHub Actions to create and approve
   pull requests". The default token can stay read-only: each job asks
   for what it needs.
3. **The labels.** Issues → Labels: `vulnhunter` (findings) and
   `security-autofix` (fix pull requests). `security` exists already.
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
`security` and `vulnhunter` and opens a pull request for each small fix.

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
