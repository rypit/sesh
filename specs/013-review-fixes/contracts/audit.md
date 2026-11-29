# Contract: audit rows for calls that change something

## A change that runs

| # | outcome | call_id | reason |
|---|---|---|---|
| 1 | `attempted` | c1 | `attempt` |
| 2 | `allowed` or `failed` | c1 | as today (`credential …; owner …`, `approved <id>; …`, or the redacted failure) |

## What the agent is told

| Case | `/call` answer |
|---|---|
| The attempt row can't be written | 503, "the audit log is unavailable; nothing was done" |
| Ran, and the outcome row was written | as today |
| Ran, but the outcome row couldn't be written | 500, "{call} was done, but the audit log couldn't record it; don't do it again". The result is not returned. |
| Failed, and the outcome row couldn't be written | 500, "{call} failed, and the audit log couldn't record it" |
| Refused before acting | as today: one row, no `call_id` |
| A read | as today: one row, no `call_id`, and no result if the row can't be written |

An approved run (specs/012) writes the decision row, then the attempt row, then the outcome row. If the attempt write fails, its outcome is "Refused: the audit log is unavailable; nothing was done", and nothing runs.

## Reading unfinished attempts

`sesh doctor` reports `audit-unfinished`: a warning that names each attempt older than ten minutes with no outcome row.

The operator's query (run as the superuser):

```sql
SELECT a.at, a.agent, a.connector, a.method,
       coalesce(o.outcome, 'unknown') AS outcome
FROM audit a LEFT JOIN audit o
  ON o.call_id = a.call_id AND o.outcome <> 'attempted'
WHERE a.outcome = 'attempted'
ORDER BY a.at DESC;
```
