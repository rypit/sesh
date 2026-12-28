# Contract: places' section in the person's folder

## Who owns a path (research R6)

- A feature declares its places (`Keeps::folder`, `Place::at`, a
  directory prefix ending `/`). One place may lie inside another
  feature's: `memory/` (memory) holds `memory/places/` (places).
- A path's owner is the feature whose place is the **longest** prefix
  of it. `cx.folder()` refuses a path whose owner isn't the calling
  feature, even when one of its own places is a shorter prefix.
- No two features declare the same place; a feature doesn't declare a
  place inside one of its own.
- Held by the core's folder tests, the registry test in
  `sesh-features` (`together/`), and principles.rs
  `a_folder_path_has_one_owner`.

## The section

| Path | Written by | Form |
| --- | --- | --- |
| `memory/places/<slug>.md` | places, on the person's yes (`places.remember`, the place card's Save) | spec 124 `folder-times.md` § Remembered places header, then detail lines |
| `memory/places/INDEX.md` | places, from the pages' headers, in the same change as any page | `- Name (also: …): address` a line, by name |

- The slug is the name, lowercased, words joined by `-`, as memory's
  pages are.
- Neither file says where the person is or was, or when (spec 124
  FR-039). A detail the person types by hand is kept as data.
- Places indexes each page under the search kind `place` (spec 124
  FR-040) and gives `INDEX.md` before each turn (at most 1,000
  characters).
- The folder card lists the section as "Places", opening places' card.
