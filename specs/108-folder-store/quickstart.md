# Quickstart: comparing the folder store with main

On the reference Mac, with the model `sesh.toml` names:

1. On main, after pull request 1 merges:
   `sesh up`, then `sesh eval --only bench --times 3`. Note the run id.
2. On the branch: `sesh up`, then `sesh eval --only bench --times 3`,
   then the whole suite `sesh eval`.
3. `sesh eval compare <main run> <branch run>`: the cases, the measures
   (speed, and RAM and CPU per container) with both values and the
   change. It passes or fails nothing. Run nothing else heavy on the Mac while
   it runs, so memory numbers are comparable.

CI runs only the benchmark's unit tests; it measures nothing.
