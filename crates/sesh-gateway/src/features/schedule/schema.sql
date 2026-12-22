-- Schedules' tables (specs/037; ADR 0029). Both are owner-scoped: the
-- core puts them under the owner policy and grants what the declaration
-- names. A row's owner is the transaction's: no statement names one.

-- A standing request the person approved. What it does and when is its
-- file in the person's `schedules/` folder (specs/108 US7); this row is
-- the person's own choices on its cards and its firing state. Its
-- agent, its file and its chat are never changed (the gateway may update
-- only the columns its declaration names), and the gateway can't delete
-- one.
CREATE TABLE schedules (
    id             text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner          text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent          uuid NOT NULL,
    -- Its file, by its path's digest: no path, no name.
    path_digest    text NOT NULL CHECK (path_digest ~ '^[0-9a-f]{32}$'),
    -- The version of its file the person said yes to: the proposal's, or
    -- their last approved change's. No time fires another (FR-046), and
    -- its card reads this version from the folder's history once the
    -- file is gone (FR-047).
    version        text NOT NULL CHECK (version ~ '^[0-9a-f]{40}$'),
    -- What its last firing began from its skill: no time fires while
    -- this is unfinished (specs/093 FR-043).
    job            text CHECK (job IS NULL OR char_length(job) BETWEEN 1 AND 64),
    -- Where results go: a stored chat of the owner's, or none for their
    -- main chat with the agent.
    chat           text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
    state          text NOT NULL CHECK (state IN ('active', 'paused', 'cancelled', 'ended')),
    -- Why it is paused: by the person, by the operator, after failures in
    -- a row, its agent gone, its skill gone, or its file not the version
    -- the person approved (gone, changed or unreadable).
    paused_why     text NOT NULL DEFAULT ''
                   CHECK (paused_why IN ('', 'person', 'operator', 'failures', 'agent_gone',
                                         'skill_gone', 'file')),
    -- Who ended it: the person, the operator, its end date, or its one
    -- time having come.
    ended_by       text NOT NULL DEFAULT ''
                   CHECK (ended_by IN ('', 'person', 'operator', 'date', 'once')),
    next_run_at    bigint,
    -- When the scheduler was first told the time `next_run_at` is due.
    offered_at     bigint,
    ends_at        bigint NOT NULL,
    period_secs    bigint NOT NULL CHECK (period_secs > 0),
    extend_offered boolean NOT NULL DEFAULT false,
    failures       int NOT NULL DEFAULT 0,
    skipped        int NOT NULL DEFAULT 0,
    -- A watched page: only digests of its text, never the text.
    page_digest    text NOT NULL DEFAULT '' CHECK (page_digest ~ '^([0-9a-f]{64})?$'),
    -- A changed page's digest, kept once its run has happened.
    seen_digest    text NOT NULL DEFAULT '' CHECK (seen_digest ~ '^([0-9a-f]{64})?$'),
    last_run_at    bigint,
    last_end       text,
    -- The operator asked for a run now, whatever the time.
    run_now        boolean NOT NULL DEFAULT false,
    -- The person let its results notify them during their quiet hours:
    -- chosen with their yes, changed only on its card or by the operator.
    rings          boolean NOT NULL DEFAULT false,
    created_at     bigint NOT NULL,
    CHECK (state IN ('cancelled', 'ended') OR ended_by = '')
);
CREATE INDEX schedules_by_owner ON schedules (owner, created_at);

-- A run in which the agent said there is nothing to report: nothing is
-- posted. Its id only.
CREATE TABLE schedule_quiet_runs (
    run   bigint PRIMARY KEY,
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), '')
);
