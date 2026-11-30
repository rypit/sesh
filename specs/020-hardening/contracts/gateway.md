# Gateway contract: Hardening

## Reply limits

- **Over the limit:** a connector call whose upstream reply exceeds its limit fails with "the reply from <service> was larger than <N> MB". The call's audit row is `refused`, reason `reply too large`.
- **Announced size:** a `Content-Length` over the limit is refused before the body is read.

## Feeds

- **The check:** `feeds.add`, and the admin API's feed add, resolve the host first. With no address, or any address that isn't public (and not in `feed_allow`), they refuse with "feeds can't point at the home network or the server itself" (or "that feed's host doesn't resolve"), audited `refused`, without calling Miniflux.

## Agent listener

- **Requests with no token or an unknown one:**
  - 401 while the source has 20 or fewer failures in the current minute;
  - 429 once it has more.
- **A valid token** is always served.
- **Source:** IPv4 address, or IPv6 /64.

## Background tasks

- **Retention:** at start and every 24 h, `SELECT audit_prune($days)` until it returns 0. One row records the total.
- **Refusal alerts:** when an agent's `refused` rows reach `alert_refusals` within `alert_window_minutes`, one push goes to `audit.operator_topic`. Title: "sesh: repeated refusals". Message: "<agent> was refused <n> times in <m> minutes; run `sesh audit --agent <agent> --outcome refused`". There is no link, no arguments and no reasons.
