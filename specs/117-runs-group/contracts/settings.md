# Contract: the limit (`sesh.toml`)

```toml
[gateway.schedules]
# How many background runs (schedules, jobs' sittings, answers'
# follow-ups) one agent may have in progress at once. A chat with the
# agent stops them all. 1 to 8.
runs_at_once = 3
```

- Unset: 3.
- 0, or 9 and above: refused by `GatewaySettings::validate` with
  "gateway.schedules.runs_at_once must be 1-8", wherever the section's
  other bounds are refused (`sesh up`, `sesh doctor`, the gateway's
  start).
- 1: one background run an agent at a time, as before this feature.
- Changed while runs are in progress: no run is stopped; the next claim
  reads the new value (the gateway reads its settings at start).
- The eval's own gateway file (`sesh eval`) sets 1.
