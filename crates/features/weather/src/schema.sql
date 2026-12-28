-- weather's one table (specs/097, ADR 0093): what a forecast's card
-- shows, kept a day. Owner-scoped: the core puts it under the owner
-- policy and grants what the declaration names. A row's owner is the
-- transaction's: no statement names one.

-- One forecast as its card shows it: where and what was asked, and the
-- numbers that came back (with the place found by its name, which
-- others wrote), and when. The same question again in one run replaces
-- it, so a run shows one card for it. Removed a day after it was read.
CREATE TABLE weather_shown (
    id        text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner     text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    run       bigint,
    latitude  double precision NOT NULL,
    longitude double precision NOT NULL,
    imperial  boolean NOT NULL,
    days      int NOT NULL CHECK (days BETWEEN 1 AND 16),
    shown     jsonb NOT NULL,
    made_at   bigint NOT NULL,
    made_at_zone text
);
CREATE UNIQUE INDEX weather_shown_once_a_run
    ON weather_shown (owner, run, latitude, longitude, imperial, days) WHERE run IS NOT NULL;
CREATE INDEX weather_shown_by_age ON weather_shown (owner, made_at);
