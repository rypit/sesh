# Contract: runs, what a feature declares of them, and `cx.runs()`

It replaces, for these points, §6 of
`specs/037-features-and-core/contracts/feature.md` and the hand-over
part of `specs/093`'s contracts. Everything else of a run (its record,
its end, posting, the scheduler's one background run at a time for
each agent) is unchanged.

## A run's kind

A run is a chat's, or a feature's source made it due and the run holds
that feature's id (`Run::feature`). An answer's follow-up run holds
what the run it follows held. The core has no other kind.

| | `started_by` | `feature` | `source` |
| --- | --- | --- | --- |
| a chat's | `chat` | none | the stored chat's id, or empty |
| a source's | `source` | the feature's id | the feature's own id for what it is about |
| an answer's | `answer` | as the run it follows | as the run it follows |

A run's audit row carries the feature's id where it carried the kind
(`"id": "job"`, reason `… (job)`), `chat` for a chat's, and `answer`
in the reason of an answer's run.

## What a feature declares

```rust
background: Background {
    runs: Some(&Runs {
        source: &source::SOURCE,
        called: Words::new("Your job"),
        turn: "This is a run of a job your owner started. Nobody is in the chat.",
        sittings: Some(Sittings {
            script: Some(Script { secs: "script_secs", calls: "script_calls" }),
            steps: true,
            lists: true,
        }),
        latest_only: false,
    }),
    ..Background::NONE
},
```

| Declared | The core then |
| --- | --- |
| `called` | labels, on an ask's card, the thing whose run asked, with the name `RunSource::named` gives |
| `turn` | puts this line in the identity block of each of its runs |
| `sittings: None` | treats each run alone: its own status, `run:<id>` as what features keep things under, the record of the run before given to an answer's follow-up, the hand-over offered where the agent has a feature that takes work |
| `sittings: Some(_)` | treats every run for one id as one piece of work: a change an earlier sitting made (or its list made) is answered "already made"; the status covers every sitting; a follow-up carries no record; features keep things under `<feature>:<id>`; no sitting is offered the hand-over |
| `script: Some(_)` | gives a script in a sitting the feature's own `secs` and `calls` (its settings), and counts none of the script's calls among the sitting's |
| `steps: true` | asks `RunSource::allows` before each call of a sitting; `None` lets the call go on to the kernel's own checks, words refuse it |
| `lists: true` | lists a change declared `InStep::Listed` where it would ask, and closes the sitting's list into one ask when the run ends |
| `latest_only: true` | starts no follow-up for an answer once a later run for the same id has started |

`RunSource` loses the `kind` argument of `resume` and `named`; `Due`
and `Ended` lose `kind`. `allows` and `tools` are as before.

## What a handler knows of its run

`cx.run: Option<RunOf>`:

- `id`, `by_chat`, `chat`, `under` as before;
- `started_by: Option<String>`: the id of the feature whose source
  started it, as the run's row holds it; `None` for a chat's (and an
  answer's that follows one). It is the row's own value, so a run
  kept from before its feature was removed still reads as a run
  nobody is in the chat for.

A feature asks "is this one of my own runs" with
`run.started_by.as_deref() == Some(MINE.id)`.

## `cx.runs()`

`cx.runs()` is refused (`Refusal::Invalid`) for a feature that
declares neither `runs` nor `takes`. Each question reads the owner's
rows only, in the caller's transaction.

| Question | For | Answers |
| --- | --- | --- |
| `calls()` | either | the calls a sitting may make |
| `here()` | `takes` | the run this call or hook is in: its id; `of`, the feature's own id for it when its source started it; `spent`, it passed the hand-over point or closed its calls; `ran_out`, it used up its calls with nothing handed over and no plan waiting (never for one of the feature's own sittings). `None` outside a run |
| `record(id)` | either | every call and every change of the runs this feature started for `id`, oldest first; for a feature with `takes`, also of the run `id` took over |
| `take(id)` | `takes` | marks the run this call is in as taken by `id`; says whether it is still in progress |
| `tool(agent, name)` | `takes` | a tool of the agent's own that a plan may name: how it stands in a step, and `takes(args)` |
| `unfinished(source, began)` | `runs` | whether the work `began`, or what the last run started for `source` handed over, is unfinished |
| `known(name)` | `runs` | whether the owner has saved work of that name |
| `begin(b)` | `runs` | begins the owner's saved work for an agent of theirs granted the feature that holds it |

The last three are answered by whichever feature declares
`Takes::works`, called by the core with that feature's own `Cx`; the
asker never names it.

`cx.began_under()` is unchanged and open to any feature: in a sitting
of work a stored chat's run handed over, what that chat keeps things
under.

## The old names

| Was | Is |
| --- | --- |
| `sitting_calls()` | `runs()?.calls()` |
| `sitting_of()`, `sitting_spent()`, `ran_out()` | `runs()?.here()` |
| `job_calls(id)`, `job_made(id)` | `runs()?.record(id)` |
| `take_run(id)` | `runs()?.take(id)` |
| `tool(a, n)`, `tool_takes(a, n, args)` | `runs()?.tool(a, n)`, `.takes(args)` |
| `work_unfinished(id)`, `work_left_by(source)` | `runs()?.unfinished(source, began)` |
| `work_known(name)`, `work_begin(b)` | `runs()?.known(name)`, `.begin(b)` |
| `cancel_runs(kind, id)` | `cancel_runs(id)` |
| `Background::Job`, `SourceKind::Job` | none |
| `InJob`, `in_job` | `InStep`, `in_step` |
