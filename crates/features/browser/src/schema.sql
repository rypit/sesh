-- The browser's tables (specs/037; specs/010, ADR 0013). Both are
-- owner-scoped: the core puts them under the owner policy and grants what
-- the declaration names. A row's owner is the transaction's (the
-- kernel's `sesh.owner`): no statement of the browser's names one. Which
-- sites have a stored login is the core's (`site_logins`); a login is in
-- the secret store alone.

-- The sites whose first login with the stored login the person approved:
-- a later login there asks nobody.
CREATE TABLE browser_sites (
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    host  text NOT NULL CHECK (char_length(host) BETWEEN 1 AND 253),
    at    bigint NOT NULL,
    at_zone text,
    PRIMARY KEY (owner, host)
);

-- The sites an agent's browser has opened in one chat (or one background
-- run), after the person's yes or a standing rule: another page there in
-- that chat asks nobody (threat model F2). `chat` is the agent and the
-- chat (or run) it is for; old rows go in housekeeping.
CREATE TABLE browser_chat_sites (
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    chat  text NOT NULL CHECK (char_length(chat) BETWEEN 1 AND 300),
    host  text NOT NULL CHECK (char_length(host) BETWEEN 1 AND 253),
    at    bigint NOT NULL,
    at_zone text,
    PRIMARY KEY (owner, chat, host)
);

-- The hosts an agent's browser was on while the person drove it (threat
-- model F10): what they signed in to there stays signed in, and the agent
-- uses such a site only after `browser.open` asks the person. A yes, or a
-- standing rule for the site, takes the row away.
CREATE TABLE browser_person_sites (
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    agent uuid NOT NULL,
    host  text NOT NULL CHECK (char_length(host) BETWEEN 1 AND 253),
    at    bigint NOT NULL,
    at_zone text,
    PRIMARY KEY (owner, agent, host)
);

-- What an agent's browser downloaded, by the key its file reference
-- names: kept for its agent, at most a few an agent, the oldest going
-- first; read only as a reference's bytes, never into a model.
CREATE TABLE browser_downloads (
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    key   text NOT NULL CHECK (key ~ '^[0-9a-f]{32}$'),
    agent uuid NOT NULL,
    ref   text NOT NULL,
    name  text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 255),
    mime  text NOT NULL,
    size  bigint NOT NULL CHECK (size BETWEEN 0 AND 26214400),
    bytes bytea NOT NULL,
    at    bigint NOT NULL,
    at_zone text,
    PRIMARY KEY (owner, key)
);
CREATE INDEX browser_downloads_by_agent ON browser_downloads (owner, agent, at);
