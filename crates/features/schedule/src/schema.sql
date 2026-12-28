-- Schedules' tables (specs/037; ADR 0029; specs/119). Both are
-- owner-scoped: the core puts them under the owner policy and grants what
-- the declaration names. A row's owner is the transaction's: no statement
-- names one.

-- A schedule the person approved. What it does and when are its file's,
-- `schedules/<folder>/schedule.md`: the row keeps the version the person
-- approved, a copy of its times, the person's own choices (its last day,
-- where results go, quiet hours) and how it is running. Its agent, name
-- and chat are never changed.
CREATE TABLE schedules (
    id             text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner          text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent          uuid NOT NULL,
    name           text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    -- Its directory under schedules/: its own name, or under ended/ once
    -- it has ended.
    folder         text NOT NULL
                   CHECK (folder ~ '^(ended/)?[a-z0-9][a-z0-9.-]{0,79}$'),
    -- The version of schedule.md the person approved, and a copy of its
    -- when lines and time zone, set only when one is approved.
    approved       text NOT NULL CHECK (approved ~ '^[0-9a-f]{40}$'),
    when_lines     text[] NOT NULL CHECK (cardinality(when_lines) BETWEEN 1 AND 6),
    tz             text NOT NULL CHECK (char_length(tz) BETWEEN 1 AND 64),
    -- What its last firing began from a skill: no time fires while this
    -- is unfinished.
    job            text CHECK (job IS NULL OR char_length(job) BETWEEN 1 AND 64),
    -- Where results go: a stored chat of the owner's, or none for their
    -- main chat with the agent.
    chat           text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
    state          text NOT NULL CHECK (state IN ('active', 'paused', 'cancelled', 'ended')),
    -- Why it is paused: by the person, by the operator, after failures in
    -- a row, its agent gone, its file not at the approved version, or its
    -- skill gone or not at its approved version.
    paused_why     text NOT NULL DEFAULT ''
                   CHECK (paused_why IN ('', 'person', 'operator', 'failures', 'agent_gone',
                                         'changed', 'skill')),
    -- Who ended it: the person, the operator, its last day, or the last
    -- time of a one-off.
    ended_by       text NOT NULL DEFAULT ''
                   CHECK (ended_by IN ('', 'person', 'operator', 'date', 'once')),
    next_run_at    bigint,
    next_run_at_zone text,
    -- When the scheduler was first told the time `next_run_at` is due.
    offered_at     bigint,
    offered_at_zone text,
    ends_at        bigint NOT NULL,
    ends_at_zone text,
    period_secs    bigint NOT NULL CHECK (period_secs > 0),
    extend_offered boolean NOT NULL DEFAULT false,
    failures       int NOT NULL DEFAULT 0,
    skipped        int NOT NULL DEFAULT 0,
    last_run_at    bigint,
    last_run_at_zone text,
    last_end       text,
    -- The operator asked for a run now, whatever the time.
    run_now        boolean NOT NULL DEFAULT false,
    -- The person let its results notify them during their quiet hours:
    -- chosen with their yes, changed only on its card or by the operator.
    rings          boolean NOT NULL DEFAULT false,
    -- Runs in a row that could not check, and whether the person was
    -- told of them.
    unread         int NOT NULL DEFAULT 0,
    unread_told    boolean NOT NULL DEFAULT false,
    -- When a run said it is finished.
    finished_at    bigint,
    finished_at_zone text,
    created_at     bigint NOT NULL,
    created_at_zone text,
    CHECK (state IN ('cancelled', 'ended') OR ended_by = '')
);
CREATE INDEX schedules_by_owner ON schedules (owner, created_at);
-- One live schedule a directory.
CREATE UNIQUE INDEX schedules_live_folder ON schedules (owner, folder)
    WHERE state IN ('active', 'paused');

-- How a run of a schedule said it ended (`schedule.done`), until its end
-- is handled.
CREATE TABLE schedule_run_ends (
    run         bigint PRIMARY KEY,
    owner       text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    outcome     text NOT NULL CHECK (outcome IN ('nothing', 'changed', 'cannot_check', 'finished')),
    note        text NOT NULL DEFAULT '' CHECK (char_length(note) <= 200),
    wrote_state boolean NOT NULL DEFAULT false
);
