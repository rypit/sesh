-- files' tables (specs/037; specs/028, ADR 0036). Both are owner-scoped:
-- the core puts them under the owner policy. A row's owner is the
-- transaction's (the kernel's `sesh.owner`): no statement of files'
-- names one. The bytes are never here: they stay among the person's
-- own files in the chat app, where the core keeps them.

-- What the gateway learned about one of the person's files: its id for
-- agents, the chat app's id for it, and what reading it gave. A name,
-- a description and a text are the person's content, or a model's
-- reading of it: untrusted.
CREATE TABLE files (
    id          text PRIMARY KEY CHECK (id ~ '^f_[0-9a-f]{32}$'),
    owner       text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    stored      text NOT NULL CHECK (stored ~ '^[0-9a-f-]{36}$'),
    name        text NOT NULL CHECK (char_length(name) <= 300),
    kind        text NOT NULL CHECK (char_length(kind) <= 200),
    size        bigint NOT NULL CHECK (size >= 0),
    origin      text NOT NULL CHECK (origin IN ('sent', 'made', 'passed')),
    state       text NOT NULL CHECK (state IN ('waiting', 'read', 'unread')),
    -- Why it can't be read: the gateway's own words.
    why         text NOT NULL DEFAULT '',
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 400),
    subjects    text NOT NULL DEFAULT '' CHECK (char_length(subjects) <= 400),
    body        text NOT NULL DEFAULT '',
    created_at  bigint NOT NULL,
    -- The order files came in, within one second too.
    seq         bigint GENERATED ALWAYS AS IDENTITY,
    read_at     bigint,
    UNIQUE (owner, stored)
);
CREATE INDEX files_by_owner ON files (owner, created_at, seq);

-- One write, make or hand-over of an agent's, in a run: what the
-- per-run limit counts. Ids only.
CREATE TABLE files_uses (
    id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    run   bigint NOT NULL,
    at    bigint NOT NULL
);
CREATE INDEX files_uses_by_run ON files_uses (run);
