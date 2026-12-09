# 0019. Every connector has one shape, and the gateway reaches it only through that shape

- **Status**: Superseded by 0043
- **Date**: 2026-11-29
- **Supersedes / Amends**: none. It changes how the gateway's code reaches the connectors (ADR 0004), not what reaches what.

## Context

The gateway reaches every adopted component through a connector. After feature 012, the gateway's call path knew each connector by name, in up to eight places. A new connector, or a changed one, meant editing all of them (issue #31):
- the dispatch;
- the per-call approval gates (the browser, memory);
- 012's rule for when an earlier request is looked up;
- the feeds pre-check;
- the browser's page re-check before an approved run;
- the list of connectors whose audit entries name the owner;
- the approval display;
- the doctor's checks.

Several of those are safety rules. Forgetting one weakens the gateway without failing a test.

## Decision

1. **A `Connector` trait** (`crates/sesh-gateway/src/connectors/mod.rs`) is the one shape. Each connector is a unit struct in its own module that implements it.
   - **Required:** the descriptor names it serves, its descriptors, and `call`.
   - **Optional, with defaults that ask nothing and check nothing:**
     - `may_ask` and `asked`: a gate that decides per call;
     - `identified_by_what_it_reads`: the call's identity includes what the gate read, such as a browser element, so an earlier request is looked up only after the gate runs;
     - `precheck`: run before the person is asked, and again before an approved run;
     - `still_as_shown`: run before an approved run;
     - `reaches_owner_data`: the call's audit entry names the owner.
2. **One static registry** lists the connectors, in the order agents see their descriptors. `connectors::of(name)` finds the one serving a descriptor.
3. **`calls.rs` reaches connectors only through the trait.** It resolves the connector once, in `check_agent_call`, and matches on no connector name.
4. **Unit tests check the registry:**
   - every descriptor is served by exactly one connector;
   - test connectors appear only in test stacks;
   - a method identified by what it reads can ask;
   - the safety rules the name matches carried are declared on the connectors that need them.
5. **The approval display stays in one table,** `APPROVAL_DISPLAY`, applied to the descriptors. It already has its own completeness test (specs/012).
6. **The doctor's per-connector checks are out of scope here.** They run in the CLI, through the gateway's admin API, and moving them is a separate change.

## Alternatives

- **A registration table of function pointers.** Async functions behind plain pointers need boxed futures and explicit lifetimes for every hook. A trait gives each hook a name and a default.
- **An enum of connectors with one `match` per hook.** It keeps every connector's rules in one file, but scattered across hooks: the safety rules for one connector would again live in several places.
- **Native async functions in traits, without `async-trait`.** They can't be called through `dyn Connector`, which the registry needs. `async-trait` was already in the dependency tree through another crate.

## Consequences

- **A new connector** implements the trait, and joins the registry and `APPROVAL_DISPLAY` if it can ask. The registry's tests fail if it collides with an existing name, or declares a gate it can't use.
- **Each adopted component is still reached through exactly one module.** The registry adds an entry point, not a second path.
- **No behaviour changes.** The unit tests and all stack tests pass unchanged.
