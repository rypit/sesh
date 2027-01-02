# Contract: the screen seam (`core/sessions.rs`, `Screen`)

Added to specs/037 contracts/core.md §7a. Each has a default, so a
feature whose session keeps nothing still conforms.

```rust
pub struct Last {
    /// A JPEG of the session as it is now, if it has a picture.
    pub picture: Option<Vec<u8>>,
    /// Where it is now, if it has an address: outside text.
    pub place: Option<String>,
}

pub trait Screen: Sync {
    // watch, unwatch, input, send, handed_back: unchanged.

    /// The session at `at` as it is now, taken now (never an earlier
    /// picture); none if nothing is open there.
    fn last<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Last>> { … None }

    /// The session at `at` is put away: what it showed is no longer
    /// open, and what it was allowed to send ends.
    fn close<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> { … }

    /// The person asks for `address` again in the session at `at`.
    /// Checked as an address the person typed; refused in the
    /// feature's words, for the person.
    fn again<'a>(&'a self, at: &'a str, address: &'a str)
        -> BoxFuture<'a, Result<(), Words>> { … Ok(()) }
}
```

What the core does with them:

- `last`: called once as a session ends (never for `restarted`). The
  picture is kept only if it is at most 1 MiB and starts with a JPEG's
  first bytes; the place only if it is `http:` or `https:` and at most
  2048 characters, with its host kept as the site only if it is a
  valid host name. Neither is read further.
- `close`: called after `last` when the person stopped the session.
- `again`: called for "Start again" when the page isn't as the session
  left it. Its error is the card's message.

`cx.session()` (`SessionHandle`):

- `wait()`: as today (the person first, then the agent's other runs),
  and then: the calling run's live session is found or started; a run
  whose session the person stopped is refused.
- `opened()`: `Effect::OpenSession(SessionRef(<session id>))` for the
  calling run's live session; refused if `wait()` gave it none.

The browser (`features/browser/lib.rs`, `cdp.rs`):

- `last`: `Page.captureScreenshot` (JPEG, quality 60, the live view's
  size) and the page's address.
- `close`: the windows that let the page send are closed, and the page
  loads the blank page.
- `again`: `sites::typed(address)`; the main frame may go to that
  address's site for this load; `Page.navigate`. No sends are opened
  and no person's site is noted.
