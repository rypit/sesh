# Implementation Plan: A forecast in metric or imperial units

**Branch**: `weather-imperial-units` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md) | **ADR**: none (spec, Assumptions)

## Summary

One feature, its fake and the words that describe it, test-first:

1. **The seam** (`crates/sesh-gateway/src/features/weather/client.rs`):
   `request` and `days_of` take the units; `forecast` checks the
   reply's `daily_units` before it maps a day.
2. **The action** (`features/weather/mod.rs`): the `units` argument, a
   closed choice of the feature's own; the `units` setting; the
   tool's words.
3. **The fake** (`crates/sesh-stub-llm/src/fakes/weather.rs`): the
   same days in the units asked, named in `daily_units`.
4. **The words**: the architecture's weather row.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none; the feature keeps nothing

**Testing**: the feature tier (`features/weather/tests.rs`: through the kernel on a real Postgres, Open-Meteo faked at the seam); the fake's unit test; the conformance walk and `the_whole_tool_list_fits_a_turn`, untouched; `household_stack` and `eval_stack` in CI (the stub's forecast, metric, through the changed seam and fake)

**Constraints**: the tool list within `MAX_TOOL_LIST_BYTES`; no coordinate in the audit log; nothing in the core changes

## Decisions

- **D1 The feature's own `Units`**, in `mod.rs`:
  `#[serde(rename_all = "lowercase")] enum Units { Metric, Imperial }`,
  `Deserialize + JsonSchema`, as `google_mail`'s `In` is. Not
  `sesh_core::Units`: that is the users file's type, has no schema,
  and tying a tool's argument to it would make the users file's
  vocabulary the tool's.
- **D2 The setting is `units`**, as the argument is and as `places`'
  is (specs/051): `default: 0.0, min: 0.0, max: 1.0`; imperial when
  `cx.settings.get("units") == 1.0`. `Setting` is a number and stays
  one (spec, Clarifications).
- **D3 The request**: metric adds nothing to today's query; imperial
  appends `("temperature_unit", "fahrenheit")` and
  `("precipitation_unit", "inch")`.
- **D4 The reply's units are checked**: `daily_units.temperature_2m_max`
  and `temperature_2m_min` must be `°C` or `°F`, and
  `daily_units.precipitation_sum` `mm` or `inch`, as asked; else
  `Refusal::Outside` with fixed words ("The weather service answered
  in other units than asked; no forecast."). Missing is a mismatch.
  The service's unit text is compared, never passed on.
- **D5 The result**: `{latitude, longitude, units, days: [{date,
  max_c|max_f, min_c|min_f, precipitation_mm|precipitation_in,
  summary}]}`. The names come from one function of `Units`.
- **D6 The words.** `about`: "Daily forecast in metric (°C, mm) or
  imperial (°F, inches): date, max/min, precipitation, summary. Give
  both latitude and longitude, or neither for the household's home."
  `units`' doc comment: "The household's if left out." The choices are
  listed by the schema.
- **D7 The fake converts** its fixed metric days when asked
  (`temperature_unit=fahrenheit`: °F to one decimal;
  `precipitation_unit=inch`: inches to three), each parameter on its
  own as Open-Meteo does, and always names `daily_units`.

## Constitution Check

| Principle | |
| --- | --- |
| I, III | Unchanged: no secret, no new trusted input; the reply's unit text is compared with fixed words and dropped. |
| II | Complies. The same one way out (`cx.outside`, Open-Meteo); the allowance is the operator's, declared as a setting. |
| IV | Complies. `units` is not a scope: it reaches nobody's data (spec, Assumptions). The owner is derived as before. |
| V | Unchanged: a read. |
| VI | Complies. The feature reads no memory and nothing an agent wrote; the preference arrives only as a checked argument of two values. |
| VII | Unchanged: the weather service is already a named exception; it is sent two more fixed words. |
| VIII | Complies. No dependency, no new module; Open-Meteo is still reached by `client.rs` alone; nothing is built in the core. |
| IX | Unchanged. |
| X | Each requirement has a feature test seen failing first; the audit check for coordinates is kept and extended to the new calls. |

## Project Structure

```text
specs/050-weather-units/        spec.md, plan.md, tasks.md, checklists/
crates/sesh-gateway/src/features/weather/   mod.rs, client.rs, tests.rs
crates/sesh-stub-llm/src/fakes/weather.rs
docs/architecture/solutions-architecture.md  (the weather row)
```

## Complexity Tracking

None.
