# Contract: the index for features, and the operator's side

## For the gateway's own features

A feature never touches the index's tables. It uses:

| Call | Does |
| --- | --- |
| `put(owner, kind, ref, title, fields, body, ttl)` | adds the item or replaces it whole; `ttl` is seconds from now, or none (the kind's default) |
| `remove(owner, kind, ref)` | removes the item and its passages |
| `remove_all(owner, kind?)` | everything of one person, or one kind of theirs |
| `search(owner, query, options)` | what `library.search` runs; options: kind, item, limit, rerank on or off, a similarity threshold and margin |

- `kind` must be registered, or the call fails.
- `put` returns once the text is searchable; the vector follows.
- All text handed in is stored as untrusted content and comes back
  typed as such.

A kind is registered in code with: its name, its default time to live,
and how a result's reference is read. A test fails if a row's kind
isn't registered, and another if a registered kind has no test that
puts, finds and removes an item.

## `sesh search`

| Command | Does |
| --- | --- |
| `sesh search status` | per person and kind: items, passages, waiting for a vector (none yet, or one from another embedding model), with a time to live; pruned since start; which embedding model and whether a reranker are set |
| `sesh search rebuild [--owner <name>]` | marks passages to be embedded again, and rebuilds the vector column when the size changed; search keeps answering on phrases and words |
| `sesh search check` | runs the repository's fixed question set against the configured models, in a scratch owner it removes afterwards, and reports the share found in the first three, the exact-phrase share and the time per search |

Nothing prints a title, a passage or a query.

## Admin API (the admin listener only)

| Route | Does |
| --- | --- |
| `GET /admin/search/status` | the status: counts, the two models, the vector column's size |
| `POST /admin/search/rebuild` | `{owner?}` |
| `POST /admin/search/check` | runs the fixed question set; numbers only |

## `sesh doctor`

- `search`: the `sesh-embed` and `sesh-rerank` aliases are set, or says
  which isn't and what that costs (no meaning, or no reranking); fails
  when the vector column isn't the size the setting says; warns while
  passages wait for a vector (new ones, or ones made with another
  embedding model). Whether each alias answers is `model-channel`'s
  check (specs/026). Every alias is served by the one inference server
  `sesh.toml` names, so none can point elsewhere.
