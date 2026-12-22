# Contract: topics

## In the folder

`topics/<slug>/` with `memory/` (an `index.md`, no `profile.md`: the
person's profile loads in every chat), `files/`, `plans/`, `skills/`,
`schedules/`. A slug is `[a-z0-9-]{1,32}`, unique per person, never
changed. One level: no `topics/` inside a topic.

## In Open WebUI's model picker

The agent's runtime lists, beside the agent's own model, one entry per
topic of its person:

| id | name |
| --- | --- |
| `<agent alias>` | the agent, as today |
| `<agent alias>.topic.<slug>` | the topic's name |

The relay reads the topic from the request's `model`, checks it is one
of the chat's person's topics (the person comes from Open WebUI's signed
header, as today), and passes it to the run. Any other value is refused
as an unknown model. The topic changes what the run sees, never what it
may do: scopes still come from the agent's owner.

## Actions

| Action | Surfaces | Asks |
| --- | --- | --- |
| `topic.add` `{name}` | tool, command | always, on a card with the name |
| `topic.rename` `{slug, name}` | card, command | the person's own |
| `topic.remove` `{slug}` | card, command | on the card, saying it can't be undone |
| `topic.list` | command | never |

memory's actions gain `where` (`topic`, the default in a topic chat;
`me`). library's search gains `topics` (names of other topics to search
too).
