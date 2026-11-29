# Contract: CLI (extends specs/005 contracts/cli.md)

```
sesh user add <name> [--email <email>]
sesh user link <name> --email <email>
sesh user unlink <name>
sesh user list
sesh agent add <name> --owner <user|household> --connectors <list> [--runtime hermes]
```

## `sesh user add` and `sesh user link`

`user add … --email` links as `user link` does.

`user link`:
- prints `linked ana to ana@example.org; run `sesh up` to find their Open WebUI account`;
- is refused, with exit code 1, when:
  - the email is invalid;
  - another user has it ("ben is already linked to ana@example.org");
  - the user doesn't exist.

## `sesh user unlink`

- Clears the email and the account id.
- Prints `unlinked ana; their agents can't be reached from the chat until they're linked again (run `sesh up`)`.

## `sesh user list`

One line per user:

```
ana  sesh-ana-1a2b3c4d  ana@example.org (Open WebUI account found)
ben  sesh-ben-5e6f7a8b  ben@example.org (no Open WebUI account yet: create it, then `sesh up`)
cy   sesh-cy-9c0d1e2f   not linked (`sesh user link cy --email …`)
```

"Found" means `webui_id` is set, as of the last `sesh up`.

## `sesh agent add`

- **`--owner` is required.** Without it, clap's error is followed by: `agents are personal: pass --owner <user> (users: ana, ben; add one with `sesh user add <name>`)`.
- **`--runtime hermes`** is accepted for any owner.
- **An owner with no link:** the reply adds `ana isn't linked to an Open WebUI account yet: `sesh user link ana --email …``.

## `sesh up`

The report adds one line per runtime agent whose owner isn't reachable: `ana-bot: nobody can chat with it until ana is linked (`sesh user link ana --email …`)` or `… until ana@example.org has an Open WebUI account`.

## `sesh doctor`

`webui-links`: pass, warn or fail as research R5 describes. Each warning names the user and the fix.
