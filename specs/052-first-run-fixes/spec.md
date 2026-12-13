# Feature Specification: First-run fixes in the chat

**Feature Branch**: `claude/project-thread-rfdyfp`
**Created**: 2026-12-13
**Status**: Draft
**Input**: The person ran sesh for the first time and noticed things in Open WebUI they want fixed. More may be added to this spec before it merges, one user story each.

## Why

### US1: a model with no tools is offered, and is the default

Open WebUI lists the models of its connections. One of them is the
alias router (`OPENAI_API_BASE_URLS: http://litellm:4000/v1`), which
lists the chat alias `agent-main`, and `sesh up` (`webui::sync`) writes
an entry for it that everyone may read (specs/001, specs/016), because
`TASK_MODEL_EXTERNAL=agent-main` makes Open WebUI use it for its own
background tasks (a chat's title, its tags). So everyone's model picker
offers `agent-main`: the bare model, with no tools and no gateway, no
one's agent. And when a person has picked nothing, Open WebUI makes the
first model it lists the default (`resolveDefaultModelIds`, v0.13.5),
which is `agent-main`, sorted before every agent. A person who opens a
chat talks to a model that can do nothing for them.

### US2: the chat's first account is called "Admin"

`sesh init` passes Open WebUI the admin account's email and password
and no name, so Open WebUI makes the account with its own default name,
"Admin" (`WEBUI_ADMIN_NAME`). On a household set up with `sesh setup`
that account is the first person's own, and the chat greets them as
Admin.

## Clarifications

### Session 2026-12-13

- Q: Remove `agent-main` from Open WebUI, or hide it? → A: Hide it.
  Open WebUI's task model must be one of its models, and is used for
  everyone's chats, so its entry stays readable by everyone; Open
  WebUI's own `hidden` mark takes it out of every model list and out of
  the choice of a default, the admin's included. Removing the router
  from Open WebUI's connections would leave the task model unset, and
  Open WebUI would then make titles with the person's agent: a run
  through the gateway for a title.
- Q: Is the name asked or derived? → A: `sesh setup` asks it, for a new
  install only (where the first person's account is the admin's,
  specs/048 plan D5), offering `$USER` as it is, else their short name.
  `sesh init --admin-name` sets it. With neither, the email's local
  part, kept to the characters a name may have, else `sesh`: never
  Open WebUI's "Admin".
- Q: Does `sesh up` rename an account that exists? → A: No. Open WebUI
  reads the name only when it makes the account, and a person may have
  renamed themselves since; sesh is built as if fresh (ADR 0043 d30).
  An existing install renames the account in Open WebUI (Settings,
  Account).

## Requirements

- **FR-001**: `sesh up` writes `agent-main`'s Open WebUI entry with
  built-in tools off, as every entry, and marked hidden; an agent's
  entry is not hidden.
- **FR-002**: `agent-main`'s entry stays readable by everyone, so Open
  WebUI's task model works in every person's chat.
- **FR-003**: `sesh doctor`'s `webui-features` fails when `agent-main`'s
  entry is not hidden, and says `sesh up` hides it.
- **FR-004**: `sesh setup`, on a new install, asks the first person's
  name as the chat shows it and passes it to `sesh init`; its plan says
  the admin account is shown by that name. *Withdrawn by ADR 0067: the
  admin account is no one's, so setup no longer asks.*
- **FR-005**: `sesh init --admin-name NAME` writes `WEBUI_ADMIN_NAME` in
  `secrets.env`; a name is 1 to 64 letters, digits, spaces and `.`,
  `-`, `_` or `'`, starting with a letter or digit and not ending with a
  space. Anything else is refused before anything is written.
- **FR-006**: With no name given and none in `secrets.env`, `sesh init`
  writes the email's local part, kept to those characters, else `sesh`.
- **FR-007**: Compose passes `WEBUI_ADMIN_NAME` to Open WebUI; it has a
  row in `SECRETS` (setup only, read by Open WebUI, changed in Open
  WebUI's settings).

## Success criteria

- **SC-001**: On the household stack, no person's picker (the model
  list less hidden entries) offers `agent-main`; each offers their own
  agent; `agent-main` still answers through Open WebUI.
- **SC-002**: On the household stack, the admin account's name is the
  one `sesh init` wrote.

## Assumptions

- An install made before this change has no `WEBUI_ADMIN_NAME`: `sesh
  up` stops with "run sesh init" until `sesh init` writes it. Its
  account keeps the name it has.
- A person who picked `agent-main` as their own default in Open WebUI
  gets their first agent instead: Open WebUI skips a hidden default.
