-- chats' table (specs/122, ADR 0114). Owner-scoped: the core puts it
-- under the owner policy, and a row's owner is the transaction's.

-- Each chat the person's folder keeps: the chat app's id for it and the
-- day it started (in its own zone, specs/124: started_zone), which
-- together name its directory under `chats/`. No words of the chat: those
-- are in the folder alone.
CREATE TABLE chats_kept (
    owner   text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    chat    text NOT NULL CHECK (chat ~ '^[A-Za-z0-9-]{1,64}$'),
    started text NOT NULL CHECK (started ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$'),
    started_zone text,
    PRIMARY KEY (owner, chat)
);
