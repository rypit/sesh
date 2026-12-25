# Contract: decay in search

## Declaring

`Kind { half_life: Option<u32>, .. }` (days). Defaults by kind id:

| Kind (label) | Half-life |
| --- | --- |
| `memory` (memory) | 180 |
| `memory-other` (other file) | 180 |
| `run` (run) | 60 |
| `schedule-log` (schedule log) | 30 |
| `schedule-other` (other file) | 180 |
| `file` (file) | 365 |
| `schedule-brief`, `schedule-state`, `skill`, `skill-other`, `library-check` | none |

The operator may set each within 1 to 3,650, or `none`:

```toml
[gateway.search]
decay_floor = 0.3

[gateway.search.half_life]
memory = 180
run = 60
```

## Dating

`Put { dated_at: Option<i64>, .. }`; without it the put's time.

## Ranking

After fusion (or reranking): `score × max(decay_floor, 0.5 ^ (age_days /
half_life))`, `age_days ≥ 0`; then sort, then cut to the limit. Same
candidates as today (`[gateway.search] candidates`).

## Results

Each result carries its date (the day, and the time where the label has
one); the result says `decayed: true` when any weight was below 1.
