# Contract: the connect card, with a setup

Replaces the card's table in specs/039 `contracts/grant.md`. The
core's side is `core/cards/connect.rs`; the words are the authority's
(`core/seams/oauth.rs`) and the feature's declared `service`.

## What a grant declares

```rust
Grant {
    authority: &oauth::GOOGLE,      // which declares `setup`
    scopes: client::SCOPES,
    service: Words::new("Google Calendar"),
    services: client::SERVICES,     // what its project must have on
}
```

## The card (`/c/core/connect/<grant>`, about: the feature)

| Stands | Drawn, in order |
| --- | --- |
| no client | a warning if the install's address won't be taken; the heading; a note that a client of the person's own is needed; the authority's steps; the redirect address under the authority's name for its box; **Open {authority}'s setup page**; the form (client id, client secret); **Save**; closed: "Made your client another way?" with what it must be and **Turn on {service}'s services** |
| a client, not connected | the heading; the note on the window; which account, and to allow everything; **Connect**, **Forget the client**; closed: "If {authority} shows an error instead" with each declared error and its fix, the redirect address, **Open your clients at {authority}**, **Turn on {service}'s services** |
| connected | the heading; the note; **Disconnect**; closed: "If your agent says {service} refused" with what it usually means, **Turn on {service}'s services**, **Open your clients at {authority}** |

With no setup declared the card is the form and its note alone, as
before. With nothing to turn on, that button is absent.

## Buttons

| Verb | In which states | What the press does |
| --- | --- | --- |
| `save`, `connect`, `forget`, `disconnect` | as before | as before |
| `make` | no client | answers `out`: the setup page |
| `clients` | a client; connected | answers `out`: the clients page |
| `turn_on` | all three, if the grant names services | answers `out`: the turn-on page with the grant's ids |

Each is audited first by owner and feature (`connect card: <verb>`),
never a value. An `out` address is the seam's constant, with the
feature's declared ids after it for `turn_on`; the script opens it in
a tab of its own, `noopener,noreferrer`, only if it is `http` or
`https`. A verb in a state it doesn't belong to is 409; with no setup,
400.

## Coming back (`GET /grant/back`)

`state`, `code` and now `error` are read. With no code, an `error`
the setup declares gets its words; anything else, "the sign-in was not
finished". A refused token request says the secret, the redirect
address or the code. The page's words are fixed; nothing of the
request is in it.

## A refused call

`{component} did not accept sesh's access…` and `{component} says
this isn't permitted…` are followed, for a feature whose authority
declares a setup, by: "If it has refused everything since they
connected, their connect page for {service} says what to check at
{authority}; whoever runs sesh prints its link with `sesh card
{feature} connect <person>`."
