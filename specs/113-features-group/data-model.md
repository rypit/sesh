# Data model: The features group

## Stored

### `runs` (the core's table; changed in place)

| Column | Before | After |
| --- | --- | --- |
| `started_by` | `chat`, `schedule`, `job`, `answer` | `chat`, `source`, `answer` |
| `source_kind` | `chat`, `schedule`, `job` | gone |
| `feature` | the feature whose source made it due; NULL for a chat's | the same, and now the run's kind |
| `source` | the chat's, the schedule's or the job's id | the chat's id, or the feature's own id for what the run is about |
| `taken_by` | the job that took the run's work over | the id, of the feature that takes work, of what took it over |

Checks: `started_by <> 'chat' OR feature IS NULL`;
`started_by <> 'source' OR feature IS NOT NULL`; the two on `ask`,
`follows` and `state` as today. Index `runs_source` on
`(feature, source, id)`.

An answer's run copies `feature`, `source` and `chat` from the run it
follows, as today.

No other table changes. `list_rows.job` keeps its name (the core's
lists are specs/100's and are not reshaped here); it holds the run's
`source`.

### Settings

- Gone: `gateway.job_deadline_secs`, `gateway.job_max_calls`.
- New, the job feature's own (`[gateway.features.job]`):
  `script_secs` (default 180, 1 to 240), `script_calls` (default 500,
  1 to 2000).

## Declared (static data, in code)

### `Feature`

| Field | Holds |
| --- | --- |
| `id`, `about` | its name; what agents are told its tools are for |
| `offers: Offers` | `actions`, `cards`, `settings`, `empties` |
| `reaches: Reaches` | `outside`, `credentials`, `purposes`, `session` |
| `keeps: Keeps` | `schema`, `searchable`, `searches`, `files`, `shelf`, `knows` |
| `background: Background` | `deferred`, `runs`, `takes` |
| `hooks: Hooks` | as today |
| `test_only`, `seed` (tests) | as today |

Rules: `id` is a valid feature id; `about` is not empty; every part
has `NONE`; a feature with a grant lists `grants::STATUS`.

### `Runs` (a feature that starts runs)

| Field | Holds |
| --- | --- |
| `source` | what is due, and what each end means |
| `called` | "Your job": an ask's card's label for one of its things |
| `turn` | the identity block's line for one of its runs |
| `sittings` | `None`: each run stands alone. `Some`: every run for one id is a sitting of the same work, with `script` (two setting keys, or none), `steps`, `lists` |
| `latest_only` | an answer's follow-up is dropped once a later run for the same id started |

Rules: a `Script`'s keys are settings the feature declares; `lists`
and `steps` exist only inside `sittings`.

The two that exist:

| | `schedule` | `job` |
| --- | --- | --- |
| `called` | Your schedule | Your job |
| `turn` | This is a scheduled run. Nobody is in the chat. | This is a run of a job your owner started. Nobody is in the chat. |
| `sittings` | none | script: `script_secs`, `script_calls`; steps; lists |
| `latest_only` | yes | no |

### `Outside`

Adds `tools` (the tools called there, for a tool server) and
`services` (what must be turned on for it at the authority).
`Grant::services` goes; a feature's services are those of its outside
list, in order, each once.

### `Change`

`in_job: InJob` becomes `in_step: InStep`; values `Bound`, `Reads`,
`Note`, `Listed(&Listing)` as today.

## In memory

### `RunOf` (what a handler knows of the run it is in)

| Field | Before | After |
| --- | --- | --- |
| `kind: SourceKind` | chat, schedule, job | `started_by: Option<String>`: the id of the feature whose source started it, as the run's row holds it (also once that feature is no longer registered); none for a chat's |
| `under` | `chat:<id>`, `job:<id>`, `run:<id>` | `chat:<id>`, `<feature>:<id>` where the feature declares sittings (so `job:<id>`), `run:<id>` |
| `job` (the core's) | the job's id | `work`: the work's id where the feature declares sittings |

### `Here`, `Record` (answers of `cx.runs()`)

`Here { run, of, spent, ran_out }`; `Record { calls, changes }`.
`Call`, `Made`, `ToolOf`, `Took`, `RanOut`, `Begin` are as today
(`ToolOf` gains `takes(args)`).
