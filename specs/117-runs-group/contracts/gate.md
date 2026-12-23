# Contract: one gate call (`core/agents/observe.rs`)

```text
Kernel::gated(agent, run, tool, room, written, make) -> Gated

  agent:   the agent's record
  run:     the run the call is in
  tool:    observe::Tool (what the call is: an action's tool, a script,
           a script's call; whether it reads; whether it takes long work)
  room:    Option<usize>: the bytes the agent's reply has for this
           result, where it will be cut to them; None where nothing cuts it
  written: the call's own arguments as text (what it wrote is not
           counted as read)
  make:    a future that makes the call:
           Some(Made { failed, result, told, notices }) or None (given up)

  Gated::Closed(line)    calls are closed: kept as closed, not made
  Gated::NoRecord        the gate's record could not be written: not made
  Gated::Dropped         made was given up (cancelled): nothing came back
  Gated::Back { failed, label, lines, result, told, notices, cut }
```

## What it does, in this order, for every caller

1. Takes the call's place in the sitting (`reserve`), or answers
   `Closed` with the line for why (calls used up, the plan with the
   owner, a job took the run over), or `NoRecord`.
2. Awaits `make`. `None` is `Dropped`.
3. Drops a `told` line that repeats an earlier one of the same call.
4. Works out `cut`: with a `room`, whether the untrusted header and the
   body (the result, `told`, `notices`) are longer than it.
5. Notes the addresses the body holds as read in this run, except those
   in `written`; not for a script (each of its calls notes its own).
6. Settles the place (`settle`) from one rule:
   - `failed`: as made;
   - `asked`: the result is the core's "the person has been asked",
     when it did not fail;
   - `line`: a failed call of the tool that takes long work (its answer
     is the gateway's own line and gets no label);
   - `hold`: the run's results are kept (`Kernel::holds`), it did not
     fail, and the tool is not a script.
7. Gives the label and the gateway's lines.

## What a caller keeps

| Caller | Makes the call | Writes the answer |
|---|---|---|
| `mcp.rs` `direct` | `Kernel::act` in a task, watched for new asks, given up when the request is cancelled | an MCP text: the lines, then the header and body cut to `room` |
| `mcp.rs` `execute` | the executor, watched the same way | the same, with the lines its calls brought after its own |
| `call.rs` | `Kernel::act` | `/call`'s JSON, the lines in `gate`; what the core said kept for the `execute` reply |
| `scheduler.rs` `look` | `Kernel::act` within the run's time limit | nothing: a look has no reader but the record |

`reserve`, `settle`, the shut lines and `Back` are private to
`observe.rs`. Nothing else in the gateway calls them
(`every_tool_result_passes_one_gate_call`, `principles.rs`).

## What does not change

The labels and their order, the lines' words, which calls are counted,
when calls close, the hand-over line, a script's own budget
(specs/093, specs/100, specs/102). `observe.rs`'s existing tests are
not edited.
