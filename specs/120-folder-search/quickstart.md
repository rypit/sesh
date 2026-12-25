# Quickstart: search across each person's folder

## Unit and feature tests (the proof)

```sh
make test-db
cargo test -p sesh-gateway-core index::     # groups, about, unknown names
cargo test -p sesh-feature-memory           # run sections, other files, rebuild
cargo test -p sesh-feature-schedule         # brief, state, log, ended, hand edit
cargo test -p sesh-feature-job              # skills, other files
cargo test -p sesh-feature-library          # reply, groups, every label in one folder
cargo test -p sesh-features                 # conformance: kinds and groups named once
make check
```

## By hand, on a stub stack

1. `sesh up --stub`, a person `ana` with an agent granted memory,
   schedule, job and library.
2. In chat, save a line to a person's page; approve a schedule; let it
   run once against a page; save a skill.
3. In chat, ask about a word of the run's summary: the agent's
   `library_search` call returns a `schedule-log` and a `run` result,
   each with its `about` (the stub plays the call; the relay's log of
   the turn shows the tool result).
4. `sesh library status ana` counts items for each kind;
   `sesh folder reindex ana`, then the status again: the same counts.
5. Edit `schedules/<name>/schedule.md` on the volume; `sesh folder
   check ana`; search for the new words: found.
