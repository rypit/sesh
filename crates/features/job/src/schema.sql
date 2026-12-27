-- Jobs' tables (specs/093; ADR 0089). All are owner-scoped: the core
-- puts them under the owner policy and grants what the declaration
-- names. A row's owner is the transaction's: no statement names one.

-- What sesh counts of a skill, a plan the person saved as a file of
-- theirs (`skills/<slug>.md`; specs/119 FR-046 to FR-053). The file is
-- the plan; this row holds only what a job's start and end change, so
-- they never write the folder. A skill is named here by its path's
-- digest, never by its path or its name.
CREATE TABLE job_skill_counts (
    owner       text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    path_digest text NOT NULL CHECK (path_digest ~ '^[0-9a-f]{32}$'),
    -- The version of the file the person last made or approved: the
    -- only one a schedule begins.
    approved    text NOT NULL CHECK (approved ~ '^[0-9a-f]{40}$'),
    -- Times a job was started from it, times one ended with every step
    -- proven, and how many in a row did not.
    used        int NOT NULL DEFAULT 0,
    proven      int NOT NULL DEFAULT 0,
    fails       int NOT NULL DEFAULT 0,
    made_at     bigint NOT NULL,
    made_at_zone text,
    PRIMARY KEY (owner, path_digest)
);

-- Long work the person started: a plan sesh runs one step a sitting.
-- Its agent, request and chat never change after the person's yes.
CREATE TABLE jobs (
    id        text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner     text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent     uuid NOT NULL,
    -- Where its result goes: the stored chat it was started in, or none
    -- for the person's main chat with the agent.
    chat      text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
    -- What the person asked for, as the agent wrote it: untrusted.
    request   text NOT NULL CHECK (char_length(request) BETWEEN 1 AND 2000),
    state     text NOT NULL CHECK (state IN ('running', 'stuck', 'done', 'stopped')),
    -- The step it is at.
    step      int NOT NULL DEFAULT 1 CHECK (step >= 1),
    -- Every run it has had (FR-029).
    sittings  int NOT NULL DEFAULT 0,
    -- The run its plan was handed over in (FR-034).
    taken_run bigint,
    -- The skill it was started from, or was saved as: its path's
    -- digest, kept when the skill is removed.
    skill     text CHECK (skill IS NULL OR skill ~ '^[0-9a-f]{32}$'),
    -- Why it ended, when it did not finish.
    ended_why text NOT NULL DEFAULT ''
              CHECK (ended_why IN ('', 'person', 'operator', 'sittings', 'agent_gone', 'no_result')),
    made_at   bigint NOT NULL,
    made_at_zone text,
    moved_at  bigint NOT NULL,
    moved_at_zone text,
    ended_at  bigint,
    ended_at_zone text
);
CREATE INDEX jobs_by_owner ON jobs (owner, made_at);

-- A job's steps, the gateway's Final Review last. Its kind, title,
-- description and what it names never change.
CREATE TABLE job_steps (
    owner    text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    job      text NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    n        int NOT NULL CHECK (n >= 1),
    kind     text NOT NULL CHECK (kind IN ('find', 'do', 'ask', 'wait', 'write', 'final')),
    title    text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 60),
    about    text NOT NULL CHECK (char_length(about) <= 200),
    -- A do step's tool, or the read a wait step repeats.
    tool     text CHECK (tool IS NULL OR char_length(tool) BETWEEN 1 AND 128),
    args     jsonb,
    hours    int CHECK (hours IS NULL OR hours BETWEEN 1 AND 168),
    question text CHECK (question IS NULL OR char_length(question) BETWEEN 1 AND 300),
    state    text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'proven', 'skipped', 'stuck')),
    -- What the gateway's record showed: never a model's word.
    proof    jsonb,
    -- The step's note: its run's reply, cut, or the gateway's own from
    -- the record; an ask step's answer. Untrusted.
    note     text NOT NULL DEFAULT '' CHECK (char_length(note) <= 1000),
    -- Tries that did not count, and the sittings of the try it is in.
    tries    int NOT NULL DEFAULT 0,
    sittings int NOT NULL DEFAULT 0,
    -- Why the last try did not count.
    why      text NOT NULL DEFAULT '',
    -- The run that ended waiting for the person's yes, while it does.
    wait_run bigint,
    -- When a wait ends, or looks next; when an ask or a wait began.
    wake_at  bigint,
    wake_at_zone text,
    began_at bigint,
    began_at_zone text,
    PRIMARY KEY (job, n)
);

-- Which step each of a job's runs was a sitting of; the run a plan was
-- handed over in is the first step's.
CREATE TABLE job_runs (
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    job   text NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    run   bigint NOT NULL,
    step  int NOT NULL,
    PRIMARY KEY (job, run)
);

-- A run that used up its calls with nothing handed over, which the
-- person may continue (FR-035). Its id is the job's, if a plan comes of
-- it. Nothing an agent wrote is kept here.
CREATE TABLE job_rests (
    id      text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner   text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent   uuid NOT NULL,
    chat    text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
    -- The run that used up its calls, and how many results it held.
    run     bigint NOT NULL,
    results int NOT NULL,
    state   text NOT NULL DEFAULT 'offered' CHECK (state IN ('offered', 'due', 'done')),
    made_at bigint NOT NULL,
    made_at_zone text
);
CREATE INDEX job_rests_by_owner ON job_rests (owner, made_at);
