-- directions' tables (specs/098, ADR 0094). Owner-scoped: the core puts
-- them under the owner policy and grants what the declaration names. A
-- row's owner is the transaction's: no statement names one.

-- One route as its card shows it: what was asked, the places found
-- (which others wrote), the route OSRM gave, its line thinned, and when.
-- The same route again in one run replaces it, so a run shows one card
-- for it. Removed a day after it was made.
CREATE TABLE directions_shown (
    id        text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
    owner     text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    run       bigint,
    walk      boolean NOT NULL,
    imperial  boolean NOT NULL,
    from_lat  double precision NOT NULL,
    from_lon  double precision NOT NULL,
    to_lat    double precision NOT NULL,
    to_lon    double precision NOT NULL,
    shown     jsonb NOT NULL,
    made_at   bigint NOT NULL,
    made_at_zone text
);
CREATE UNIQUE INDEX directions_shown_once_a_run
    ON directions_shown (owner, run, walk, imperial, from_lat, from_lon, to_lat, to_lon)
    WHERE run IS NOT NULL;
CREATE INDEX directions_shown_by_age ON directions_shown (owner, made_at);

-- How many routes a person asked for in a day (their day, in their zone
-- then: days since 1970-01-01, and the zone in day_zone; specs/124), for
-- the day's limit. No place is kept. Days before yesterday are removed.
CREATE TABLE directions_asked (
    owner  text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    day    bigint NOT NULL,
    day_zone text,
    n      int NOT NULL CHECK (n >= 0),
    PRIMARY KEY (owner, day)
);
