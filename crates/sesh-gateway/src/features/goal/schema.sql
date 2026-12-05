-- Goals' tables (specs/037; ADR 0030, ADR 0043 d7). Both are
-- owner-scoped: the core puts them under the owner policy and grants
-- what the declaration names. A row's owner is the transaction's: no
-- statement names one.

-- An errand an agent started in its owner's chat, which the core works
-- in runs until it ends. Its agent, title, request and chat never change.
CREATE TABLE goals (
    id          text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner       text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent       text NOT NULL,
    title       text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 60),
    request     text NOT NULL CHECK (char_length(request) BETWEEN 1 AND 2000),
    -- The chat it was started in, if a stored one; else the main chat.
    chat        text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
    -- due: its next run is due; waiting: a run ended waiting on the
    -- person; then one of the ends, which nothing leaves.
    state       text NOT NULL
                CHECK (state IN ('due', 'waiting', 'done', 'failed', 'expired', 'cancelled')),
    -- The run that ended waiting on the person.
    waiting_run bigint,
    -- What the agent said remains: its own words, untrusted.
    next        text NOT NULL DEFAULT '' CHECK (char_length(next) <= 500),
    runs        int NOT NULL DEFAULT 0,
    failures    int NOT NULL DEFAULT 0,
    deadline    bigint NOT NULL,
    -- Who or what ended it.
    ended_by    text NOT NULL DEFAULT ''
                CHECK (ended_by IN ('', 'agent', 'person', 'operator', 'limit', 'failures', 'agent_gone')),
    created_at  bigint NOT NULL,
    ended_at    bigint,
    CHECK ((state IN ('due', 'waiting')) = (ended_at IS NULL))
);
CREATE INDEX goals_by_owner ON goals (owner, created_at);

-- A run in which the agent said the goal isn't finished, with what it
-- said remains. Read and removed when the run ends.
CREATE TABLE goal_checkpoints (
    run   bigint PRIMARY KEY,
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    next  text NOT NULL CHECK (char_length(next) BETWEEN 1 AND 500)
);
