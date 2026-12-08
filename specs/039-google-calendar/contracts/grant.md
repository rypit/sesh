# Contract: a grant

What a feature declares and gets, and what a person sees. The core's
side is `core/grants.rs`, `core/seams/oauth.rs`, `core/cards/connect.rs`.

## A feature declares

```rust
credentials: &[Credential {
    name: "GOOGLE",
    whose: Whose::Person,
    kind: CredentialKind::Grant(&Grant {
        authority: &oauth::GOOGLE,
        scopes: &["https://www.googleapis.com/auth/calendar.events", …],
        service: Words::new("Google Calendar"),
    }),
    rotate: None,
}]
```

One grant per feature. `oauth::GOOGLE` is the core seam's constant: a
feature never holds an authority's address.

## A feature gets

- `cx.grant().token().await -> Result<SecretValue, Refusal>`: an access
  token, refreshed if need be. With no grant it is
  `Refusal::NeedGrant`, which the kernel turns into the connect card on
  the run and a fixed note to the agent, as a missing site login is.
- `cx.grant().status().await -> { client: bool, connected: bool }`.
- `cx.mcp(component, tool, arguments).await -> Result<Value, Refusal>`:
  one `tools/call` with the grant's token. `Refusal::Confirm` when the
  service asks the person.

## The connect card (`/c/core/connect/<grant>`, about: the feature)

| Stands | Drawn |
| --- | --- |
| no client | a note saying the operator gives these, a form (client id, client secret), Save |
| a client, not connected | the service's name, the redirect address to register (the gateway's own, as code), Connect (leaves to the gateway's window), Forget the client |
| connected | since when, Disconnect (confirmed) |

Every word is the core's or the feature's declared `service`. Nothing
typed is echoed.

## Routes

- `POST …/act` `save` | `connect` | `forget` | `disconnect`: each
  audited first, by owner and feature, never a value.
- `GET /grant/go/<nonce>`: single use, two minutes; redirects to the
  authority with `client_id`, `redirect_uri`, `response_type=code`,
  `scope`, `state`, `code_challenge`, `code_challenge_method=S256`,
  `access_type=offline`, `prompt=consent`.
- `GET /grant/back?state&code`: the state must be one issued, unused,
  unexpired; its owner is the grant's owner. Exchanges the code, checks
  the granted scopes hold every declared one, stores the refresh
  token, writes `grants`, tells the waiting agent. Answers with a page
  of fixed words. Never framed; no script.

## The confirmation's card (`/c/core/confirm/<grant>`, about: its id)

Heading: "{service} asks you to confirm" and the action's own words.
The message as outside text. Buttons: for a change, Allow once and
Don't allow; for a read, Always allow and Don't allow. Answered once.
