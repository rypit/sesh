-- Memory's tables (specs/037; ADR 0015, ADR 0031, ADR 0037). Both are
-- owner-scoped: the core puts them under the owner policy and grants
-- what the declaration names. A row's owner is the transaction's (the
-- kernel's `sesh.owner`): no statement of memory's names one.

-- A fact an agent saved about its person, or the person corrected.
CREATE TABLE memories (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner      text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    text       text NOT NULL CHECK (char_length(text) BETWEEN 1 AND 2000),
    -- Part of the owner's profile: given to their agents on every turn.
    profile    boolean NOT NULL DEFAULT false,
    created_at bigint NOT NULL,
    updated_at bigint NOT NULL
);
CREATE INDEX memories_by_owner ON memories (owner, updated_at DESC, id DESC);

-- Who changed a memory, when and where; never its text. It goes with
-- its memory.
CREATE TABLE memory_changes (
    id     bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner  text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    memory bigint NOT NULL REFERENCES memories (id) ON DELETE CASCADE,
    kind   text NOT NULL
           CHECK (kind IN ('added', 'updated', 'edited', 'profile_on', 'profile_off')),
    -- The agent that made it; none for the person or the operator.
    agent  text,
    place  text NOT NULL CHECK (place IN ('chat', 'schedule', 'goal', 'card', 'operator')),
    -- The run an agent made it in.
    run    bigint,
    at     bigint NOT NULL
);
CREATE INDEX memory_changes_by_memory ON memory_changes (memory, id);
CREATE INDEX memory_changes_by_run ON memory_changes (run) WHERE run IS NOT NULL;
