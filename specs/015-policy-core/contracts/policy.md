# Contract: connector policies, matching and precedence

## Rows

The rows are those in research R2. A connector adding an action that changes something must add its row, and `every_change_has_a_policy_row` fails otherwise.

## Matching (research R3)

| Kind | Rule value | A call's values match when |
|---|---|---|
| Address | `ana@example.org` or `@example.org` | every address in the call equals a value, or has a domain equal to an `@domain` value |
| Host | `shop.example` or `*.shop.example` | the call's host equals the value, or is a subdomain of a `*.` value |
| Exact | any string | equal |

Values are lower-cased and trimmed. There's no Unicode folding.

## Precedence

The steps are taken in order; the first that applies decides.

1. **Is the call out of scope for rules?**
   - It doesn't ask today: allow, with no rule lookup.
   - Its owner isn't a household user (a deferred Household agent): ask, with no standing choices.
2. **Is the call one a rule can't help?** A pre-check failure is refused before any rule, as today.
3. **Is a rule matching?**
   - A matching deny: deny.
   - A matching allow, on a `standing` row: allow.
4. **Otherwise,** or if rules can't be read: ask.

## What the agent is told

- **Allowed by a rule:** the call's result, as if it had been approved. The audit row's reason is "allowed by rule {id} (v{n})".
- **Denied by a rule:** refused, with "{call} is refused by the person's rule; don't retry it".
- **Ask:** as today (012).
