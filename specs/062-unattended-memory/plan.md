# Plan: Unattended memory

- `features/memory/actions.rs`: `unattended(cx)` (an agent, in a run
  whose kind isn't a chat's); `remember` drops the asked-for mark and
  refuses restating a profile fact; `forget` refuses a profile fact.
- `features/memory/mod.rs`: the remember tool says so.
