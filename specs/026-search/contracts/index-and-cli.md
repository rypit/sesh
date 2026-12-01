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
| `sesh search status` | per person and kind: items, passages, waiting for a vector, with a time to live; pruned since start; whether embedding and reranking answer; the embedding model and how many passages were made with another |
| `sesh search rebuild [--owner <name>]` | marks passages to be embedded again; search keeps answering |

Nothing prints a title, a passage or a query.

## Admin API (the admin listener only)

| Route | Does |
| --- | --- |
| `GET /admin/search/status` | the status |
| `POST /admin/search/rebuild` | `{owner?}` |

## `sesh doctor`

- `search`: both services answer, or says which doesn't and what that
  costs (no meaning, or no reranking); warns when passages were made
  with another embedding model.
- `network-layout`: `rerank` on its pair network only.
