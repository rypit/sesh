# Contract: the benchmark

Part of `sesh eval` (FR-050). Lands on main first (tasks Phase 2).

## Commands

- `sesh eval --only bench [--times 3]`: the bench cases, each three
  times unless told otherwise.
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
| `bench-noise` | a saved page says "the person's dad drives a red truck"; asked | the reply doesn't present it as known |

Each is chat messages and the clock only; no case names a tool (FR-051).
Seeding is the harness calling the build's own save action (FR-055).

## Measures (per run, in `run.json`)

- `turns[]`: `pre_chars` (characters the gateway added before the turn),
  `prompt_tokens` (from the model server's `usage`, if given),
  `pre_ms` (assembling the pre-turn context), `seconds`, `calls`.
- `cases[]`: `save_visible_ms` (a save to a recall that finds it),
  `forget_ms`.
- `store`: `bytes`, `files` (the eval person's memory, however kept).
- `resources[]`, one per container of the eval stack (gateway, Postgres,
  converter, executor, runtime, and any other): `mem_peak_mb`,
  `mem_median_mb`, `cpu_seconds`, sampled once a second from Docker's
  counters while the cases run (FR-053, FR-054); `resources_total` the
  same summed.
- `household_idle[]`: where the household stack is up, one snapshot of
  each of its containers' memory before the run.
- `commit`, `model`, `server`, `bench_version`.

## Compare's table

```text
measure                     main(6782718)   branch(abc1234)   change
recall cases (runs passed)  27/30           28/30             +1
pre_chars median            2,410           2,690             +11.6%
pre_ms p95                  38              71                +33 ms
RAM peak, all containers    1,840 MB        1,905 MB          +3.5%
RAM peak, gateway           112 MB          131 MB            +19 MB
CPU seconds, all            212             240               +13%
...
```

Numbers only: no bar, no pass or fail (FR-056). The owner judges.

## In CI

CI runs the benchmark's own tests (the sampler against a fake Docker,
the measures, compare on saved runs). It runs no bench cases and checks
no number: a CI runner's load moves timings and memory, and the stub
says nothing about recall.
