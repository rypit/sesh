# Tasks: Agent ids are UUIDs

- [x] T001 Test first: an id must be a UUID; a name repeats across owners but not for one owner; an old file is refused with the fix (sesh-core tests)
- [x] T002 `Agent.id`, `Agent.name`, `valid_agent_id`, `new_agent_id`, `validate`
- [x] T003 Test first: the resolver finds owner/name, an id and a long enough prefix; refuses what fits two or none (sesh-core tests)
- [x] T004 `AgentsFile::find`
- [x] T005 Test first: add makes a UUID and names it sesh; a second sesh for one owner is refused; set renames by owner/name; remove by prefix (CLI tests)
- [x] T006 The CLI's add, set, remove, list, setup and audit
- [x] T007 Test first: every name built from an id fits a DNS label, with Compose's prefix and suffix (`up` tests)
- [x] T008 Every use of the id and the name across the CLI, the gateway, the stub and the eval
- [x] T009 Stack tests read ids back from `sesh agent list`
- [x] T010 ADR 0073 and its row; README and the architecture
- [x] T011 Test first: an agent id binds and reads back as a uuid and nothing else binds; every agent column of the core and the features is a uuid (`core/data.rs` tests)
- [x] T012 `AgentRef`, `AgentId`'s ToSql and FromSql, every agent column `uuid`, every query that binds or reads one
- [x] T013 The kernel test world's agents have UUIDs (`world::A1`, `A2`, `B1`); tests still name them `a1`, `a2`, `b1`
