# Contract: the `memory` connector's changes

Owner and agent always come from the caller's token.

| Method | Effect | Approval | Change |
|---|---|---|---|
| `memory.remember({fact, profile?})` | change | none (default allow, `memory.change`) | `profile` is new |
| `memory.recall({query, limit?, beyond_profile?})` | read | | `beyond_profile` is new; each fact gains `profile` |
| `memory.profile()` | read | | new |
| `memory.forget({id})` | change | none (default allow) | unchanged |

No new change method, so no new policy row. `memory.profile` is added
to `Connector::effects()` as a read.

## `remember`

- `profile: true` asks for the fact to be part of the owner's profile.
- Reply: `{id, status: "added" | "updated", profile: true | false}`,
  and `profile_full: true` when the mark was asked for and the profile
  had no room. The fact is saved either way.
- An update keeps an existing mark, whatever `profile` says.
- `profile: false`, or leaving it out, never removes a mark.

## `profile`

- Returns the owner's profile facts, oldest first:
  `[{id, fact, updated}]`. At most `profile_max_facts`.

## `recall`

- With `beyond_profile: true`, profile facts are left out before the
  limit is applied.
- Each returned fact: `{id, fact, updated, profile}`.

## The runtime's call before each turn

One `execute`:

```js
async () => ({
  profile: await memory.profile(),
  recalled: await memory.recall({ query: "<the message>", limit: 5, beyond_profile: true }),
})
```

For a trivial message, `recalled` is `[]` and `recall` isn't called.
Both lists go to the model in one system message under
`sesh_core::MEMORY_HEADER`, profile first, one fact a line.

## What an agent cannot do

- Take a fact out of the profile without forgetting it.
- Read or mark another owner's facts.
- Issue or open a memories link.
