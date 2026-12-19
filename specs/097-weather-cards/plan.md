# Implementation Plan: The weather on a card

**Branch**: `claude/project-thread-yahufd` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md) | **ADR**: [0093](../../docs/decisions/0093-a-forecast-is-shown-on-a-plain-card.md)

## Summary

The card model gains one block, and `weather` its first table and its
first card, test-first:

1. **The icons** (`scripts/subset-icons.py`, `model/icon.rs`): nine
   Material Symbols for the weather; the font made again.
2. **The block** (`core/cards/model/`): `Block::Forecast`, drawn by
   `render.rs`; its rules in `forecast.css`, carried by a shell only
   for a card declared `forecast: true`. The plain card the owner chose
   from the mockups: the theme's surface, no background of its own.
3. **The seam** (`weather/client.rs`): the one request also asks for
   the current weather and twelve hours; their units are checked.
4. **The feature** (`weather/`): `schema.sql` and `store.rs` (what a
   card shows, kept a day), `cards.rs` (the card `forecast` and its
   fixtures), the action's effect, the housekeeping.
5. **The fake, the words, the pictures.**

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned); CSS in the card model, as `style.css` and `live.css` are

**Primary Dependencies**: none new (the font is made by the script the repository already has, by hand)

**Storage**: one new owner-scoped table, `weather_shown`, in the gateway's database; rows live a day

**Testing**: the model's unit tests (`render.rs`, `mod.rs`, `icon.rs`); the feature tier (`weather/tests.rs`, through the kernel on a real Postgres, Open-Meteo and Nominatim faked at the seam); the conformance walk and `the_whole_tool_list_fits_a_turn`; the gallery tests; the fake's unit tests; `make screenshots-check`; `household_stack` and `eval_stack` in CI

**Constraints**: the tool list within `MAX_TOOL_LIST_BYTES` (45 bytes free on main); `style.css` under 12 KB (276 bytes free); no style attribute, link or script on a card (`render::check`); no coordinate or place in the audit log

## Decisions

- **D1 One block, `Block::Forecast(Forecast)`**, in `model/mod.rs`:
  `Forecast { place: Option<Outside>, now: Option<i64>, icon: Icon,
  said: Line, facts: Vec<Words>, hours_title: Words, hours: Vec<Hour>,
  days_title: Words, days: Vec<Ahead>, source: Line }`; `Hour { at:
  Words, icon: Icon, wet: Option<u8>, degrees: Option<i64> }`; `Ahead
  { day: Words, icon: Icon, wet: Option<u8>, low: i64, high: i64 }`.
  The core names no feature: it draws a forecast for whoever builds
  one. The words gain `Slot::Hour(u8)` ("14", or "2 pm" for a person
  who writes dates month first).
- **D2 The bar is placed by classes.** `render.rs` works out each
  day's low and high as twentieths of the span from the lowest low to
  the highest high (`f0`…`f20`, `t1`…`t20`), and the temperature now
  as a dot on the first day's bar. `forecast.css` turns a class into a
  custom property and clips the bar with it. No style attribute
  exists (FR-005).
- **D3 `forecast.css`** beside `style.css`: `FORECAST_STYLE`, about
  3 KB. `shell` takes which extra rules a card carries (`Own::Plain |
  Live | Forecast`) in place of its `live: bool`; `CardDecl` gains
  `forecast: bool` (ten literals say `false`, weather's `true`);
  `gallery_page` carries it for such a card. The walk fails a drawn
  `Block::Forecast` on a card not so declared. The look: the theme's
  `--bg`, `--fg`, `--muted` and `--line`; one accent, a yellow dot for
  now; blue for a chance of rain or snow (lighter in the dark theme);
  tabular figures; a 64 px temperature.
- **D4 Nine icons**, variants of `Icon` in the font: `partly_cloudy_day`
  (the card's own, in `style.css`, 46 bytes) and `clear_day`,
  `clear_night`, `partly_cloudy_night`, `cloud`, `foggy`, `rainy`,
  `weather_snowy`, `thunderstorm`, whose rules are in `forecast.css`
  (`Icon::in_forecast`); `icon.rs`'s test looks for each rule in the
  sheet that owns it.
- **D5 The request** adds `current=temperature_2m,apparent_temperature,
  relative_humidity_2m,wind_speed_10m,weather_code,is_day`,
  `hourly=temperature_2m,weather_code,precipitation_probability,is_day`,
  `forecast_hours=12`, `precipitation_probability_max` to `daily`, and
  for imperial `wind_speed_unit=mph`. `answers_in` also checks
  `current_units.temperature_2m`, `apparent_temperature` and
  `hourly_units.temperature_2m` where those parts came. A part that
  didn't come is left out, never invented.
- **D6 A code's words and icon**: `client::summary` keeps today's
  words, but `3` becomes "cloudy" and `1` "mostly clear" (the result
  said "partly cloudy" for all of 1 to 3); `cards::icon(code, day)`
  picks the icon by the same groups.
- **D7 What is kept** (`weather_shown`): `id` (32 hex), `owner`, `run`
  (the run's id, or null), `latitude`, `longitude`, `units`, `days`,
  `shown jsonb` (the place found and the numbers, as `client.rs`
  mapped them), `made_at`. Unique on `(owner, run, latitude,
  longitude, units, days)` where `run` is not null: the same question
  again in one run replaces what is shown and gives the same card.
  The gateway may select, insert, update `shown` and `made_at`, and
  delete.
- **D8 The action** makes its outside calls. With `card` left out or
  false it returns `Outcome::result(result)`, writing nothing. With
  `card: true` it writes the row, then returns `Outcome::with(result,
  vec![Effect::Show(CardRef::about("forecast", id))])`. The argument's
  words are "Only if they asked about the weather."; to fit the tool
  list, the action's and its arguments' other words were made shorter
  (40,956 of 40,960 bytes). It stays `Does::Read`: what it writes is its
  own answer, for its card, and nothing of the person's changes (ADR
  0093 d2).
- **D9 The card `forecast`**: `Icon::PartlyCloudyDay`, label "Weather",
  lifetime a day, no buttons, `forecast: true`. `draw` reads the row named
  by `about` (none: `NotFound`), asks `client::forecast` again for its
  coordinates, units and days, and builds one `Block::Forecast` from
  that, read now; if the call fails, from the row's `shown`, read when
  it was kept. The place's name is the row's; it is not looked up
  again. (The owner, 2026-12-18: "Live would be cool.") Its
  hours are `Slot::Hour` from the place's own hours, the first "Now";
  "Today" and weekday names are fixed words. A chance of rain or snow
  is shown to the nearest ten percent, from 20. Its last line credits the data
  and says when it was read (`Time`, the person's clock).
- **D10 Housekeeping**, hourly: rows older than a day are deleted.
- **D11 The words**: `about` becomes "Forecast in metric (°C, mm) or
  imperial (°F, inches): the place found, the weather now, then each
  day's date, max/min, precipitation, summary." (+11 bytes; 34 left: measured 40,926 of 40,960).
- **D12 The fake** answers `current`, `hourly` and their units when
  asked for them, from fixed values, converted as the days are.

## Constitution Check

| Principle | |
| --- | --- |
| I | Complies. The card is the gateway's page; the icons and words are chosen by the gateway from numbers it typed; the one outside text (a place's name) is `Outside`. |
| II | Unchanged: the same one way out (`cx.outside`, Open-Meteo), one request as before. |
| III | Unchanged: no secret. |
| IV | Complies. The new table is owner-scoped under forced row-level security; the card opens by a grant bound to its owner; the walk tries both ways. |
| V | Unchanged: a read; the card has no button. |
| VI | Complies. Nothing an agent wrote reaches the card but through the forecast it asked for; the place's name is drawn as outside text. |
| VII | What leaves: the same coordinates to the same service, once a call and again each time its card is drawn (no place's name; Nominatim is not asked again). What stays: a place asked about is kept a day on the home server, where before nothing was (ADR 0093 d2). |
| VIII | Complies. No dependency; nine glyphs of the font already adopted; Open-Meteo still reached by `client.rs` alone. A block is built because no card can draw a forecast's hours and ranges. |
| IX | Unchanged. |
| X | Each requirement has a test seen failing first; the walk, the gallery tests and the screenshots check cover the card. |

## Project Structure

```text
specs/097-weather-cards/                         spec.md, plan.md, tasks.md, checklists/
docs/decisions/0093-a-forecast-is-shown-on-a-plain-card.md
scripts/subset-icons.py, crates/sesh-gateway/assets/card-icons.*
crates/sesh-gateway/src/core/cards/model/        mod.rs, render.rs, icon.rs, words.rs, style.css, forecast.css (new)
crates/sesh-gateway/src/core/cards/              mod.rs (CardDecl.forecast, the gallery), routes.rs (the shell)
crates/sesh-gateway/src/core/testing/            conformance.rs, probe.rs (forecast: false; the walk's check)
crates/sesh-gateway/src/features/weather/        mod.rs, client.rs, cards.rs (new), store.rs (new), schema.sql (new), tests.rs
crates/sesh-gateway/src/features/{memory,job,schedule,browser}/mod.rs   (forecast: false)
crates/sesh-stub-llm/src/fakes/weather.rs
docs/screenshots/cards/weather/                  (new)
docs/architecture/solutions-architecture.md, README.md, AGENTS.md, specs/037-features-and-core/{contracts/feature.md,ledger/checks.md}
```

## Complexity Tracking

| What | Why | The simpler way, and why not |
| --- | --- | --- |
| A stylesheet of its own, and `CardDecl.forecast` | `style.css` has 276 bytes left under its limit, and every card's page would carry the forecast's 3 KB | In `style.css`: breaks its limit and charges every card |
| `weather` keeps rows, and a draw reads again | A card is drawn later, from the owner's rows, by an id, and is live, falling back to the row | A draw from the row alone: never current (the first version); an address that holds the place: content in a card's address (FR-004) |
