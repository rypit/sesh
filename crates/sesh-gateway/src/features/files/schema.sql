-- files' tables (specs/037; specs/028, ADR 0036; specs/106, ADR 0102).
-- All are owner-scoped: the core puts them under the owner policy. A
-- row's owner is the transaction's (the kernel's `sesh.owner`): no
-- statement of files' names one. sesh keeps every file's bytes itself;
-- the chat app holds a copy only of a file that came from it, or that
-- was handed to the person.

-- What the gateway knows of one of the person's files: its id for
-- agents, the chat app's id for its copy there (if it has one), what
-- reading it gave, whether it is kept, and a fixed set of facts from
-- inside it. A name, a description, a text, a title, tags, a camera and
-- an author are the person's content, a file's own claim, or a model's
-- reading: untrusted.
CREATE TABLE files (
    id          text PRIMARY KEY CHECK (id ~ '^f_[0-9a-f]{32}$'),
    owner       text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    stored      text CHECK (stored ~ '^[0-9a-f-]{36}$'),
    name        text NOT NULL CHECK (char_length(name) <= 300),
    kind        text NOT NULL CHECK (char_length(kind) <= 200),
    size        bigint NOT NULL CHECK (size >= 0),
    sha256      text NOT NULL DEFAULT '' CHECK (sha256 ~ '^([0-9a-f]{64})?$'),
    origin      text NOT NULL CHECK (origin IN ('sent', 'made', 'passed')),
    state       text NOT NULL CHECK (state IN ('waiting', 'reading', 'read', 'unread')),
    -- Why it can't be read: the gateway's own words.
    why         text NOT NULL DEFAULT '',
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 400),
    subjects    text NOT NULL DEFAULT '' CHECK (char_length(subjects) <= 400),
    body        text NOT NULL DEFAULT '',
    -- A PDF's pages, and how many are read.
    pages       integer CHECK (pages >= 0),
    pages_read  integer NOT NULL DEFAULT 0 CHECK (pages_read >= 0),
    -- Kept: exempt from the age limit, with a title and tags.
    kept        boolean NOT NULL DEFAULT false,
    title       text NOT NULL DEFAULT '' CHECK (char_length(title) <= 120),
    tags        text[] NOT NULL DEFAULT '{}' CHECK (cardinality(tags) <= 10),
    -- The file's own facts (specs/106 FR-007), typed by the gateway.
    taken       text CHECK (taken ~ '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$'),
    zone        text CHECK (zone ~ '^[+-]\d{2}:\d{2}$'),
    camera      text CHECK (char_length(camera) <= 120),
    width       integer CHECK (width > 0),
    height      integer CHECK (height > 0),
    -- Where a photo was taken: never in a summary, the index or a log.
    lat         double precision CHECK (lat BETWEEN -90 AND 90),
    lon         double precision CHECK (lon BETWEEN -180 AND 180),
    author      text CHECK (char_length(author) <= 120),
    -- Something in it looks like a key, a token or a password
    -- (specs/108 FR-031): `secret` keeps it out of the index and its
    -- values out of what an agent reads; `fine` is the person's word that
    -- it isn't. Never the value, nor its kind: those are found again.
    -- `moved`: the person moved the values into secrets, but they are
    -- still in the file's own bytes (a PDF, a scan): handing it to another
    -- tool still asks.
    withheld    text NOT NULL DEFAULT '' CHECK (withheld IN ('', 'secret', 'fine', 'moved')),
    -- How many values the person moved into secrets from it: forgotten
    -- with the file.
    moved       integer NOT NULL DEFAULT 0 CHECK (moved >= 0),
    created_at  bigint NOT NULL,
    -- The order files came in, within one second too.
    seq         bigint GENERATED ALWAYS AS IDENTITY,
    read_at     bigint,
    UNIQUE (owner, stored)
);
CREATE INDEX files_by_owner ON files (owner, created_at, seq);

-- One write, make, hand-over or keep of an agent's, in a run: what the
-- per-run limit counts. Ids only.
CREATE TABLE files_uses (
    id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    run   bigint NOT NULL,
    at    bigint NOT NULL
);
CREATE INDEX files_uses_by_run ON files_uses (run);
