# Data model: A chat hears what came of its agent's earlier asks

Nothing is stored that is not stored today, and no table or column
changes.

## Notice (as today)

One thing the gateway tells an agent, once. A `Words` value: a fixed
template of the gateway's with the feature's id and the action's id in
its slots, or a fixed line with a feature's id.

| Kind | Where it waits | Marked told by |
| --- | --- | --- |
| a settled ask (done, not done, unknown, waiting, declined, expired) | `asks`, `delivered_at IS NULL` | `asks::take_settled` sets `delivered_at` |
| a change a restart left unknown | `operations` | `operations::take_unknown` |
| a session given back, a credential card answered | memory (`Sessions`) | `Sessions::take` |

All three are taken together by `Kernel::notices(owner, agent)`, for
that agent only, in order: asks oldest first, then operations, then
sessions.

## The notices' block (new: one definition)

Text made from a list of notices:

- empty list: no block;
- otherwise: the heading `Notices from the gateway:`, then one line a
  notice, `- ` and its text, in the list's order, joined by newlines.

Used by a background run's request and, with this spec, a chat's.

## A chat's request to the runtime (changed)

The gateway's blocks, each a system message, in order, then what the
chat app sent (without its tools, files, cards and answers, as today):

1. the identity block;
2. the time;
3. the features' context, when there is any;
4. the notices' block, when there is any (new).

See [contracts/chat-request.md](contracts/chat-request.md).
