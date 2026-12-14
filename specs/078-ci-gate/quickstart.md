# Quickstart: require `ci-ok` on main

Once this is merged and `ci-ok` has reported on a pull request (GitHub
offers only names it has seen), in the repository's Settings, Rules,
Rulesets, the ruleset `main`:

1. Enforcement status: **Active**.
2. Target: the default branch (already set).
3. **Require status checks to pass**: add `ci-ok`, source **GitHub
   Actions**. Leave "Require branches to be up to date before merging"
   off: Dependabot's merge workflow can't update a branch, and `ci`
   already tests the merge with main on a pull request.
4. Keep "Require a pull request before merging" with 0 approvals, or
   set the approvals you want; the Dependabot merge workflow merges
   through the API, which the rule allows.
5. Bypass list: empty, so the rule holds for everyone.
