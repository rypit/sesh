# Security policy

sesh runs a person's agents next to their mail, calendar, documents and
browser, so a hole in it is a way into those. Reports are welcome.

## Supported versions

sesh has no releases yet. Only the `main` branch is supported, and a fix
lands there.

## Reporting a vulnerability

Report it privately, through GitHub:
[Report a vulnerability](https://github.com/rypit/sesh/security/advisories/new)
(the repository's Security tab → Advisories). Please don't open a public
issue, discussion or pull request for a problem that isn't public yet.

A useful report says:

- what an attacker can do, and from where (an agent, a web page or mail
  it reads, a card, another person's agent, the network);
- the commit you looked at, and the file and lines;
- how to reproduce it, ideally on the stub stack (`sesh setup --stub`);
- what you think the fix is, if you have one.

The fix is worked out in the advisory's private fork, and the advisory is
published once `main` has it, crediting you unless you'd rather it
didn't. There is no bug bounty.

## What counts

The guarantees sesh makes are in the [README](README.md#guarantees), the
[constitution](.specify/memory/constitution.md) and its threat model,
[#162](https://github.com/rypit/sesh/issues/162). Anything that breaks
one is in scope, for example:

- an agent reaching a resource other than through the gateway, or one
  person's agent reaching another person's data;
- a secret reaching an agent, a log, the audit log, a card or a file;
- a change made without the person's yes where sesh says it asks;
- words an agent wrote, or read from outside, acting as instructions,
  markup or a button on a card;
- the browser, a feed or a fetch reaching the home network or a site it
  shouldn't, or sending data out unasked;
- a container reaching a network or service its layout doesn't list;
- signing in to the chat app as someone else, or a request to its `/api`
  acting for a person without their sign-in.

Out of scope: a bug in an adopted component itself (LiteLLM, Postgres,
Infisical, Chromium, workerd and the rest), which goes to that project; the test-only stub and inference stacks; and an attacker who
already controls the host or the operator's account.

## Automated scanning

Every week the [`vulnhunter`](.github/workflows/vulnhunter.yml) workflow
scans sesh with [VulnHunter](https://github.com/capitalone/VulnHunter).
Its findings are filed as public issues labelled `security` and
`vulnhunter`, and a small fix opens a pull request that merges only on
the maintainer's approval ([ADR 0075](docs/decisions/0075-vulnhunter-scans-weekly-and-its-fixes-merge-on-approval.md)).
While a private report is open, the maintainer switches that filing off,
so the scan can't make public a problem reported here first; its runs
then keep what they find encrypted for the maintainer.
Dependabot keeps dependencies current
([ADR 0074](docs/decisions/0074-dependabot-merges-what-ci-passed.md)).
