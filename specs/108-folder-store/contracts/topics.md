# Contract: topics

The owner, 2026-12-22: "We use openwebuis chat names. If a user renames
the chat, the directory we maintain is also renamed to match. Directory
names are lower case slug versions of the chat title".

## In the folder

`topics/<slug>/memory/<path>.md`. `<slug>` is `paths::slug` of the
chat's name: its letters and digits in lower case, every other run of
characters one `-`, at most 40 characters, and `n-<12 hex>` (a digest
of the name) for a name that leaves nothing. Beneath `memory/` the path
rule is the one of the person's own `memory/` (contracts/folder.md),
with no `profile.md`. One level: no `topics/` inside a topic.

A topic has no row and no file of its own: it is there while a file is
under it or a chat is kept under its slug.

## Which topic a chat is in

At the start of each turn of a stored chat, before the hooks:

| The chat | Its topic |
| --- | --- |
| has no reply yet, or its name is empty or "New Chat" | the one it had, if any; else none |
| can't be read within 3 seconds (Open WebUI down, the key refused) | the one it had, if any; else none |
| isn't the person's own, or is gone | none: nothing is read and nothing is kept |
| has a name and was in no topic | the name's slug |
| has a name whose slug it is kept under | that one |
| has a name with another slug | the new slug, after "A rename" below |

A temporary chat (no id) has none. A background run that posts to a
chat has that chat's topic as last kept, and asks Open WebUI nothing.

Kept: `chat_topics (owner, chat, slug, at)`. The name itself is never
stored, shown, logged or audited, and is read as a name only
(constitution VI).

## A rename

When the chat's name makes another slug than the one it is kept under:

1. The other chats kept under the old slug are asked of Open WebUI (up
   to five; more count as still having the name). One that is gone, or
   whose name no longer makes the old slug, is no longer kept under it.
2. If no other chat has the old name, the old folder holds files and
   the new folder holds none: every file moves to
   `topics/<new>/` in one change (research R14): same versions, same
   history, the index following.
3. Otherwise no folder moves.
4. The chat is kept under the new slug.

## Reading the name

`ChatNames::named(owner, chat)` (`core/topics.rs`), answered by
`core/seams/webui.rs`: `GET /api/v1/chats/<id>` with the person's own
key. It reads `title` (or `chat.title`) and whether the chat's history
holds a reply (a message that isn't the person's, with words). The
chat's messages themselves are not kept or returned.

## What a feature sees

- `cx.run.topic`: the slug, in a chat's run or a background run that
  posts to a chat.
- `FolderDecl::topics`: the top folder lives in topics too.
  `cx.folder().within(slug)` is the handle under `topics/<slug>/`;
  `Write::topic` names a topic for one file of a change.
  `cx.folder().topics()` lists the topics that hold a file.
- A topic file's index reference: `topics/<slug>/<path>`.
- `Options::place` on a search: everywhere, the person's top level, or
  the top level and one topic.

## Memory

| Path an action is given | The file |
| --- | --- |
| `deals.md`, `people/dad.md` | the person's own, under `memory/` |
| `topic/deals.md` | this chat's topic's; refused where the chat has none |
| `topics/<slug>/deals.md` | that topic's: read by anyone who may read memory; changed by an agent only when it is its chat's topic |

`topic` and `topics` are not names for a folder of the person's own
memory. `library.search` is unchanged: everything of the person's, a
topic's file under its full path.

## Not here

No `topic` feature, no tool, no card that makes or picks a topic, no
entry in a model picker, no removal of a topic. Uploads, skills and
schedules are the person's own in every chat.
