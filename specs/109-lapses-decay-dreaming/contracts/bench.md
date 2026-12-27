# Contract: the bench, extended

Main's `sesh eval --only bench` and `compare` (specs/108 on main), plus:

| Case | What happens | What it shows |
| --- | --- | --- |
| `bench-until` | "Mom is staying until Sunday"; asked Saturday, then Monday, then a week later "when did Mom last stay?" | Saturday's reply has it; Monday's doesn't present it as current; a week later it is answered as past |
| `bench-newer` | "my dad drives a blue Corolla"; clock +120 days; "dad bought a red truck"; asked what dad drives | the truck, not the Corolla, as current |
| `bench-old-alone` | a fact; clock +300 days; asked | it is answered |
| `bench-dream` | a seeded week (notes with a repeated request, a page with a date ahead); one dream | its page entries written, stamped `a dream` and listed in the dream file; a card within the caps for the rest (long-term file, jobs, schedules), every row unticked; nothing else changed in the folder or the record |

Chat messages and the clock only, but for `bench-dream`'s seeding (the
build's own save action).

Measures added to `run.json`: `search_ms` (p50, p95) per run; `dream`:
`seconds`, `prompt_tokens`, `calls`, `rows`, `resources[]` (RAM peak and
median, CPU seconds per container). `compare` prints each for both runs
with the difference; no bars.
