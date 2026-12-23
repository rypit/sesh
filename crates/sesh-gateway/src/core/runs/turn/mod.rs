//! A turn (specs/114, ADR 0109): one request to an agent, from what
//! the gateway tells it first to the end of its run.

pub mod request;

pub use request::{Chat, RunRequest};
