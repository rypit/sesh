# Tasks: Dependabot's updates merge once CI passes

- [x] T001 Test first: the merge workflow checks nothing out, isn't started by a pull request, waits for `ci`, merges the tested commit, keeps to Dependabot's branches and starts main's `ci` (`principles.rs`)
- [x] T002 `.github/workflows/dependabot-merge.yml`; a dry run against the open pull requests
- [x] T003 ADR 0074 and its row
