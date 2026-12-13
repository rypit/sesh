# Plan: Open WebUI styles

- `crates/sesh-cli/src/webui.rs`: four directives in
  `content_security_policy`; the unit test names each and still finds
  no `default-src` or `script-src`.
- The policy text in `doctor/webui.rs`'s test and the stack's
  `support.rs`.
