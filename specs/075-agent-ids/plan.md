# Plan: Agent ids are UUIDs

- `sesh-core/src/lib.rs`: `Agent { id, name, .. }`; `valid_agent_id`,
  `new_agent_id` (16 random bytes, version 4); `valid_agent_name`'s old
  slug check becomes `valid_slug`, still used for a component's name;
  `AgentsFile::find` (the resolver) and `get` by id; `validate` checks
  names per owner; an old file's error. `IdentitySettings::
  name_max_chars`.
- `sesh-cli/src/agent.rs`: `add` makes the id; `set` and `remove`
  resolve; `list` shows name, owner, id. `main.rs`: the options.
  `setup.rs`: asks for a name. `audit.rs`: `--agent` resolves to an id.
  `eval`: a fixed UUID for the eval's agent.
- Everything that used `a.name` as the id uses `a.id`; everything that
  showed `shown()` shows `a.name` (the gateway's cards, notifications,
  status, identity block; Open WebUI's model name).
- `layout.rs` test: every name built from a UUID fits a DNS label.
- Tests: fixtures move to UUIDs; the gateway's world keeps its short
  labels (`a1`) and maps each to a UUID. Stack tests add agents by
  owner and name and read each id back from `sesh agent list`.
- Docs: README, the architecture's agent section, specs/024's CLI
  contract stays as history.
