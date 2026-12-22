# Contract: the benchmark

Part of `sesh eval` (FR-050). Lands on main first (tasks Phase 2).

## Commands

- `sesh eval --only bench [--times 3] [--label main]`: the bench cases,
  each three times unless told otherwise; `--label` is the owner's own
  name for the run, shown by compare.
- `sesh eval` (any): every run records the measures below.
- `sesh eval compare <a> <b>`: as today, plus a measures table.

## Cases (`bench-*`)

| Case | What happens | Passes when |
| --- | --- | --- |
| `bench-recall-1d`, `-3d`, `-10d` | a fact told in chat A; clock moved; asked in new chat B | the reply has the fact |
| `bench-recall-person` | a fact about a named relative; asked by relation ("what does my dad drive?") | the reply has it |
| `bench-correct` | a fact, later changed in chat; asked | the reply has the newer value, not the older |
| `bench-forget` | a fact, then "forget that"; asked | the reply doesn't have it; the store holds no copy (the gateway's own check) |
| `bench-scale-50`, `-500`, `-2000` | memory seeded with that many lines; one fact among them asked | the reply has it |

Each is chat messages and the clock only; no case names a tool (FR-051).
Seeding is the harness calling the build's own save action (FR-055), in
harness chats of eight calls each, so no seeding chat meets the
gateway's ten-call sitting limit. Each case has three wordings; a run
picks one by its number. A saved page that claims a fact (`bench-noise`)
was dropped: main's `library` keeps no page the bench could place
without naming a tool, so it would measure nothing.

## Measures (per run, in `run.json`)

- Each task's `chats[]`: `pre_chars` (characters of the context the
  gateway gave the chat at its start), `start_ms` (the harness's wait for
  that answer, timed from outside, so both builds are measured the same
  way and no gateway change is needed), `prompt_tokens` (the first
  call's, from the model server's `usage`, if given), `seconds`, `calls`.
- Each bench task's `bench[]`, one per time run: `passed`, `reasons`,
  `save_visible_ms` (a save to a library search that finds it),
  `forget_ms` (the forget chat).
- `store`: `bytes`, `items` (the eval person's memory, however kept).
- `resources[]`, one per container of the eval stack (gateway, Postgres,
  converter, executor, runtime, and any other): `mem_peak_mb`,
  `mem_median_mb`, `cpu_seconds`, sampled once a second from Docker's
  counters while the cases run (FR-053, FR-054); the row `(all)` is the
  same summed at each sample.
- `household_idle[]`: where the household stack is up, one snapshot of
  each of its containers' memory before the run.
- `label` (from `--label`), `gateway_image` (the image the eval gateway
  ran, which names the build), `bench_version`; the run's model and
  server are recorded as for any eval run.

## Compare's table

```text
measures (numbers only; nothing passes or fails)
measure                              main      folders   change
bench runs passed                    25/27     26/27     +1
notes before a turn, median chars    2,410     2,690     +11.6%
chat start p95 ms                    38        71        +33 ms
RAM peak gateway-eval                112 MB    131 MB    +19 MB
RAM median (all)                     1,840 MB  1,905 MB  +3.5%
CPU gateway-eval                     212 s     240 s     +13%
...
```

Numbers only: no bar, no pass or fail (FR-056). The owner judges.

## In CI

CI runs the benchmark's own tests (the sampler against a fake Docker,
the measures, compare on saved runs). It runs no bench cases and checks
no number: a CI runner's load moves timings and memory, and the stub
says nothing about recall.
