# Contract: the policy admin API and `sesh policy`

## Admin API

The routes are on the gateway's admin listener, behind the admin token. Agent tokens are refused there, as today.

- **`GET /admin/policy?owner=<user>[&all=1]`** returns `{"rules": [{id, owner, agent, action, scope, effect, expires_at, created_at, created_via, created_by, revoked_at, last_matched_at, version, state}]}`. `state` is active, revoked or expired.
  - Without `all`, only active rules are listed.
  - Addresses are shown, since this is the operator's own view.
- **`POST /admin/policy`** takes `{owner, agent?, action, scope, effect, expires_at?}` and returns `{"rule": {...}}`.
  - It is refused with 400 when:
    - the action isn't a `standing` row;
    - a field isn't declared;
    - a value is invalid for its kind;
    - the owner isn't a household user (Household agents are deferred);
    - the agent isn't the owner's.
  - Each success is audited.
- **`POST /admin/policy/revoke`** takes `{id}` and returns `{"revoked": true}`. A rule that is already revoked is accepted, and the change is audited.

## `sesh policy`

```
sesh policy list [<owner>] [--all]
sesh policy allow <action> --owner <user> [--agent <agent>] --<field> <value>… [--expires 30d]
sesh policy deny  <action> --owner <user> [--agent <agent>] --<field> <value>…
sesh policy revoke <id>
```

- `list` prints one rule per line: id, owner, agent or `all agents`, action, scope, effect, expiry, last matched.
- Each field can be given more than once: `--recipient a@x --recipient @y`.
- Errors are the API's reasons, with exit code 2.
