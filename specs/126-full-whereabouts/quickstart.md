# Quickstart: checking where the person is, to the postcode

## Before

```sh
make test-db
```

## Tests

```sh
cargo test -p sesh-core identity            # Now: line, contracts/now-line.md
cargo test -p sesh-gateway-core whereabouts # place, refused, clear (data-model.md)
cargo test -p sesh-gateway-core geocode     # zoom 18; only town to country read
cargo test -p sesh-gateway-core folders     # longest-prefix owner (contracts/folder-places.md)
cargo test -p sesh-feature-places           # current_location and remember (contracts/places-tools.md)
cargo test -p sesh-feature-memory           # no place pages left in memory
cargo test -p sesh-features                 # conformance walk; one owner a path
cargo test -p sesh-cli --test principles    # a_folder_path_has_one_owner; location writers
node --test app/test/*.test.js              # refused reported
make check
```

Expected: all pass. Notably:

- A reverse answer naming a house number, road and neighbourhood keeps
  none of them.
- The tool's point has two decimals; the exact point still reaches
  weather and directions.
- Clear, off and a refusal each leave no point or place.
- `places.current_location` for another owner, or from a feature that
  doesn't declare location, gets nothing.
- `cx.folder()` from memory refuses `memory/places/x.md`.

## On a stack

```sh
make images IMAGES=gateway && sesh up
```

1. Open the chat app at `http://localhost:31337` and allow location.
2. Account shows the town, state, postcode and country, and when.
3. Ask "what's my zip code?": the agent calls `places_current_location`
   once and answers with the postcode and town, and no street. The
   `Now:` line reads `in <town>, <state>, <CC>`.
4. Say "remember this as the cabin; the gate code is in the shed": a
   card shows the new page's lines (town and postcode, a rough point)
   and the index line; yes writes both in one commit under
   `memory/places/`.
5. Turn location off in Account: the next "where am I?" gets
   "Location is off in Account."

## Eval

```sh
sesh eval --only place-remembered
sesh eval --only current-location
```
