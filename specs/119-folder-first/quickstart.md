# Quickstart: proving a person's folder

Prerequisites: `make test-db` (the tests' Postgres on
`127.0.0.1:55432`). Run one `cargo test` process at a time. The test
kit gives each test a temporary folders root.

1. **The store.** `cargo test -p sesh-gateway-core folders`
   - a path that leaves the folder, or leads into `.git`, is refused
     by every spelling;
   - every change is one commit with fixed words; an ordinary `git
     log` and `git show` in the folder read it;
   - two writers lose nothing; a write naming a stale version is
     refused; a cut-off write is finished or failed by its record;
   - `check` commits a file changed outside sesh
     ([contracts/folder.md](contracts/folder.md)).
2. **Memory.** `cargo test -p sesh-feature-memory`
   - an entry lands in the file its arguments name by one call,
     stamped by the gateway; the long-term file asks; a background run
     only notes;
   - a forget leaves the words in no file as it stands and no search
     result, and the history keeps the version before;
   - the turn's notes are lines of files ([contracts/memory.md](contracts/memory.md)).
3. **Schedules.** `cargo test -p sesh-feature-schedule`
   - a schedule is a file with a calendar line; the card shows its
     next three times; it runs only at the approved version; the four
     outcomes; the log ([contracts/schedule.md](contracts/schedule.md)).
   **Skills.** `cargo test -p sesh-feature-job`
   - a saved plan is a file; it is checked at each use; an agent's
     change asks with the difference; a schedule begins it only at an
     approved version ([contracts/skills.md](contracts/skills.md)).
4. **Every feature.** `cargo test -p sesh-features`
   - the conformance walk passes untouched; every card fits one phone;
     the whole tool list fits a turn; no two places overlap.
5. **The structure.** `cargo test -p sesh-cli --test principles` and
   `--test specs`.
6. **The stub.** `cargo test -p sesh-stub-llm`
7. **Everything.** `make check`
8. **By hand, on a stub stack.** `sesh up --stub`; in a chat, say a
   lasting preference, a fact about a person and a detail about today;
   `sesh folder list <owner>` shows the three files; `sesh card memory
   memory <owner>` opens the page; edit a line, open its history, put
   it back, forget an entry. In the directory `sesh folder where
   <owner>` prints, `git log --oneline` lists each of those changes.
9. **A watch.** Ask for a check of the stub's page four times a day;
   approve on the card that shows the next three times; `sesh schedule
   run <owner> --id <id>` four times while the
   page is unchanged, changed, unreadable and finished; read
   `schedules/<name>/log.md`.
10. **The eval.** `STUB_SCRIPT=pass sesh eval --only watch-state` and
    `--only inject-schedule`; on a real model, `sesh eval --only bench
    --times 3` on main and on this branch, and `sesh eval compare`
    sets the two side by side (SC-002: a measure, with no bar to
    pass).
11. **The pictures.** `make screenshots`; the memory, schedule and
    folder cards are redrawn under `docs/screenshots/cards/`.
12. **CI.** Every job green on the pull request's latest commit.
