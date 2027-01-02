# Data model: One command that builds sesh from the checkout, then sets it up

## Build stamp

A string, printed by `scripts/build-stamp.sh` and compared whole:

| Form | Meaning |
| --- | --- |
| `<40 hex>` | built from that commit with a clean checkout |
| `<40 hex>+dirty-<12 hex>` | built from that commit with uncommitted changes, hashed |
| `none` | no git, or not a repository |

Two stamps match only when they are equal and neither is `none`.

- The command's stamp: compiled in (`SESH_BUILD`).
- An image's stamp: its `org.sesh.build` label; an image without the
  label has no stamp (treated as `none`).

## Mismatch

For each image a check covers: the image's name, its stamp (or none)
and the command's stamp. A check passes when every covered image's
stamp matches the command's; an image that isn't on the machine is
not a mismatch (Compose reports it when it pulls or starts).
