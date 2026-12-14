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
5. **Nothing else.** No branch rule and no auto-merge setting: the merge
   is `security-fix-merge.yml`, as Dependabot's is (ADR 0074).

Then Actions → vulnhunter → Run workflow with "dry run" ticked: it scans
and says what it would file, and opens nothing.

To merge a fix: read its diff, then approve the pull request. It merges
once every check has passed on the commit you approved. A push after your
approval needs a new one; "Request changes" holds it.
