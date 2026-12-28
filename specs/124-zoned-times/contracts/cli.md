# Contract: the operator's commands

## `sesh user set <name> --zone <IANA>`

Sets the person's zone (`zone_from: operator`) through the gateway's
admin port; refused for a name jiff doesn't know. The next request from
the person's browser replaces it.

## `sesh user list`

Adds a column: the zone and where it came from (`America/New_York
(browser)`, `Europe/Oslo (operator)`, `none given (UTC)`). It never
shows a location.

## `sesh audit --since/--until`

A date or date-time with no zone is read in UTC, and the first line of
the output says `times in UTC`. Every printed time ends in `Z`.

## `sesh doctor`

The audit line prints its time with `Z`. No check asks for a zone.

## `sesh.toml`

`[gateway] time_zone` is refused: "`[gateway] time_zone` is gone: each
person's zone comes from their browser (specs/124)". `sesh setup` and
`sesh init` write and ask no zone.
