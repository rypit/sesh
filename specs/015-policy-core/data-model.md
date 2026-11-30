# Data model: Policy core

## Policy row (declared by a connector)

| Field | Type | Notes |
|---|---|---|
| `action` | text | `<connector>.<action>`, for example `mail.send` or `browser.submit`. |
| `methods` | list | The connector methods it covers. Every `Effect::Change` method is in exactly one row. |
| `scope` | list of `ScopeField` | Each is a name (`recipient`, `guest`, `site`, `note`) and a kind (`Address`, `Host`, `Exact`). |
| `default` | `Allow`, `Ask` or `AskDynamic` | `AskDynamic`: the connector's `asked()` decides per call (the browser's submit and first login). |
| `standing` | bool | Whether Always allow and Always deny are offered. False for `browser.upload`. |
| `repeat_safe` | bool | For the later dry run: an allowed change that may run twice. |

Validation:
- a `standing` row has at least one scope field;
- a row's default agrees with the descriptor's `requires_approval` and `may_ask`.

## Rule (`policy_rules`)

| Field | Type | Notes |
|---|---|---|
| `id` | text | `r` followed by 12 random hex characters. |
| `owner` | text | A user, who owns the rule's agents (specs/016: every agent is personal). |
| `agent` | text, nullable | NULL: all the owner's agents. |
| `action` | text | A `standing` row's action. |
| `scope` | jsonb | `{field: [values]}`, declared fields only. Each value is valid for its kind: an address or `@domain`; a host or `*.host`. |
| `effect` | `allow` or `deny` | |
| `expires_at` | timestamptz, nullable | |
| `created_at`, `created_via` (`page` or `cli`), `created_by` | | `created_by` is an Open WebUI user id, or `operator`. |
| `revoked_at` | timestamptz, nullable | |
| `last_matched_at` | timestamptz, nullable | |
| `version` | bigint | From a sequence, unique and increasing. |

Rows are immutable apart from `revoked_at` and `last_matched_at`.

## Decision

| Field | Notes |
|---|---|
| `kind` | `allow`, `ask` or `deny`. |
| `rule` | `(id, version)`, or `default`. |
| `offer` | For `ask`: the narrowest scope the call fits, the widenings allowed, and whether standing rules are offered (false for rows that aren't `standing`). |

## Card grant (in memory, like the live view's grants)

A gateway restart only means the card says it expired; the request still waits on the person's phone. No table.


| Field | Notes |
|---|---|
| `id` | |
| `request` | The approval request's id. |
| `agent` | |
| `webui_user` | |
| `secret_sha256` | |
| `expires_at` | The live view's TTL. |
