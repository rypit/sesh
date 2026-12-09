//! The seams the core owns (ADR 0043 d9; constitution VIII): one module
//! for each outside service the core, or several features, use. Each is
//! the only module that knows its service's protocol; the rest of the
//! core holds a trait or a client from here.

pub mod executor;
pub mod keys;
pub mod model;
pub mod ntfy;
pub mod oauth;
pub mod runtime;
pub mod secrets;
pub mod webui;
