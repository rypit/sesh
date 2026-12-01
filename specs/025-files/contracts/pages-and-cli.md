# Contract: My files, the operator's commands and the admin API

## My files

A section of the person's page (the grant of specs/022's
`/schedules/{grant}`), beside schedules and Activity.

| Route | Does |
| --- | --- |
| `POST /schedules/{grant}/files` | the owner's files: `{id, name, kind, size, origin, agent, stored, removes, keep}` |
| `POST /schedules/{grant}/files/{id}/download` | the bytes, as the card's download |
| `POST /schedules/{grant}/files/{id}/keep` | `{keep: true or false}` |
| `POST /schedules/{grant}/files/{id}/delete` | removes the file |

The page shows the workspace's use against its limit. Names are shown
escaped, with hidden characters marked.

## `sesh files`

| Command | Does |
| --- | --- |
| `sesh files list <owner>` | name, kind, size, origin, stored, removal date; never content |
| `sesh files add <owner> <path> [--name <name>]` | stores a local file in the owner's workspace (`origin: added`) |
| `sesh files remove <owner> <id>` | removes one |

## Admin API (the admin listener only)

| Route | Does |
| --- | --- |
| `GET /admin/files?owner=` | the list |
| `POST /admin/files?owner=&name=` | the body is the file |
| `POST /admin/files/remove` | `{owner, id}` |

## `sesh doctor`

- `webui-features`: the two new pins and the key allow-list.
- `network-layout`: `extract` on its pair network only.
- `files`: the workspace volume is writable, and the extractor
  answers, or the check says text can't be read.
