-- docs' table (specs/037; ADR 0008). Owner-scoped: the core puts it under
-- the owner policy. A row's owner is the transaction's (the kernel's
-- `sesh.owner`): no statement of docs' names one.

-- A file handed to Paperless that it had not read when the upload's
-- call ended: the deferred work `file` gives it its owner once read,
-- then deletes the row. Its title and file name find it if Paperless's
-- task names no document.
CREATE TABLE docs_uploads (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner    text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    task     text NOT NULL CHECK (char_length(task) BETWEEN 1 AND 200),
    title    text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    filename text NOT NULL CHECK (char_length(filename) BETWEEN 1 AND 255),
    added_at bigint NOT NULL
);
