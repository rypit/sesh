-- google_mail's table (specs/082; threat model F16). Owner-scoped: the
-- core puts it under the owner policy. A row's owner is the
-- transaction's (the kernel's `sesh.owner`): no statement of
-- google_mail's names one.

-- When each plain draft was left: one asked nobody, so the bound of an
-- hour (`drafts_per_hour`) is counted here. Nothing of a draft is kept;
-- rows older than an hour go when the next draft is left.
CREATE TABLE google_mail_drafts (
    id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
    at    bigint NOT NULL,
    at_zone text
);
CREATE INDEX google_mail_drafts_owner_at ON google_mail_drafts (owner, at);
