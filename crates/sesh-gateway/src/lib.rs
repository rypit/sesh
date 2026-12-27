//! sesh-gateway: the only way out for agents (constitution II, ADR 0004).
//!
//! The program (specs/116, ADR 0110). The binary builds the kernel of the
//! gateway's core (`sesh-gateway-core`) from its settings and its seams,
//! registers the features (`sesh-features`, one crate each under
//! `crates/features/`) and serves the ports (`core/ports`). What is left
//! in this crate's library is what the binary runs as its other commands:
//! the chat app's server, the forwarder and the proxy.

#![forbid(unsafe_code)]

pub mod app;
pub mod forward;
pub mod proxy;
