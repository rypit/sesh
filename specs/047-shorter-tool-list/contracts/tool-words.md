# Contract: a tool's words

How a feature writes what an agent is listed: an action's `about` and
its arguments' doc comments (specs/047). Every turn of every run
carries the whole list, so each word is paid for on every turn. The
rules keep what a model finds a tool by and calls it rightly with, and
say everything else once.

## What a model reads

- **To find a tool**: its name, and the first sentence of its
  description.
- **To call it**: its arguments' names, which are required, their
  fixed choices, and one example of a format.
- **To plan**: what comes back, and where an id comes from.

## The rules

1. **The first sentence says what the tool does**, in the words a
   person would ask for it with. It names the thing ("a thread", "a
   spreadsheet's cells"), not the feature.
2. **A description says what the tool does and what comes back; an
   argument's description says how to give that argument.** Nothing is
   said in both. Where a description would explain an argument, the
   argument explains itself.
3. **An argument whose name, with its tool, says all there is has no
   doc comment**: `id` on `google_mail_thread`, `query` on
   `web_search`, `title` on `google_docs_create`. Write one only when
   it adds something: where the value comes from, its format, what
   leaving it out means.
4. **A default is said on its argument** ("10 if left out"), not also
   in the description.
5. **An argument several of a feature's tools share is explained
   once**, on the tool that gives the value or the first that takes
   it (`google_sheets_get`'s `id`: "as a Drive search gives it, or
   the long part of its link after `/d/`"). The others carry no
   comment, or only what differs.
6. **Never write that the person is asked.** The core ends an asking
   action's description with "May ask the person." Write a sentence
   about asking only when it says more: when the person is *not*
   asked (`google_mail_send`: "unless they allowed all its recipients
   before"), or what they choose (`schedule_propose`).
7. **Say what comes back**, by field ("each one's id, title, date and
   tags"), and when a result is cut or comes in parts, how to get the
   rest.
8. **Say where an id comes from** ("by the id `google_docs.find`
   gave"), once, on the tool that takes it.
9. **Give a format one example**, in the argument that takes it
   (`2026-04-30T10:00`, `Budget!A1:C20`, `RRULE:FREQ=WEEKLY;BYDAY=MO`).
10. **A bound a model must plan around is said in words** ("at most
    500 cells", "up to 500 characters"), and is the bound the type
    declares. The listed schema shows number ranges and fixed choices,
    not a text's or a list's length; the type still bounds every
    string, number and list, and the kernel checks them.
11. **One line.** A doc comment that wraps puts a line break in the
    list; keep an argument's to one sentence.

## Never

- A tool renamed, or two actions made one tool with a choice of
  action, to save words.
- What comes back, where an id comes from, or a format's example cut
  to save words.
- A second schema written by hand, or a bound left off the type
  because the list no longer shows it.

## What is checked, and what is read

Checked over the registry (FR-013): no listed schema holds a text or
list bound; no asking action's `about` holds one of these sentences,
whole: "The person is asked first.", "Your owner is always asked
first.", "Always asks your owner first." The whole list stays within
`MAX_TOOL_LIST_BYTES`.

Read, by the person reviewing: rules 1 to 5 and 7 to 11. Read
each tool as an agent is listed it, with no other knowledge of the
feature (`the_whole_tool_list_fits_a_turn` says the list's size).

## The arguments that lose their comment (rule 3)

As listed on 2026-12-10; each is confirmed when its feature is edited.

| Tool | Argument | Says today |
| --- | --- | --- |
| `web_search`, `wiki_search`, `docs_search` | `query` | What to search for. |
| `docs_upload`, `google_docs_create` | `title` | The document's title. |
| `files_make` | `title` | A PDF's title. |
| `files_read` | `id` | The file's id. |
| `files_write` | `text` | Its text. |
| `google_calendar_add` | `title` | The event's title. |
| `google_calendar_change` | `title` | A new title. |
| `google_mail_archive`, `_label`, `_thread`, `_trash` | `id` | The thread's id. |
| `google_contacts_change`, `_get`, `_remove` | `id` | The contact's id. |
| `google_sheets_add_tab`, `_append`, `_clear`, `_insert`, `_read`, `_write` | `id` | The spreadsheet's id. |
| `google_sheets_add_tab` | `name` | The new tab's name. |
| `google_slides_add_slide`, `_move_slide`, `_read`, `_remove_slide`, `_replace_text`, `_set_text` | `id` | The presentation's id. |
| `google_slides_move_slide`, `_set_text` | `slide` | The slide's id. |

## The defaults said twice (rule 4)

The description loses "(N unless limit says)"; the argument keeps "N
if left out": `web_search`, `wiki_search`, `news_latest`,
`docs_search`, `google_calendar_events`, `google_calendar_find`,
`google_docs_find`, `google_docs_recent`.
