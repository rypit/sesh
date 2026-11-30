# Contract: `sesh doctor`'s `webui-features` check

Runs with the other checks; needs the Open WebUI admin login in
`secrets.env`.

**Passes** when every item below holds:

| Item | Expected |
|---|---|
| Each pin in `webui::PINS` reported by `/api/config` | off |
| Tool server connections, machine connections | none |
| Tools, Functions | none (a 404 counts only when the feature is reported off) |
| Each sesh model entry (agents and `agent-main`) | built-in tools off, every category off |
| Skills | none granted to anyone but its owner |
| Open WebUI's `Content-Security-Policy` | exactly the policy `sesh up` wrote |

**Fails** with one line per problem, naming it, and a fix:

```
FAIL webui-features
  ENABLE_CHANNELS is on (constitution IV: channels are shared between people)
  tool server connection "files" exists (constitution II)
  agent-main has built-in tools on (constitution VI)
  skill "groceries" is shared with ben (constitution IV)
  fix: restart Open WebUI to reset the pinned settings (they come from its environment); run `sesh up` for model entries; remove connections, Tools, Functions and shares in Open WebUI's admin settings
```

**Fails closed:** Open WebUI unreachable, the admin login refused, or a
pinned flag missing from `/api/config` (for example after an upgrade)
each fail, naming what couldn't be read.

Restarting Open WebUI resets every pin, since they come from its
environment (`ENABLE_PERSISTENT_CONFIG=False`); `sesh up` rewrites the
model entries. Neither deletes connections, Tools, Functions or shares
(spec Edge Cases).
