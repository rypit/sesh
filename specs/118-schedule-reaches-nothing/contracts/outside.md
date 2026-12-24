# Contract: what a feature declares it reaches, and how it asks

After this change (it replaces the `outside` part of
`specs/037-features-and-core/contracts/core.md` §4 where they differ).

## The declaration

```rust
Outside {
    component: "freshrss",          // its name in the component map
    at: "http://freshrss:80",       // one address; `[outside] freshrss = "…"` replaces it
    reply_max: 1_048_576,
    secs: 10,
    gap_ms: 0,
    tools: &[],
    services: &[],
}
```

- A service is one named component at one address. There is no kind of
  service that is "any host".
- A feature with no outside service leaves `reaches.outside` empty;
  `schedule`, `job`, `library` and `memory` do.

## The request

```rust
cx.outside.call(component, path, query, req)
```

- `component` must be one the calling feature declared: any other is
  refused, nothing sent ("That address is not one this feature may
  reach; nothing was sent.").
- `path` is from `/`, under the address's own path: one that would
  leave it (a dot segment, a query, a fragment) is refused, nothing
  sent.
- There is no request by a whole address. A feature cannot ask the core
  to fetch a URL.

## What does not change

- `cx.mcp` and `cx.rest`, a declared service's `tools` and `services`,
  the pace (`gap_ms`), the limits on a reply.
- `outside::public`, `outside::addresses`, `outside::pinned`: the one
  rule for a public address, for the egress port, the browser's site
  rules and a feed's address before `news` hands it to its service.

## `schedule.propose`

| Argument | |
| --- | --- |
| `title`, `request` or `recipe`, `chat`, `notify`, `until` … | as before |
| `every_minutes` | run this often |
| `at`, `days` | run at this time of day, on these days |
| `watch` | **removed**: a call that names it is refused as an unknown argument, and nobody is asked |
